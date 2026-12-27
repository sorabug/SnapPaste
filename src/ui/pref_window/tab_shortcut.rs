use crate::app_state::AppShared;
use crate::ui::pref_window::{OpenDropdown, PrefWindow, RecordingSlot};
use crate::ui::theme::SnapPalette;
use crate::ui::widgets::{ant_switch, setting_row, setting_section};
use gpui::{
    Anchor, Animation, AnimationExt, AnyElement, Context, InteractiveElement, IntoElement,
    MouseButton, ParentElement, SpringAnimation, SpringConfig, StatefulInteractiveElement, Styled,
    Transformation, anchored, deferred, div, ease_out_quint, prelude::FluentBuilder,
    pulsating_between, px, radians, svg,
};
use std::f32::consts::PI;
use std::time::Duration;

const QUICK_MODS: [&str; 3] = ["Win + Shift", "Ctrl + Shift", "Alt + Shift"];

/// 1:1 with 10.png (no OCR text reference)
pub fn render(
    this: &mut PrefWindow,
    palette: SnapPalette,
    is_en: bool,
    cx: &mut Context<PrefWindow>,
) -> AnyElement {
    let s = cx.global::<AppShared>().settings.clone();
    let rec = this.recording_slot;

    let hotkey_box = |id: &'static str, slot: RecordingSlot, value: String, cx: &mut Context<PrefWindow>| {
        let is_recording = rec == Some(slot);
        let display = if is_recording {
            if is_en {
                "Press shortcut...".to_string()
            } else {
                "请按下快捷键...".to_string()
            }
        } else if value.trim().is_empty() {
            if is_en {
                "Not set".to_string()
            } else {
                "未设置快捷键".to_string()
            }
        } else {
            value
        };

        let is_placeholder = !is_recording && (display == "未设置快捷键" || display == "Not set");

        let box_el = div()
            .id(id)
            .occlude()
            .min_w(px(88.))
            .h(px(32.))
            .px(px(14.))
            .rounded(px(6.))
            .bg(if is_recording {
                palette.primary_soft
            } else {
                palette.input_bg
            })
            .border_1()
            .border_color(if is_recording {
                palette.primary
            } else {
                palette.input_border
            })
            .flex()
            .items_center()
            .justify_center()
            .text_size(px(13.))
            .text_color(if is_recording {
                palette.primary
            } else if is_placeholder {
                palette.text_secondary
            } else {
                palette.text_primary
            })
            .cursor_pointer()
            .hover(move |st| st.border_color(palette.primary))
            .on_click(cx.listener(move |this, _, window, cx| {
                if this.recording_slot == Some(slot) {
                    this.recording_slot = None;
                    let s = cx.global::<AppShared>().settings.clone();
                    crate::platform::hotkey::reload_hotkeys(s);
                } else {
                    this.recording_slot = Some(slot);
                    crate::platform::hotkey::suspend_hotkeys();
                    this.focus_handle.focus(window, cx);
                }
                cx.notify();
            }))
            .child(display);

        if is_recording {
            box_el
                .with_animation(
                    (id, 777usize),
                    Animation::new(Duration::from_millis(1100))
                        .repeat()
                        .with_easing(pulsating_between(0.55, 1.0)),
                    |el, op| el.opacity(op),
                )
                .into_any_element()
        } else {
            box_el.into_any_element()
        }
    };

    let open_main_el = hotkey_box("hk-main", RecordingSlot::OpenMain, s.open_main_hotkey.clone(), cx);
    let open_pref_el = hotkey_box("hk-pref", RecordingSlot::OpenPref, s.open_pref_hotkey.clone(), cx);
    let paste_plain_el =
        hotkey_box("hk-plain", RecordingSlot::PastePlain, s.paste_plain_hotkey.clone(), cx);

    let qp_enabled = s.quick_paste_enabled;
    let qp_parts: Vec<&str> = s.quick_paste_modifiers.split('+').map(|p| p.trim()).collect();
    let qp_open = this.open_dropdown == Some(OpenDropdown::QuickPasteMods);

    let quick_paste_control = div()
        .flex()
        .items_center()
        .gap(px(10.))
        .child(ant_switch("sw-qp", qp_enabled, palette, |v, _, cx| {
            cx.global_mut::<AppShared>().settings.quick_paste_enabled = v;
            AppShared::apply_settings_side_effects(cx, true);
        }))
        .child(div().w(px(1.)).h(px(18.)).bg(palette.divider))
        .child(
            div()
                .relative()
                .child(
                    div()
                        .id("sel-qp-mods")
                        .occlude()
                        .h(px(32.))
                        .px(px(8.))
                        .rounded(px(6.))
                        .bg(palette.input_bg)
                        .border_1()
                        .border_color(if qp_open {
                            palette.primary
                        } else {
                            palette.input_border
                        })
                        .flex()
                        .items_center()
                        .gap(px(5.))
                        .cursor_pointer()
                        .opacity(if qp_enabled { 1.0 } else { 0.55 })
                        .on_click(cx.listener(|this, _, _, cx| {
                            this.toggle_dropdown(OpenDropdown::QuickPasteMods, cx);
                        }))
                        .children(qp_parts.into_iter().map(|part| {
                            div()
                                .px(px(6.))
                                .py(px(2.))
                                .rounded(px(4.))
                                .bg(palette.unit_bg)
                                .border_1()
                                .border_color(palette.input_border)
                                .text_size(px(12.))
                                .text_color(palette.text_secondary)
                                .child(part.to_string())
                        }))
                        .child(
                            svg()
                                .path("icons/chevron-down.svg")
                                .size(px(12.))
                                .text_color(palette.text_secondary)
                                .with_spring(
                                    "qp-chevron-rot",
                                    SpringAnimation::new(SpringConfig::new(380.0, 28.0, 1.0))
                                        .to(if qp_open { PI } else { 0.0 })
                                        .with_epsilon(0.01),
                                    |ic, ang| {
                                        ic.with_transformation(Transformation::rotate(radians(ang)))
                                    },
                                ),
                        ),
                )
                .when(qp_open, |container| {
                    let current = s.quick_paste_modifiers.clone();
                    container.child(
                        div()
                            .absolute()
                            .top(px(36.))
                            .right_0()
                            .child(
                                deferred(
                                    anchored()
                                        .anchor(Anchor::TopRight)
                                        .snap_to_window_with_margin(px(8.))
                                        .child(
                                            div()
                                                .occlude()
                                                .min_w(px(124.))
                                                .bg(palette.card_bg)
                                                .border_1()
                                                .border_color(palette.card_border)
                                                .rounded(px(8.))
                                                .shadow_lg()
                                                .py(px(4.))
                                                .flex()
                                                .flex_col()
                                                .on_mouse_down(MouseButton::Left, |_, _, cx| {
                                                    cx.stop_propagation();
                                                })
                                                .children(QUICK_MODS.into_iter().enumerate().map(
                                                    |(idx, m)| {
                                                        let selected = current == m;
                                                        div()
                                                            .id(("qp-opt", idx))
                                                            .occlude()
                                                            .px(px(12.))
                                                            .py(px(6.))
                                                            .mx(px(4.))
                                                            .rounded(px(5.))
                                                            .text_size(px(13.))
                                                            .cursor_pointer()
                                                            .bg(if selected {
                                                                palette.primary_soft
                                                            } else {
                                                                gpui::rgba(0x00000000)
                                                            })
                                                            .text_color(if selected {
                                                                palette.primary
                                                            } else {
                                                                palette.text_primary
                                                            })
                                                            .hover(move |st| {
                                                                st.bg(palette.hover_bg)
                                                            })
                                                            .on_click(move |_, _, cx| {
                                                                cx.global_mut::<AppShared>()
                                                                    .settings
                                                                    .quick_paste_modifiers =
                                                                    m.to_string();
                                                                AppShared::apply_settings_side_effects(
                                                                    cx, true,
                                                                );
                                                                if let Some(pv) = cx
                                                                    .global::<AppShared>()
                                                                    .pref_view
                                                                    .clone()
                                                                {
                                                                    pv.update(cx, |v, cx| {
                                                                        v.open_dropdown = None;
                                                                        cx.notify();
                                                                    });
                                                                }
                                                            })
                                                            .child(m)
                                                    },
                                                ))
                                                .with_animation(
                                                    "qp-menu-pop",
                                                    Animation::new(Duration::from_millis(160))
                                                        .with_easing(ease_out_quint()),
                                                    |el, t| el.opacity(t).mt(px((1.0 - t) * -6.0)),
                                                ),
                                        ),
                                )
                                .with_priority(10),
                            ),
                    )
                }),
        )
        .child(
            div()
                .text_size(px(13.))
                .text_color(palette.text_secondary)
                .child("1~9"),
        )
        .into_any_element();

    setting_section(
        if is_en { "Shortcuts" } else { "快捷键" },
        palette,
        vec![
            setting_row(
                if is_en {
                    "Open clipboard window"
                } else {
                    "打开剪贴板窗口"
                },
                None,
                palette,
                open_main_el,
            ),
            setting_row(
                if is_en {
                    "Open preferences window"
                } else {
                    "打开偏好设置窗口"
                },
                None,
                palette,
                open_pref_el,
            ),
            setting_row(
                if is_en { "Quick paste" } else { "快速粘贴" },
                Some(if is_en {
                    "Paste top 9 items directly while window is hidden"
                } else {
                    "隐藏窗口时，使用数字组合键快速粘贴前九项"
                }),
                palette,
                quick_paste_control,
            ),
            setting_row(
                if is_en { "Paste as plain text" } else { "粘贴为纯文本" },
                Some(if is_en {
                    "Paste selected item as plain text or file path"
                } else {
                    "激活窗口时，将选中的内容粘贴为纯文本和路径"
                }),
                palette,
                paste_plain_el,
            ),
        ],
    )
}
