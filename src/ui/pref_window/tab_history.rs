use crate::ui::pref_window::PrefWindow;
use crate::ui::theme::SnapPalette;
use crate::ui::widgets::{setting_row, setting_section};
use gpui::{
    AnyElement, Context, InteractiveElement, IntoElement, ParentElement, StatefulInteractiveElement,
    Styled, div, px, svg,
};
use gpui_component::input::Input;

/// 1:1 with 8.png
pub fn render(
    this: &mut PrefWindow,
    palette: SnapPalette,
    is_en: bool,
    cx: &mut Context<PrefWindow>,
) -> AnyElement {
    let unit_box = |input_state: &gpui::Entity<gpui_component::input::InputState>, unit: &'static str| {
        div()
            .occlude()
            .h(px(32.))
            .w(px(122.))
            .rounded(px(6.))
            .border_1()
            .border_color(palette.input_border)
            .bg(palette.input_bg)
            .overflow_hidden()
            .flex()
            .items_center()
            .child(
                div().flex_1().min_w_0().px(px(6.)).child(
                    Input::new(input_state)
                        .appearance(false)
                        .bordered(false)
                        .focus_bordered(false),
                ),
            )
            .child(div().w(px(1.)).h_full().bg(palette.input_border))
            .child(
                div()
                    .w(px(36.))
                    .h_full()
                    .bg(palette.unit_bg)
                    .flex()
                    .items_center()
                    .justify_center()
                    .text_size(px(13.))
                    .text_color(palette.text_primary)
                    .child(unit),
            )
            .into_any_element()
    };

    let sub = if is_en {
        "Enter 0 to keep forever; counts and deletes non-starred items only"
    } else {
        "输入 0 表示永久保留，仅统计和删除未收藏条目"
    };

    setting_section(
        if is_en { "History" } else { "历史记录" },
        palette,
        vec![
            setting_row(
                if is_en { "Retention duration" } else { "保留时长" },
                Some(sub),
                palette,
                unit_box(&this.retention_input, if is_en { "d" } else { "天" }),
            ),
            setting_row(
                if is_en { "Max entries" } else { "最大保留条数" },
                Some(sub),
                palette,
                unit_box(&this.max_items_input, if is_en { "#" } else { "条" }),
            ),
            div()
                .w_full()
                .px(px(18.))
                .py(px(16.))
                .child(
                    div()
                        .id("btn-clear-history")
                        .occlude()
                        .w_full()
                        .h(px(36.))
                        .rounded(px(6.))
                        .border_1()
                        .border_color(palette.danger)
                        .flex()
                        .items_center()
                        .justify_center()
                        .gap(px(8.))
                        .text_size(px(13.5))
                        .text_color(palette.danger)
                        .cursor_pointer()
                        .hover(move |s| s.bg(palette.danger_hover_bg))
                        .on_click(cx.listener(|this, _, _, cx| {
                            this.show_clear_modal = true;
                            cx.notify();
                        }))
                        .child(
                            svg()
                                .path("icons/trash.svg")
                                .size(px(15.))
                                .text_color(palette.danger),
                        )
                        .child(if is_en {
                            "Delete History"
                        } else {
                            "删除历史记录"
                        }),
                )
                .into_any_element(),
        ],
    )
}
