//! 버즈가 아닌 무선 헤드셋과 블루투스 장치: 카드 아래의 한 줄과 옵션의 장치 쪽

use super::icons::{self, icon};
use super::panel::list;
use super::parts::{self, Look, Palette, icon_button, labeled, switch, tile};
use super::{OTHER, OTHERS, OtherRow, View};
use crate::store::Choice;
use gpui_kit::*;

impl View {
    /// 숨기지 않은 장치를 한 상자에 한 줄씩. 켜졌는지와 배터리만 보인다.
    pub(super) fn draw_others(
        &self,
        colors: &Palette,
        cx: &mut Context<Self>,
    ) -> Option<Stateful<Div>> {
        let others = self.battery.read(cx).others.iter();
        let shown: Vec<OtherRow> = others.filter(|o| o.shown()).cloned().collect();
        if shown.is_empty() {
            return None;
        }
        let mut lines = parts::panel(colors)
            .id("others")
            .flex_none()
            .max_h(px(OTHERS * OTHER + 2.))
            .overflow_y_scroll()
            .px(px(18.));
        for (i, row) in shown.iter().enumerate() {
            let line = self.draw_other(row, colors, cx);
            lines = lines.child(if i == 0 {
                line
            } else {
                line.border_t_1().border_color(rgb(colors.line))
            });
        }
        Some(lines)
    }

    fn draw_other(&self, row: &OtherRow, colors: &Palette, cx: &mut Context<Self>) -> Div {
        let status = row.status.unwrap_or_default();
        let percent = status.percent.map(|percent| {
            let (picture, tint) = if status.charging {
                ("battery-charging", colors.charging)
            } else {
                ("battery", colors.muted)
            };
            let color = match percent {
                _ if status.charging => colors.charging,
                0..=15 => colors.empty,
                16..=30 => colors.low,
                _ => colors.text,
            };
            div()
                .flex()
                .items_center()
                .gap(px(6.))
                .text_size(px(18.))
                .font_weight(FontWeight::SEMIBOLD)
                .text_color(rgb(color))
                .child(icon(picture, 18., tint))
                .child(format!("{percent}%"))
        });
        let spare = status.spare.map(|percent| {
            div()
                .text_size(px(13.))
                .text_color(rgb(colors.muted))
                .child(format!("예비 배터리 {percent}%"))
        });
        let choice = Choice {
            hidden: true,
            ..row.choice
        };
        let id = SharedString::from(format!("hide {}", row.key));
        let hide = icon_button(id, "eye-off", "목록에서 숨기기", Look::Ghost, colors)
            .on_click(self.choosing_other(row, choice, cx));
        let line = named(row, colors, cx).flex_none().h(px(OTHER));
        line.children(spare).children(percent).child(hide)
    }

    fn choosing_other(
        &self,
        row: &OtherRow,
        choice: Choice,
        cx: &mut Context<Self>,
    ) -> parts::Click {
        let key = row.key.clone();
        Box::new(cx.listener(move |this, _: &ClickEvent, _, cx| {
            this.battery
                .update(cx, |battery, cx| battery.choose(&key, choice, cx));
        }))
    }

    /// 옵션의 장치 쪽: 장치마다 소리를 옮길지와 목록에 보일지
    pub(super) fn draw_devices(&self, colors: &Palette, cx: &mut Context<Self>) -> AnyElement {
        let others = self.battery.read(cx).others.clone();
        if others.is_empty() {
            let text = "연결을 확인할 수 있는 무선 헤드셋이나 블루투스 장치가 없습니다.";
            return div()
                .p(px(8.))
                .text_color(rgb(colors.muted))
                .child(labeled("info", text, colors.muted))
                .into_any_element();
        }
        let muted = || {
            div()
                .text_size(px(13.))
                .text_color(rgb(colors.muted))
                .whitespace_nowrap()
        };
        let mut lines = Vec::new();
        for row in &others {
            let Choice { hidden, skipped } = row.choice;
            let flip = |what: &'static str, on: bool, choice: Choice, cx: &mut Context<Self>| {
                let id = SharedString::from(format!("{what} {}", row.key));
                div()
                    .flex()
                    .items_center()
                    .gap(px(8.))
                    .child(muted().child(what))
                    .child(switch(id, on, colors).on_click(self.choosing_other(row, choice, cx)))
            };
            let skip = Choice {
                skipped: !skipped,
                hidden,
            };
            let hide = Choice {
                hidden: !hidden,
                skipped,
            };
            lines.push(
                named(row, colors, cx)
                    .h(px(OTHER + 6.))
                    .child(flip("자동 전환", !skipped, skip, cx))
                    .child(div().w(px(6.)))
                    .child(flip("목록에 표시", !hidden, hide, cx)),
            );
        }
        list("devices", lines, colors).into_any_element()
    }
}

/// 그림, 이름, 상태가 있는 줄의 왼쪽
fn named(row: &OtherRow, colors: &Palette, cx: &App) -> Div {
    let on = row.status.is_some_and(|s| s.on);
    let color = if on { colors.text } else { colors.muted };
    let state = match icons::of_status(row.text) {
        "loader" => parts::spinner(15., color, cx),
        picture => icon(picture, 15., color),
    };
    div()
        .flex()
        .items_center()
        .gap(px(10.))
        .whitespace_nowrap()
        .child(tile(icon(picture_of(row), 18., color), colors))
        .child(
            div()
                .flex_1()
                .min_w_0()
                .line_height(px(19.))
                .child(
                    div()
                        .truncate()
                        .font_weight(FontWeight::MEDIUM)
                        .child(row.name.clone()),
                )
                .child(
                    div()
                        .flex()
                        .items_center()
                        .gap(px(5.))
                        .text_size(px(13.))
                        .text_color(rgb(color))
                        .child(state)
                        .child(row.text),
                ),
        )
}

pub(super) fn picture_of(row: &OtherRow) -> &'static str {
    if row.bluetooth {
        "bluetooth"
    } else {
        "headset"
    }
}
