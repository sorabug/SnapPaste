use crate::app_state::AppShared;
use crate::models::{AutoPasteMode, SearchPosition, WindowPosition};
use crate::platform::clipboard_listener;
use crate::ui::pref_window::{OpenDropdown, PrefWindow};
use crate::ui::theme::SnapPalette;
use crate::ui::widgets::{
    ant_outline_btn, ant_select_menu, ant_switch, setting_row, setting_section,
};
use gpui::{
    AnyElement, Context, InteractiveElement, IntoElement, ParentElement, StatefulInteractiveElement,
    Styled, div, px, svg,
};

/// 1:1 with 6.png & 7.png (OCR intentionally excluded per user request)
pub fn render(
    this: &mut PrefWindow,
    palette: SnapPalette,
    is_en: bool,
    cx: &mut Context<PrefWindow>,
) -> AnyElement {
    let s = cx.global::<AppShared>().settings.clone();

    let win_opts = WindowPosition::ALL
        .into_iter()
        .map(|v| (v, v.label(is_en)))
        .collect();
    let search_opts = SearchPosition::ALL
        .into_iter()
        .map(|v| (v, v.label(is_en)))
        .collect();
    let paste_opts = AutoPasteMode::ALL
        .into_iter()
        .map(|v| (v, v.label(is_en)))
        .collect();

    let section_window = setting_section(
        if is_en { "Window" } else { "窗口设置" },
        palette,
        vec![
            setting_row(
                if is_en { "Window position" } else { "窗口位置" },
                None,
                palette,
                ant_select_menu(
                    "sel-win-pos",
                    "menu-win-pos",
                    s.window_position,
                    win_opts,
                    this.open_dropdown == Some(OpenDropdown::WindowPos),
                    palette,
                    112.,
                    cx.listener(|this, _, _, cx| {
                        this.toggle_dropdown(OpenDropdown::WindowPos, cx);
                    }),
                    move |val, _, cx| {
                        cx.global_mut::<AppShared>().settings.window_position = val;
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
                if is_en {
                    "Scroll to top on activate"
                } else {
                    "激活时回到顶部"
                },
                Some(if is_en {
                    "Scroll to top and select first item when shown"
                } else {
                    "激活窗口时，滚动至顶部并选中首条"
                }),
                palette,
                ant_switch("sw-scroll-top", s.scroll_top_on_activate, palette, |v, _, cx| {
                    cx.global_mut::<AppShared>().settings.scroll_top_on_activate = v;
                    AppShared::apply_settings_side_effects(cx, false);
                })
                .into_any_element(),
            ),
            setting_row(
                if is_en {
                    "Switch to All group on activate"
                } else {
                    "激活时切换至全部分组"
                },
                None,
                palette,
                ant_switch("sw-reset-group", s.reset_group_on_activate, palette, |v, _, cx| {
                    cx.global_mut::<AppShared>().settings.reset_group_on_activate = v;
                    AppShared::apply_settings_side_effects(cx, false);
                })
                .into_any_element(),
            ),
        ],
    );

    let section_sound = setting_section(
        if is_en { "Sound" } else { "音效设置" },
        palette,
        vec![setting_row(
            if is_en { "Copy sound" } else { "复制音效" },
            None,
            palette,
            div()
                .flex()
                .items_center()
                .gap(px(12.))
                .child(ant_switch("sw-sound", s.copy_sound, palette, |v, _, cx| {
                    cx.global_mut::<AppShared>().settings.copy_sound = v;
                    AppShared::apply_settings_side_effects(cx, false);
                }))
                .child(div().w(px(1.)).h(px(18.)).bg(palette.divider))
                .child(
                    div()
                        .id("btn-sound-preview")
                        .occlude()
                        .size(px(28.))
                        .rounded(px(6.))
                        .flex()
                        .items_center()
                        .justify_center()
                        .cursor_pointer()
                        .hover(move |st| st.bg(palette.hover_bg))
                        .on_click(|_, _, _| {
                            clipboard_listener::play_copy_sound();
                        })
                        .child(
                            svg()
                                .path("icons/volume.svg")
                                .size(px(17.))
                                .text_color(palette.text_secondary),
                        ),
                )
                .into_any_element(),
        )],
    );

    let section_search = setting_section(
        if is_en { "Search" } else { "搜索设置" },
        palette,
        vec![
            setting_row(
                if is_en { "Search box position" } else { "搜索框位置" },
                None,
                palette,
                ant_select_menu(
                    "sel-search-pos",
                    "menu-search-pos",
                    s.search_position,
                    search_opts,
                    this.open_dropdown == Some(OpenDropdown::SearchPos),
                    palette,
                    92.,
                    cx.listener(|this, _, _, cx| {
                        this.toggle_dropdown(OpenDropdown::SearchPos, cx);
                    }),
                    move |val, _, cx| {
                        cx.global_mut::<AppShared>().settings.search_position = val;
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
                if is_en { "Focus by default" } else { "默认聚焦" },
                Some(if is_en {
                    "Auto-focus the search bar when activated"
                } else {
                    "激活窗口时，默认聚焦搜索框"
                }),
                palette,
                ant_switch("sw-auto-focus", s.search_auto_focus, palette, |v, _, cx| {
                    cx.global_mut::<AppShared>().settings.search_auto_focus = v;
                    AppShared::apply_settings_side_effects(cx, false);
                })
                .into_any_element(),
            ),
            setting_row(
                if is_en { "Auto clear" } else { "自动清除" },
                Some(if is_en {
                    "Clear search input when activated"
                } else {
                    "激活窗口时，清除搜索框内容"
                }),
                palette,
                ant_switch("sw-auto-clear", s.search_auto_clear, palette, |v, _, cx| {
                    cx.global_mut::<AppShared>().settings.search_auto_clear = v;
                    AppShared::apply_settings_side_effects(cx, false);
                })
                .into_any_element(),
            ),
        ],
    );

    let section_content = setting_section(
        if is_en { "Content" } else { "内容设置" },
        palette,
        vec![
            setting_row(
                if is_en { "Auto paste" } else { "自动粘贴" },
                Some(if is_en {
                    "Quickly paste item to input on left click"
                } else {
                    "鼠标左键操作时，快速粘贴内容至输入位置"
                }),
                palette,
                ant_select_menu(
                    "sel-auto-paste",
                    "menu-auto-paste",
                    s.auto_paste,
                    paste_opts,
                    this.open_dropdown == Some(OpenDropdown::AutoPaste),
                    palette,
                    92.,
                    cx.listener(|this, _, _, cx| {
                        this.toggle_dropdown(OpenDropdown::AutoPaste, cx);
                    }),
                    move |val, _, cx| {
                        cx.global_mut::<AppShared>().settings.auto_paste = val;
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
                if is_en { "Copy as plain text" } else { "复制为纯文本" },
                Some(if is_en {
                    "Keep plain text only for HTML and rich text on copy"
                } else {
                    "富文本和HTML格式在复制时仅保留纯文本内容"
                }),
                palette,
                ant_switch("sw-copy-plain", s.copy_as_plain, palette, |v, _, cx| {
                    cx.global_mut::<AppShared>().settings.copy_as_plain = v;
                    AppShared::apply_settings_side_effects(cx, false);
                })
                .into_any_element(),
            ),
            setting_row(
                if is_en { "Paste as plain text" } else { "粘贴为纯文本" },
                Some(if is_en {
                    "Keep plain text only for HTML and rich text on paste"
                } else {
                    "富文本和HTML格式在粘贴时仅保留纯文本内容"
                }),
                palette,
                ant_switch("sw-paste-plain", s.paste_as_plain, palette, |v, _, cx| {
                    cx.global_mut::<AppShared>().settings.paste_as_plain = v;
                    AppShared::apply_settings_side_effects(cx, false);
                })
                .into_any_element(),
            ),
            setting_row(
                if is_en { "Action buttons" } else { "操作按钮" },
                Some(if is_en {
                    "Customize icon buttons shown on cards"
                } else {
                    "自定义操作剪贴板内容的图标按钮"
                }),
                palette,
                ant_outline_btn(
                    "btn-custom-actions",
                    if is_en { "Customize" } else { "自定义" },
                    palette,
                    cx.listener(|this, _, _, cx| {
                        this.show_action_modal = true;
                        cx.notify();
                    }),
                )
                .into_any_element(),
            ),
            setting_row(
                if is_en { "Auto star" } else { "自动收藏" },
                Some(if is_en {
                    "Automatically star items when annotated"
                } else {
                    "新增或编辑备注后自动收藏"
                }),
                palette,
                ant_switch("sw-auto-fav", s.auto_favorite, palette, |v, _, cx| {
                    cx.global_mut::<AppShared>().settings.auto_favorite = v;
                    AppShared::apply_settings_side_effects(cx, false);
                })
                .into_any_element(),
            ),
            setting_row(
                if is_en { "Delete confirmation" } else { "删除确认" },
                Some(if is_en {
                    "Show confirmation dialog before deleting an item"
                } else {
                    "删除剪贴板内容时弹出确认对话框"
                }),
                palette,
                ant_switch("sw-confirm-del", s.confirm_delete, palette, |v, _, cx| {
                    cx.global_mut::<AppShared>().settings.confirm_delete = v;
                    AppShared::apply_settings_side_effects(cx, false);
                })
                .into_any_element(),
            ),
            setting_row(
                if is_en { "Auto sort" } else { "自动排序" },
                Some(if is_en {
                    "Move existing item to top when copied again"
                } else {
                    "复制已存在的内容时排列到最前面"
                }),
                palette,
                ant_switch("sw-auto-sort", s.auto_sort, palette, |v, _, cx| {
                    cx.global_mut::<AppShared>().settings.auto_sort = v;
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
        .child(section_window)
        .child(section_sound)
        .child(section_search)
        .child(section_content)
        .into_any_element()
}
