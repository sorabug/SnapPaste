pub mod tab_about;
pub mod tab_backup;
pub mod tab_clipboard;
pub mod tab_general;
pub mod tab_history;
pub mod tab_shortcut;

use crate::app_state::AppShared;
use crate::storage::ecopaste::{self, EcoPasteSource, MigrationProgress};
use crate::ui::theme::{SnapPalette, UI_FONT};
use crate::ui::widgets::brand_logo;
use gpui::{
    Animation, AnimationExt, App, AppContext, Context, Entity, FocusHandle, Focusable,
    InteractiveElement, IntoElement, KeyDownEvent, ParentElement, Render, SharedString,
    SpringAnimation, SpringConfig, StatefulInteractiveElement, Styled, Subscription, Window,
    WindowControlArea, div, ease_out_quint, prelude::FluentBuilder, px, rgb, svg,
};
use gpui_component::input::{InputEvent, InputState};
use std::time::Duration;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum PrefTab {
    Clipboard,
    History,
    General,
    Shortcut,
    Backup,
    About,
}

impl PrefTab {
    pub const ALL: [PrefTab; 6] = [
        PrefTab::Clipboard,
        PrefTab::History,
        PrefTab::General,
        PrefTab::Shortcut,
        PrefTab::Backup,
        PrefTab::About,
    ];

    pub fn icon_path(self) -> &'static str {
        match self {
            PrefTab::Clipboard => "icons/clipboard.svg",
            PrefTab::History => "icons/history.svg",
            PrefTab::General => "icons/settings.svg",
            PrefTab::Shortcut => "icons/keyboard.svg",
            PrefTab::Backup => "icons/database.svg",
            PrefTab::About => "icons/info.svg",
        }
    }

    pub fn label(self, is_en: bool) -> &'static str {
        if is_en {
            match self {
                PrefTab::Clipboard => "Clipboard",
                PrefTab::History => "History",
                PrefTab::General => "General",
                PrefTab::Shortcut => "Shortcuts",
                PrefTab::Backup => "Backup",
                PrefTab::About => "About",
            }
        } else {
            match self {
                PrefTab::Clipboard => "剪贴板",
                PrefTab::History => "历史记录",
                PrefTab::General => "通用设置",
                PrefTab::Shortcut => "快捷键",
                PrefTab::Backup => "数据备份",
                PrefTab::About => "关于",
            }
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum OpenDropdown {
    WindowPos,
    SearchPos,
    AutoPaste,
    Language,
    ThemeMode,
    QuickPasteMods,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum RecordingSlot {
    OpenMain,
    OpenPref,
    PastePlain,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ClearRange {
    Hour1,
    Hours24,
    Days7,
    Days30,
    All,
}

impl ClearRange {
    pub const ALL: [ClearRange; 5] = [
        ClearRange::Hour1,
        ClearRange::Hours24,
        ClearRange::Days7,
        ClearRange::Days30,
        ClearRange::All,
    ];

    pub fn since_seconds(self) -> Option<i64> {
        match self {
            ClearRange::Hour1 => Some(3600),
            ClearRange::Hours24 => Some(86_400),
            ClearRange::Days7 => Some(7 * 86_400),
            ClearRange::Days30 => Some(30 * 86_400),
            ClearRange::All => None,
        }
    }

    pub fn label(self, is_en: bool) -> &'static str {
        if is_en {
            match self {
                ClearRange::Hour1 => "Last 1 hour",
                ClearRange::Hours24 => "Last 24 hours",
                ClearRange::Days7 => "Last 7 days",
                ClearRange::Days30 => "Last 30 days",
                ClearRange::All => "All time",
            }
        } else {
            match self {
                ClearRange::Hour1 => "过去 1 小时",
                ClearRange::Hours24 => "过去 24 小时",
                ClearRange::Days7 => "过去 7 天",
                ClearRange::Days30 => "过去 30 天",
                ClearRange::All => "全部时间",
            }
        }
    }
}

pub struct PrefWindow {
    focus_handle: FocusHandle,
    pub active_tab: PrefTab,
    pub open_dropdown: Option<OpenDropdown>,
    pub show_action_modal: bool,
    pub show_clear_modal: bool,
    pub clear_range: ClearRange,
    pub clear_include_favorites: bool,
    pub recording_slot: Option<RecordingSlot>,
    pub status_message: Option<String>,
    pub detected_ecopaste: Option<EcoPasteSource>,
    pub migrate_ecopaste_settings: bool,
    pub is_migrating: bool,
    pub migration_progress: Option<MigrationProgress>,
    pub migration_anim_frame: usize,

    pub retention_input: Entity<InputState>,
    pub max_items_input: Entity<InputState>,
    _retention_sub: Subscription,
    _max_items_sub: Subscription,
}

impl Focusable for PrefWindow {
    fn focus_handle(&self, _cx: &App) -> FocusHandle {
        self.focus_handle.clone()
    }
}

impl PrefWindow {
    pub fn new(window: &mut Window, cx: &mut Context<Self>) -> Self {
        let (retention, max_items) = {
            let s = &cx.global::<AppShared>().settings;
            (s.retention_days.to_string(), s.max_items.to_string())
        };

        let retention_input =
            cx.new(|cx| InputState::new(window, cx).default_value(retention));
        let max_items_input =
            cx.new(|cx| InputState::new(window, cx).default_value(max_items));

        let _retention_sub = cx.subscribe(&retention_input, |_this, state, event: &InputEvent, cx| {
            if matches!(event, InputEvent::Change) {
                let raw = state.read(cx).value().to_string();
                let digits: String = raw.chars().filter(|c| c.is_ascii_digit()).collect();
                if let Ok(days) = digits.parse::<u32>() {
                    cx.global_mut::<AppShared>().settings.retention_days = days;
                    cx.global_mut::<AppShared>().save_settings();
                    AppShared::prune_and_reload(cx);
                }
            }
        });

        let _max_items_sub = cx.subscribe(&max_items_input, |_this, state, event: &InputEvent, cx| {
            if matches!(event, InputEvent::Change) {
                let raw = state.read(cx).value().to_string();
                let digits: String = raw.chars().filter(|c| c.is_ascii_digit()).collect();
                if let Ok(max_n) = digits.parse::<u32>() {
                    cx.global_mut::<AppShared>().settings.max_items = max_n;
                    cx.global_mut::<AppShared>().save_settings();
                    AppShared::prune_and_reload(cx);
                }
            }
        });

        Self {
            focus_handle: cx.focus_handle(),
            active_tab: PrefTab::Clipboard,
            open_dropdown: None,
            show_action_modal: false,
            show_clear_modal: false,
            clear_range: ClearRange::All,
            clear_include_favorites: false,
            recording_slot: None,
            status_message: None,
            detected_ecopaste: ecopaste::detect_default_ecopaste(),
            migrate_ecopaste_settings: true,
            is_migrating: false,
            migration_progress: None,
            migration_anim_frame: 0,
            retention_input,
            max_items_input,
            _retention_sub,
            _max_items_sub,
        }
    }

    pub fn on_settings_changed(&mut self, cx: &mut Context<Self>) {
        cx.notify();
    }

    pub fn toggle_dropdown(&mut self, dd: OpenDropdown, cx: &mut Context<Self>) {
        if self.open_dropdown == Some(dd) {
            self.open_dropdown = None;
        } else {
            self.open_dropdown = Some(dd);
        }
        cx.notify();
    }

    fn handle_key_down(&mut self, event: &KeyDownEvent, _window: &mut Window, cx: &mut Context<Self>) {
        if let Some(slot) = self.recording_slot {
            let key = event.keystroke.key.as_str();
            let mods = event.keystroke.modifiers;

            // Escape cancels recording; Backspace clears shortcut
            if key == "escape" {
                self.recording_slot = None;
                let s = cx.global::<AppShared>().settings.clone();
                crate::platform::hotkey::reload_hotkeys(s);
                cx.notify();
                return;
            }
            if key == "backspace" && !mods.control && !mods.alt && !mods.shift && !mods.platform {
                self.set_hotkey_value(slot, String::new(), cx);
                self.recording_slot = None;
                cx.notify();
                return;
            }

            // Ignore standalone modifier key presses
            if matches!(
                key,
                "control" | "alt" | "shift" | "platform" | "super" | "meta" | "win"
            ) {
                return;
            }

            let mut parts: Vec<String> = Vec::new();
            if mods.platform {
                parts.push("Win".to_string());
            }
            if mods.control {
                parts.push("Ctrl".to_string());
            }
            if mods.alt {
                parts.push("Alt".to_string());
            }
            if mods.shift {
                parts.push("Shift".to_string());
            }

            let normalized_key = normalize_key_label(key);
            if !parts.is_empty() || normalized_key.starts_with('F') {
                parts.push(normalized_key);
                let combo = parts.join(" + ");
                self.set_hotkey_value(slot, combo, cx);
                self.recording_slot = None;
                cx.notify();
            }
            return;
        }

        if event.keystroke.key.as_str() == "escape" {
            if self.show_action_modal {
                self.show_action_modal = false;
                cx.notify();
            } else if self.show_clear_modal {
                self.show_clear_modal = false;
                cx.notify();
            } else if self.open_dropdown.is_some() {
                self.open_dropdown = None;
                cx.notify();
            }
        }
    }

    fn set_hotkey_value(&mut self, slot: RecordingSlot, val: String, cx: &mut Context<Self>) {
        let is_en = cx.global::<AppShared>().is_en();
        {
            let shared = cx.global_mut::<AppShared>();
            match slot {
                RecordingSlot::OpenMain => shared.settings.open_main_hotkey = val.clone(),
                RecordingSlot::OpenPref => shared.settings.open_pref_hotkey = val.clone(),
                RecordingSlot::PastePlain => shared.settings.paste_plain_hotkey = val.clone(),
            }
        }
        let failed = AppShared::apply_settings_side_effects(cx, true);
        if !failed.is_empty() {
            self.status_message = Some(if is_en {
                format!(
                    "Shortcut conflict: {} is already used by another app.",
                    failed.join(", ")
                )
            } else {
                format!(
                    "快捷键冲突：{} 已被其他程序占用，请关闭冲突程序或更换组合键。",
                    failed.join("、")
                )
            });
        } else if val.is_empty() {
            self.status_message = Some(if is_en {
                "Shortcut cleared (applied immediately)".to_string()
            } else {
                "已清除快捷键并立即生效".to_string()
            });
        } else {
            self.status_message = Some(if is_en {
                format!("Shortcut '{}' applied immediately", val)
            } else {
                format!("快捷键「{}」已热更新并立即生效", val)
            });
        }
    }

    fn render_titlebar(
        &self,
        palette: SnapPalette,
        is_en: bool,
        _cx: &mut Context<Self>,
    ) -> impl IntoElement {
        div()
            .w_full()
            .h(px(36.))
            .bg(palette.pref_titlebar_bg)
            .flex()
            .items_center()
            .justify_between()
            .pl(px(12.))
            .child(
                div()
                    .flex_1()
                    .h_full()
                    .flex()
                    .items_center()
                    .gap(px(8.))
                    .window_control_area(WindowControlArea::Drag)
                    .child(brand_logo(20.))
                    .child(
                        div()
                            .text_size(px(13.))
                            .text_color(palette.text_primary)
                            .child(if is_en { "Preferences" } else { "偏好设置" }),
                    ),
            )
            .child(
                div()
                    .h_full()
                    .flex()
                    .items_center()
                    .child(
                        div()
                            .id("pref-min")
                            .occlude()
                            .w(px(44.))
                            .h_full()
                            .flex()
                            .items_center()
                            .justify_center()
                            .cursor_pointer()
                            .hover(move |s| s.bg(palette.hover_bg))
                            .on_click(|_, window, _| {
                                window.minimize_window();
                            })
                            .child(
                                svg()
                                    .path("icons/minus.svg")
                                    .size(px(14.))
                                    .text_color(palette.text_primary),
                            ),
                    )
                    .child(
                        div()
                            .id("pref-max-disabled")
                            .w(px(44.))
                            .h_full()
                            .flex()
                            .items_center()
                            .justify_center()
                            .child(
                                svg()
                                    .path("icons/square.svg")
                                    .size(px(12.))
                                    .text_color(palette.text_placeholder),
                            ),
                    )
                    .child(
                        div()
                            .id("pref-close")
                            .occlude()
                            .w(px(44.))
                            .h_full()
                            .flex()
                            .items_center()
                            .justify_center()
                            .cursor_pointer()
                            .hover(|s| s.bg(rgb(0xE81123)))
                            .on_click(|_, window, cx| {
                                let s = cx.global::<AppShared>().settings.clone();
                                crate::platform::hotkey::reload_hotkeys(s);
                                AppShared::clear_pref_refs(cx);
                                window.remove_window();
                                AppShared::trim_idle_memory(cx);
                            })
                            .child(
                                svg()
                                    .path("icons/x.svg")
                                    .size(px(14.))
                                    .text_color(palette.text_primary),
                            ),
                    ),
            )
    }

    fn render_sidebar(
        &self,
        palette: SnapPalette,
        is_en: bool,
        cx: &mut Context<Self>,
    ) -> impl IntoElement {
        let active_idx = PrefTab::ALL
            .iter()
            .position(|t| *t == self.active_tab)
            .unwrap_or(0) as f32;
        // Each tab is h(42) + gap(6) = 48px pitch starting at py(12)
        let target_y = 12.0 + active_idx * 48.0;

        div()
            .relative()
            .w(px(190.))
            .h_full()
            .bg(palette.pref_sidebar_bg)
            .px(px(12.))
            .py(px(12.))
            .flex()
            .flex_col()
            .gap(px(6.))
            .flex_shrink_0()
            // Spring-driven sliding blue active pill behind sidebar items
            .child(
                div()
                    .absolute()
                    .left(px(12.))
                    .right(px(12.))
                    .h(px(42.))
                    .rounded(px(8.))
                    .bg(palette.primary)
                    .with_spring(
                        "pref-nav-pill-spring",
                        SpringAnimation::new(SpringConfig::new(520.0, 38.0, 1.0))
                            .to(target_y)
                            .with_epsilon(0.15),
                        |pill, y| pill.top(px(y)),
                    ),
            )
            .children(PrefTab::ALL.into_iter().map(|tab| {
                let active = self.active_tab == tab;
                let text_target = if active { 1.0f32 } else { 0.0f32 };
                let label_text = tab.label(is_en);
                let icon_path = tab.icon_path();
                div()
                    .id(SharedString::from(format!("nav-{:?}", tab)))
                    .occlude()
                    .w_full()
                    .h(px(42.))
                    .px(px(14.))
                    .rounded(px(8.))
                    .flex()
                    .items_center()
                    .gap(px(12.))
                    .cursor_pointer()
                    .bg(gpui::rgba(0x00000000))
                    .hover(move |s| {
                        if active {
                            s.bg(gpui::rgba(0xFFFFFF14))
                        } else {
                            s.bg(palette.hover_bg)
                        }
                    })
                    .on_click(cx.listener(move |this, _, _, cx| {
                        if this.recording_slot.take().is_some() {
                            let s = cx.global::<AppShared>().settings.clone();
                            crate::platform::hotkey::reload_hotkeys(s);
                        }
                        this.active_tab = tab;
                        this.open_dropdown = None;
                        this.status_message = None;
                        cx.notify();
                    }))
                    .child(
                        div()
                            .flex()
                            .items_center()
                            .gap(px(12.))
                            .with_spring(
                                ("nav-lbl-spring", tab as usize),
                                SpringAnimation::new(SpringConfig::new(380.0, 34.0, 1.0))
                                    .to(text_target)
                                    .with_epsilon(0.01),
                                move |row, t| {
                                    let t = t.clamp(0.0, 1.0);
                                    let a = palette.text_primary;
                                    let b = rgb(0xFFFFFF);
                                    let col = gpui::Rgba {
                                        r: a.r + (b.r - a.r) * t,
                                        g: a.g + (b.g - a.g) * t,
                                        b: a.b + (b.b - a.b) * t,
                                        a: a.a + (b.a - a.a) * t,
                                    };
                                    row.child(svg().path(icon_path).size(px(18.)).text_color(col))
                                        .child(
                                            div()
                                                .text_size(px(14.))
                                                .font_weight(if active {
                                                    gpui::FontWeight::SEMIBOLD
                                                } else {
                                                    gpui::FontWeight::NORMAL
                                                })
                                                .text_color(col)
                                                .child(label_text),
                                        )
                                },
                            ),
                    )
            }))
            .child(
                div()
                    .flex_1()
                    .w_full()
                    .window_control_area(WindowControlArea::Drag),
            )
    }

    fn render_action_buttons_modal(
        &self,
        palette: SnapPalette,
        is_en: bool,
        cx: &mut Context<Self>,
    ) -> impl IntoElement {
        let (show_copy, show_paste_plain, show_note, show_fav, show_del) = {
            let s = &cx.global::<AppShared>().settings;
            (
                s.show_copy_btn,
                s.show_paste_plain_btn,
                s.show_note_btn,
                s.show_favorite_btn,
                s.show_delete_btn,
            )
        };

        let make_row = |id: &'static str, label: &'static str, checked: bool, on_toggle: Box<dyn Fn(bool, &mut App)>| {
            div()
                .id(id)
                .w_full()
                .py(px(8.))
                .flex()
                .items_center()
                .justify_between()
                .cursor_pointer()
                .on_click(move |_, _, cx| on_toggle(!checked, cx))
                .child(div().text_size(px(14.)).text_color(palette.text_primary).child(label))
                .child(
                    div()
                        .size(px(18.))
                        .rounded(px(4.))
                        .border_1()
                        .border_color(if checked {
                            palette.primary
                        } else {
                            palette.input_border
                        })
                        .bg(if checked {
                            palette.primary
                        } else {
                            palette.input_bg
                        })
                        .flex()
                        .items_center()
                        .justify_center()
                        .when(checked, |b| {
                            b.child(
                                svg()
                                    .path("icons/check.svg")
                                    .size(px(12.))
                                    .text_color(rgb(0xFFFFFF)),
                            )
                        }),
                )
        };

        div()
            .absolute()
            .inset_0()
            .occlude()
            .bg(palette.modal_backdrop)
            .flex()
            .items_center()
            .justify_center()
            .with_animation(
                "act-modal-bg",
                Animation::new(Duration::from_millis(150)).with_easing(ease_out_quint()),
                |el, t| el.opacity(t),
            )
            .child(
                div()
                    .w(px(320.))
                    .rounded(px(10.))
                    .bg(palette.card_bg)
                    .border_1()
                    .border_color(palette.card_border)
                    .shadow_lg()
                    .p(px(20.))
                    .flex()
                    .flex_col()
                    .gap(px(10.))
                    .with_animation(
                        "act-modal-card",
                        Animation::new(Duration::from_millis(190)).with_easing(ease_out_quint()),
                        |el, t| el.opacity(t).mt(px((1.0 - t) * 14.0)),
                    )
                    .child(
                        div()
                            .text_size(px(15.))
                            .font_weight(gpui::FontWeight::SEMIBOLD)
                            .text_color(palette.text_primary)
                            .pb(px(4.))
                            .child(if is_en {
                                "Customize Action Buttons"
                            } else {
                                "自定义操作按钮"
                            }),
                    )
                    .child(make_row(
                        "opt-copy",
                        if is_en { "Copy" } else { "复制" },
                        show_copy,
                        Box::new(|v, cx| {
                            cx.global_mut::<AppShared>().settings.show_copy_btn = v;
                            AppShared::apply_settings_side_effects(cx, false);
                        }),
                    ))
                    .child(make_row(
                        "opt-paste-plain",
                        if is_en {
                            "Paste as plain text"
                        } else {
                            "粘贴为纯文本"
                        },
                        show_paste_plain,
                        Box::new(|v, cx| {
                            cx.global_mut::<AppShared>().settings.show_paste_plain_btn = v;
                            AppShared::apply_settings_side_effects(cx, false);
                        }),
                    ))
                    .child(make_row(
                        "opt-note",
                        if is_en { "Note" } else { "备注" },
                        show_note,
                        Box::new(|v, cx| {
                            cx.global_mut::<AppShared>().settings.show_note_btn = v;
                            AppShared::apply_settings_side_effects(cx, false);
                        }),
                    ))
                    .child(make_row(
                        "opt-fav",
                        if is_en { "Star" } else { "收藏" },
                        show_fav,
                        Box::new(|v, cx| {
                            cx.global_mut::<AppShared>().settings.show_favorite_btn = v;
                            AppShared::apply_settings_side_effects(cx, false);
                        }),
                    ))
                    .child(make_row(
                        "opt-del",
                        if is_en { "Delete" } else { "删除" },
                        show_del,
                        Box::new(|v, cx| {
                            cx.global_mut::<AppShared>().settings.show_delete_btn = v;
                            AppShared::apply_settings_side_effects(cx, false);
                        }),
                    ))
                    .child(
                        div()
                            .pt(px(8.))
                            .flex()
                            .justify_end()
                            .child(
                                div()
                                    .id("action-modal-close")
                                    .h(px(32.))
                                    .px(px(18.))
                                    .rounded(px(6.))
                                    .bg(palette.primary)
                                    .text_size(px(13.))
                                    .text_color(rgb(0xFFFFFF))
                                    .flex()
                                    .items_center()
                                    .cursor_pointer()
                                    .hover(move |s| s.bg(palette.primary_hover))
                                    .on_click(cx.listener(|this, _, _, cx| {
                                        this.show_action_modal = false;
                                        cx.notify();
                                    }))
                                    .child(if is_en { "Done" } else { "完成" }),
                            ),
                    ),
            )
    }

    fn render_clear_history_modal(
        &self,
        palette: SnapPalette,
        is_en: bool,
        cx: &mut Context<Self>,
    ) -> impl IntoElement {
        let cur_range = self.clear_range;
        let inc_fav = self.clear_include_favorites;

        div()
            .absolute()
            .inset_0()
            .occlude()
            .bg(palette.modal_backdrop)
            .flex()
            .items_center()
            .justify_center()
            .with_animation(
                "clr-modal-bg",
                Animation::new(Duration::from_millis(150)).with_easing(ease_out_quint()),
                |el, t| el.opacity(t),
            )
            .child(
                div()
                    .w(px(380.))
                    .rounded(px(10.))
                    .bg(palette.card_bg)
                    .border_1()
                    .border_color(palette.card_border)
                    .shadow_lg()
                    .p(px(20.))
                    .flex()
                    .flex_col()
                    .gap(px(14.))
                    .with_animation(
                        "clr-modal-card",
                        Animation::new(Duration::from_millis(190)).with_easing(ease_out_quint()),
                        |el, t| el.opacity(t).mt(px((1.0 - t) * 14.0)),
                    )
                    .child(
                        div()
                            .text_size(px(15.))
                            .font_weight(gpui::FontWeight::SEMIBOLD)
                            .text_color(palette.text_primary)
                            .child(if is_en {
                                "Delete History"
                            } else {
                                "删除历史记录"
                            }),
                    )
                    .child(
                        div()
                            .flex()
                            .flex_col()
                            .gap(px(8.))
                            .child(
                                div()
                                    .text_size(px(12.5))
                                    .text_color(palette.text_secondary)
                                    .child(if is_en { "Time range" } else { "时间范围" }),
                            )
                            .child(
                                div()
                                    .flex()
                                    .flex_wrap()
                                    .gap(px(6.))
                                    .children(ClearRange::ALL.into_iter().map(|r| {
                                        let active = cur_range == r;
                                        div()
                                            .id(SharedString::from(format!("cr-{:?}", r)))
                                            .px(px(10.))
                                            .py(px(5.))
                                            .rounded(px(6.))
                                            .border_1()
                                            .border_color(if active {
                                                palette.primary
                                            } else {
                                                palette.input_border
                                            })
                                            .bg(if active {
                                                palette.primary_soft
                                            } else {
                                                palette.input_bg
                                            })
                                            .text_size(px(12.5))
                                            .text_color(if active {
                                                palette.primary
                                            } else {
                                                palette.text_primary
                                            })
                                            .cursor_pointer()
                                            .on_click(cx.listener(move |this, _, _, cx| {
                                                this.clear_range = r;
                                                cx.notify();
                                            }))
                                            .child(r.label(is_en))
                                    })),
                            ),
                    )
                    .child(
                        div()
                            .id("clear-inc-fav")
                            .flex()
                            .items_center()
                            .gap(px(8.))
                            .cursor_pointer()
                            .on_click(cx.listener(|this, _, _, cx| {
                                this.clear_include_favorites = !this.clear_include_favorites;
                                cx.notify();
                            }))
                            .child(
                                div()
                                    .size(px(16.))
                                    .rounded(px(4.))
                                    .border_1()
                                    .border_color(if inc_fav {
                                        palette.primary
                                    } else {
                                        palette.input_border
                                    })
                                    .bg(if inc_fav {
                                        palette.primary
                                    } else {
                                        palette.input_bg
                                    })
                                    .flex()
                                    .items_center()
                                    .justify_center()
                                    .when(inc_fav, |b| {
                                        b.child(
                                            svg()
                                                .path("icons/check.svg")
                                                .size(px(11.))
                                                .text_color(rgb(0xFFFFFF)),
                                        )
                                    }),
                            )
                            .child(
                                div()
                                    .text_size(px(13.))
                                    .text_color(palette.text_primary)
                                    .child(if is_en {
                                        "Also delete starred items"
                                    } else {
                                        "同时删除收藏条目"
                                    }),
                            ),
                    )
                    .child(
                        div()
                            .flex()
                            .justify_end()
                            .gap(px(8.))
                            .pt(px(4.))
                            .child(
                                div()
                                    .id("clear-cancel")
                                    .h(px(32.))
                                    .px(px(14.))
                                    .rounded(px(6.))
                                    .border_1()
                                    .border_color(palette.input_border)
                                    .flex()
                                    .items_center()
                                    .text_size(px(13.))
                                    .text_color(palette.text_primary)
                                    .cursor_pointer()
                                    .hover(move |s| s.bg(palette.hover_bg))
                                    .on_click(cx.listener(|this, _, _, cx| {
                                        this.show_clear_modal = false;
                                        cx.notify();
                                    }))
                                    .child(if is_en { "Cancel" } else { "取消" }),
                            )
                            .child(
                                div()
                                    .id("clear-confirm")
                                    .h(px(32.))
                                    .px(px(14.))
                                    .rounded(px(6.))
                                    .bg(palette.danger)
                                    .flex()
                                    .items_center()
                                    .text_size(px(13.))
                                    .text_color(rgb(0xFFFFFF))
                                    .cursor_pointer()
                                    .on_click(cx.listener(|this, _, _, cx| {
                                        let since = this.clear_range.since_seconds();
                                        let inc = this.clear_include_favorites;
                                        let _ = cx
                                            .global::<AppShared>()
                                            .db
                                            .clear_history_range(since, inc);
                                        AppShared::reload_main_items(cx);
                                        this.show_clear_modal = false;
                                        cx.notify();
                                    }))
                                    .child(if is_en { "Delete" } else { "确认删除" }),
                            ),
                    ),
            )
    }
}

fn normalize_key_label(key: &str) -> String {
    match key.to_ascii_lowercase().as_str() {
        "space" => "Space".to_string(),
        "enter" => "Enter".to_string(),
        "tab" => "Tab".to_string(),
        "up" => "Up".to_string(),
        "down" => "Down".to_string(),
        "left" => "Left".to_string(),
        "right" => "Right".to_string(),
        "home" => "Home".to_string(),
        "end" => "End".to_string(),
        "pageup" => "PageUp".to_string(),
        "pagedown" => "PageDown".to_string(),
        "insert" => "Insert".to_string(),
        "delete" => "Delete".to_string(),
        s if s.starts_with('f') && s.len() >= 2 => s.to_ascii_uppercase(),
        s if s.len() == 1 => s.to_ascii_uppercase(),
        other => other.to_string(),
    }
}

impl Render for PrefWindow {
    fn render(&mut self, _window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let (is_dark, is_en) = {
            let s = cx.global::<AppShared>();
            (s.is_dark(), s.is_en())
        };
        let palette = SnapPalette::from_dark(is_dark);

        let content = match self.active_tab {
            PrefTab::Clipboard => tab_clipboard::render(self, palette, is_en, cx),
            PrefTab::History => tab_history::render(self, palette, is_en, cx),
            PrefTab::General => tab_general::render(self, palette, is_en, cx),
            PrefTab::Shortcut => tab_shortcut::render(self, palette, is_en, cx),
            PrefTab::Backup => tab_backup::render(self, palette, is_en, cx),
            PrefTab::About => tab_about::render(self, palette, is_en, cx),
        };

        div()
            .relative()
            .size_full()
            .font_family(UI_FONT)
            .track_focus(&self.focus_handle)
            .on_key_down(cx.listener(Self::handle_key_down))
            .flex()
            .flex_col()
            .bg(palette.pref_content_bg)
            // Full-window background drag surface: any blank pixel anywhere in Preferences drags the window!
            .child(
                div()
                    .absolute()
                    .inset_0()
                    .window_control_area(WindowControlArea::Drag),
            )
            .child(self.render_titlebar(palette, is_en, cx))
            .child(
                div()
                    .flex_1()
                    .w_full()
                    .min_h_0()
                    .flex()
                    .child(self.render_sidebar(palette, is_en, cx))
                    .child(
                        div()
                            .id("pref-scroll")
                            .flex_1()
                            .h_full()
                            .min_w_0()
                            .overflow_y_scroll()
                            .bg(palette.pref_content_bg)
                            .px(px(22.))
                            .py(px(18.))
                            .flex()
                            .flex_col()
                            .gap(px(20.))
                            .child(
                                div()
                                    .w_full()
                                    .child(content)
                                    .with_animation(
                                        ("pref-tab-in", self.active_tab as usize),
                                        Animation::new(Duration::from_millis(180))
                                            .with_easing(ease_out_quint()),
                                        |el, t| el.opacity(0.30 + 0.70 * t).mt(px((1.0 - t) * 8.0)),
                                    ),
                            )
                            .when_some(self.status_message.clone(), |d, msg| {
                                d.child(
                                    div()
                                        .w_full()
                                        .px(px(14.))
                                        .py(px(10.))
                                        .rounded(px(8.))
                                        .bg(palette.primary_soft)
                                        .text_size(px(13.))
                                        .text_color(palette.primary)
                                        .child(msg)
                                        .with_animation(
                                            "pref-toast-in",
                                            Animation::new(Duration::from_millis(180))
                                                .with_easing(ease_out_quint()),
                                            |el, t| el.opacity(t).mt(px((1.0 - t) * 6.0)),
                                        ),
                                )
                            }),
                    ),
            )
            .when(self.open_dropdown.is_some(), |root| {
                root.child(
                    gpui::deferred(
                        div()
                            .id("pref-dropdown-backdrop")
                            .absolute()
                            .inset_0()
                            .occlude()
                            .on_mouse_down(
                                gpui::MouseButton::Left,
                                cx.listener(|this, _, _, cx| {
                                    this.open_dropdown = None;
                                    cx.notify();
                                }),
                            )
                            .on_scroll(cx.listener(|this, _, _, cx| {
                                this.open_dropdown = None;
                                cx.notify();
                            })),
                    )
                    .with_priority(9),
                )
            })
            .when(self.show_action_modal, |root| {
                root.child(self.render_action_buttons_modal(palette, is_en, cx))
            })
            .when(self.show_clear_modal, |root| {
                root.child(self.render_clear_history_modal(palette, is_en, cx))
            })
    }
}
