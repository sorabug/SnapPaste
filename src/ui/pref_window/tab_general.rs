use crate::app_state::AppShared;
use crate::models::{Language, ThemeMode};
use crate::platform::system;
use crate::ui::pref_window::{OpenDropdown, PrefWindow};
use crate::ui::theme::SnapPalette;
use crate::ui::widgets::{ant_select_menu, ant_switch, setting_row, setting_section};
use gpui::{AnyElement, Context, IntoElement, ParentElement, Styled, div, px};

/// 1:1 with 9.png
pub fn render(
    this: &mut PrefWindow,
    palette: SnapPalette,
    is_en: bool,
    cx: &mut Context<PrefWindow>,
) -> AnyElement {
    let s = cx.global::<AppShared>().settings.clone();

    let lang_opts = Language::ALL.into_iter().map(|v| (v, v.label())).collect();
    let theme_opts = ThemeMode::ALL
        .into_iter()
        .map(|v| (v, v.label(is_en)))
        .collect();

    let section_app = setting_section(
        if is_en { "Application" } else { "应用设置" },
        palette,
        vec![
            setting_row(
                if is_en { "Launch at login" } else { "登录时启动" },
                None,
                palette,
                ant_switch("sw-autostart", s.launch_at_login, palette, |v, _, cx| {
                    system::set_launch_at_login(v);
                    cx.global_mut::<AppShared>().settings.launch_at_login = v;
                    AppShared::apply_settings_side_effects(cx, false);
                })
                .into_any_element(),
            ),
            setting_row(
                if is_en { "Silent start" } else { "静默启动" },
                Some(if is_en {
                    "Hide window when launching manually"
                } else {
                    "手动启动应用时隐藏窗口"
                }),
                palette,
                ant_switch("sw-silent", s.silent_start, palette, |v, _, cx| {
                    cx.global_mut::<AppShared>().settings.silent_start = v;
                    AppShared::apply_settings_side_effects(cx, false);
                })
                .into_any_element(),
            ),
            setting_row(
                if is_en { "Show tray icon" } else { "显示菜单栏图标" },
                None,
                palette,
                ant_switch("sw-tray", s.show_tray_icon, palette, |v, _, cx| {
                    cx.global_mut::<AppShared>().settings.show_tray_icon = v;
                    AppShared::apply_settings_side_effects(cx, false);
                })
                .into_any_element(),
            ),
            setting_row(
                if is_en { "Show taskbar icon" } else { "显示任务栏图标" },
                None,
                palette,
                ant_switch("sw-taskbar", s.show_taskbar_icon, palette, |v, _, cx| {
                    cx.global_mut::<AppShared>().settings.show_taskbar_icon = v;
                    AppShared::apply_settings_side_effects(cx, false);
                })
                .into_any_element(),
            ),
        ],
    );

    let section_appearance = setting_section(
        if is_en { "Appearance" } else { "外观设置" },
        palette,
        vec![
            setting_row(
                if is_en { "Language" } else { "界面语言" },
                None,
                palette,
                ant_select_menu(
                    "sel-lang",
                    "menu-lang",
                    s.language,
                    lang_opts,
                    this.open_dropdown == Some(OpenDropdown::Language),
                    palette,
                    112.,
                    cx.listener(|this, _, _, cx| {
                        this.toggle_dropdown(OpenDropdown::Language, cx);
                    }),
                    move |val, _, cx| {
                        cx.global_mut::<AppShared>().settings.language = val;
                        AppShared::apply_settings_side_effects(cx, false);
                        if let Some(pv) = cx.global::<AppShared>().pref_view.clone() {
                            pv.update(cx, |v, cx| {
                                v.open_dropdown = None;
                                cx.notify();
                            });
                        }
                    },
                )
                .into_any_element(),
            ),
            setting_row(
                if is_en { "Theme mode" } else { "主题模式" },
                None,
                palette,
                ant_select_menu(
                    "sel-theme",
                    "menu-theme",
                    s.theme_mode,
                    theme_opts,
                    this.open_dropdown == Some(OpenDropdown::ThemeMode),
                    palette,
                    112.,
                    cx.listener(|this, _, _, cx| {
                        this.toggle_dropdown(OpenDropdown::ThemeMode, cx);
                    }),
                    move |val, _, cx| {
                        cx.global_mut::<AppShared>().settings.theme_mode = val;
                        AppShared::apply_settings_side_effects(cx, false);
                        if let Some(pv) = cx.global::<AppShared>().pref_view.clone() {
                            pv.update(cx, |v, cx| {
                                v.open_dropdown = None;
                                cx.notify();
                            });
                        }
                    },
                )
                .into_any_element(),
            ),
        ],
    );

    let section_update = setting_section(
        if is_en { "Updates" } else { "应用更新" },
        palette,
        vec![
            setting_row(
                if is_en {
                    "Check for updates automatically"
                } else {
                    "自动检查更新"
                },
                None,
                palette,
                ant_switch("sw-auto-update", s.auto_check_update, palette, |v, _, cx| {
                    cx.global_mut::<AppShared>().settings.auto_check_update = v;
                    AppShared::apply_settings_side_effects(cx, false);
                })
                .into_any_element(),
            ),
            setting_row(
                if is_en { "Beta channel" } else { "参与测试版体验" },
                Some(if is_en {
                    "Receive pre-release builds which may be unstable"
                } else {
                    "将会接收测试版更新，即使它们可能不稳定"
                }),
                palette,
                ant_switch("sw-beta", s.beta_channel, palette, |v, _, cx| {
                    cx.global_mut::<AppShared>().settings.beta_channel = v;
                    AppShared::apply_settings_side_effects(cx, false);
                })
                .into_any_element(),
            ),
        ],
    );

    div()
        .w_full()
        .flex()
        .flex_col()
        .gap(px(20.))
        .child(section_app)
        .child(section_appearance)
        .child(section_update)
        .into_any_element()
}
