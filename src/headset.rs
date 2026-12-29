//! 버즈가 아닌 무선 장치가 켜져 있는지. 무선 헤드셋의 수신기는 헤드셋을 꺼도 Windows 소리 장치로 남아 있어
//! 직접 물어봐야 안다. 상태를 읽기만 하고 헤드셋의 설정은 바꾸지 않는다.

use crate::monitor::Port;
use std::time::{Duration, Instant};
use windows_core::Result;

const EVERY: Duration = Duration::from_secs(1);
/// 이만큼 답이 없으면 알 수 없는 것으로 본다
const PATIENCE: Duration = Duration::from_secs(3);

/// 버즈가 아닌 소리 장치
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Other {
    /// 숨기기 같은 선택을 기억하는 이름
    pub key: String,
    pub name: String,
    pub endpoint: Option<String>,
    pub source: Source,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Source {
    /// 수신기에 물어보는 헤드셋
    Receiver { hid_path: String, model: Model },
    /// 연결됐는지를 Windows가 아는 블루투스
    Bluetooth { on: bool },
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Status {
    /// 답을 받았는지. 아니면 켜졌는지도 모르므로 소리를 옮기는 데 쓰지 않는다
    pub answered: bool,
    pub on: bool,
    /// 꺼져 있으면 모른다
    pub percent: Option<u8>,
    pub charging: bool,
    /// 수신기에 꽂아 둔 예비 배터리
    pub spare: Option<u8>,
}

/// 꺼져 있는 것을 확인한 상태
pub const OFF: Status = Status {
    answered: true,
    on: false,
    percent: None,
    charging: false,
    spare: None,
};

/// 묻고 답하는 방식이 같은 것끼리의 묶음
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Kind {
    Elite,
    Omni,
    ProWireless,
    Nova5,
    Nova7,
    /// 배터리를 다섯 단계로만 알려 주는 초기 Nova 7
    Nova7Steps,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Model {
    pub product: u16,
    pub name: &'static str,
    kind: Kind,
}

const fn model(product: u16, name: &'static str, kind: Kind) -> Model {
    Model {
        product,
        name,
        kind,
    }
}

/// 스틸시리즈(USB 1038)의 제품 번호. Elite만 실제 기기에서 확인했고,
/// 나머지는 공개된 문서(HeadsetControl)의 값을 따른다.
pub const MODELS: [Model; 25] = [
    model(0x2270, "Arctis Nova Elite", Kind::Elite),
    model(0x2244, "Arctis Nova Elite", Kind::Elite),
    model(0x2246, "Arctis Nova Elite", Kind::Elite),
    model(0x2249, "Arctis Nova Elite", Kind::Elite),
    model(0x2290, "Arctis Nova Pro Omni", Kind::Omni),
    model(0x12E0, "Arctis Nova Pro Wireless", Kind::ProWireless),
    model(0x12E5, "Arctis Nova Pro Wireless", Kind::ProWireless),
    model(0x2232, "Arctis Nova 5", Kind::Nova5),
    model(0x2253, "Arctis Nova 5X", Kind::Nova5),
    model(0x2269, "Arctis Nova 3P", Kind::Nova5),
    model(0x226D, "Arctis Nova 3X", Kind::Nova5),
    model(0x22A1, "Arctis Nova 7", Kind::Nova7),
    model(0x227E, "Arctis Nova 7 Gen 2", Kind::Nova7),
    model(0x2258, "Arctis Nova 7X", Kind::Nova7),
    model(0x229E, "Arctis Nova 7X", Kind::Nova7),
    model(0x22AD, "Arctis Nova 7X", Kind::Nova7),
    model(0x22A9, "Arctis Nova 7", Kind::Nova7),
    model(0x22A5, "Arctis Nova 7X", Kind::Nova7),
    model(0x22A7, "Arctis Nova 7P", Kind::Nova7),
    model(0x2202, "Arctis Nova 7", Kind::Nova7Steps),
    model(0x2206, "Arctis Nova 7X", Kind::Nova7Steps),
    model(0x223A, "Arctis Nova 7", Kind::Nova7Steps),
    model(0x227A, "Arctis Nova 7", Kind::Nova7Steps),
    model(0x22A4, "Arctis Nova 7X", Kind::Nova7Steps),
    model(0x220A, "Arctis Nova 7P", Kind::Nova7Steps),
];

impl Model {
    /// 상태를 묻는 창구의 사용 페이지. 정해지지 않았으면 그 창구가 있는 인터페이스
    pub fn page(self) -> std::result::Result<u16, &'static str> {
        match self.kind {
            Kind::ProWireless => Err("&mi_04"),
            Kind::Elite | Kind::Omni | Kind::Nova5 | Kind::Nova7 | Kind::Nova7Steps => Ok(0xFFC0),
        }
    }

    /// 상태를 묻는 말. 답도 같은 두 글자로 시작한다. 보고서 번호가 없는 창구는 0으로 시작한다.
    fn question(self) -> [u8; 2] {
        match self.kind {
            Kind::Elite | Kind::Omni => [0x01, 0xB0],
            Kind::ProWireless => [0x06, 0xB0],
            Kind::Nova5 | Kind::Nova7 | Kind::Nova7Steps => [0x00, 0xB0],
        }
    }

    fn parse(self, report: &[u8]) -> Option<Status> {
        if report.len() < 16 || report[..2] != self.question() {
            return None;
        }
        let plugged = report[15] == 2;
        let (on, percent, charging, spare) = match self.kind {
            Kind::Elite => (report[14] == 8, report[6], plugged, Some(report[7])),
            Kind::Omni => (plugged || report[15] == 8, report[6], plugged, None),
            Kind::ProWireless => {
                let percent = report[6].saturating_mul(25) / 2;
                (plugged || report[15] == 8, percent, plugged, None)
            }
            Kind::Nova5 => (report[2] != 2, report[4], report[5] == 1, None),
            Kind::Nova7 | Kind::Nova7Steps => {
                let step = if self.kind == Kind::Nova7 { 1 } else { 25 };
                let percent = report[3].saturating_mul(step);
                (report[4] != 0, percent, matches!(report[4], 1 | 2), None)
            }
        };
        let percent = (1..=100).contains(&percent).then_some(percent);
        Some(Status {
            answered: true,
            on,
            percent: percent.filter(|_| on),
            charging: on && charging,
            spare: spare.filter(|p| (1..=100).contains(p)),
        })
    }
}

/// 바뀔 때마다 알린다. 빠지면 `None`을 알리고 끝낸다.
pub fn spawn(
    hid_path: String,
    model: Model,
    report: impl Fn(Option<Status>) -> bool + Send + 'static,
) {
    std::thread::spawn(move || {
        let _ = run(&hid_path, model, &report);
        report(None);
    });
}

fn run(hid_path: &str, model: Model, report: &dyn Fn(Option<Status>) -> bool) -> Result<()> {
    let mut port = Port::open(hid_path)?;
    let mut before = None;
    let mut answered = Instant::now();
    loop {
        port.write(&model.question())?;
        let next = Instant::now() + EVERY;
        let mut now = None;
        while let Some(received) = port.read(next.saturating_duration_since(Instant::now()))? {
            if let Some(status) = model.parse(&received) {
                answered = Instant::now();
                now = Some(status);
                break;
            }
        }
        if answered.elapsed() > PATIENCE {
            now = Some(Status::default());
        }
        if let Some(status) = now
            && before.replace(status) != Some(status)
            && !report(Some(status))
        {
            return Ok(());
        }
        std::thread::sleep(next.saturating_duration_since(Instant::now()));
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn read(kind: Kind, bytes: &[u8]) -> Option<Status> {
        let mut report = [0; 64];
        report[..bytes.len()].copy_from_slice(bytes);
        model(0, "", kind).parse(&report)
    }

    fn on(percent: u8, charging: bool, spare: Option<u8>) -> Option<Status> {
        Some(Status {
            answered: true,
            on: true,
            percent: Some(percent),
            charging,
            spare,
        })
    }

    #[test]
    fn reads_power_and_battery() {
        let elite = |b: [u8; 16]| read(Kind::Elite, &b);
        let off = Status {
            spare: Some(100),
            ..OFF
        };
        // 실제 기기에서 받은 답
        assert_eq!(
            elite([1, 0xB0, 0, 0, 1, 0, 0, 0x64, 10, 0, 2, 10, 2, 0, 4, 1]),
            Some(off)
        );
        assert_eq!(
            elite([1, 0xB0, 0, 0, 1, 0, 0x63, 0x1A, 8, 1, 2, 10, 3, 0, 8, 8]),
            on(99, false, Some(26))
        );
        assert_eq!(
            elite([1, 0xC1, 0, 0, 1, 0, 9, 9, 8, 1, 2, 10, 3, 0, 8, 8]),
            None
        );
    }

    #[test]
    fn follows_each_family() {
        let off = Some(OFF);
        assert_eq!(
            read(Kind::Nova5, &[0, 0xB0, 3, 0, 80, 1]),
            on(80, true, None)
        );
        assert_eq!(read(Kind::Nova5, &[0, 0xB0, 2, 0, 80, 0]), off);
        assert_eq!(read(Kind::Nova7, &[0, 0xB0, 0, 64, 3]), on(64, false, None));
        assert_eq!(
            read(Kind::Nova7Steps, &[0, 0xB0, 0, 3, 3]),
            on(75, false, None)
        );
        assert_eq!(read(Kind::Nova7, &[0, 0xB0, 0, 64, 0]), off);
        let pro = |state| {
            read(
                Kind::ProWireless,
                &[6, 0xB0, 0, 0, 0, 0, 8, 0, 0, 0, 0, 0, 0, 0, 0, state],
            )
        };
        assert_eq!(pro(8), on(100, false, None));
        assert_eq!(pro(1), off);
    }
}
