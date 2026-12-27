use crate::app_state::AppShared;
use crate::models::{ClipItem, ClipKind, format_byte_size};
use crate::platform::{paste, system};
use crate::ui::pref_window::PrefWindow;
use crate::ui::theme::SnapPalette;
use crate::ui::widgets::{ant_outline_btn, brand_logo, setting_row, setting_section};
use gpui::{AnyElement, Context, IntoElement, ParentElement, Styled, div, px};

pub fn render(
    _this: &mut PrefWindow,
    palette: SnapPalette,
    is_en: bool,
    cx: &mut Context<PrefWindow>,
) -> AnyElement {
    let ((total, favs, bytes), data_dir, logs_dir) = {
        let s = cx.global::<AppShared>();
        (s.db.stats(), s.data_dir.clone(), s.logs_dir.clone())
    };
    let size_label = format_byte_size(bytes);

    let brand_card = div()
        .w_full()
        .bg(palette.pref_card_bg)
        .rounded(px(10.))
        .border_1()
        .border_color(if palette.is_dark {
            palette.card_border
        } else {
            gpui::rgba(0x00000008)
        })
        .px(px(20.))
        .py(px(20.))
        .flex()
        .items_center()
        .gap(px(16.))
        .child(brand_logo(54.))
        .child(
            div()
                .flex_1()
                .min_w_0()
                .flex()
                .flex_col()
                .gap(px(6.))
                .child(
                    div()
                        .flex()
                        .items_center()
                        .gap(px(8.))
                        .child(
                            div()
                                .text_size(px(19.))
                                .font_weight(gpui::FontWeight::BOLD)
                                .text_color(palette.text_primary)
                                .child("SnapPaste"),
                        )
                        .child(
                            div()
                                .text_size(px(11.5))
                                .px(px(7.))
                                .py(px(2.))
                                .rounded(px(4.))
                                .bg(palette.primary_soft)
                                .text_color(palette.primary)
                                .child(format!("v{}", env!("CARGO_PKG_VERSION"))),
                        ),
                )
                .child(
                    div()
                        .w_full()
                        .text_size(px(13.))
                        .text_color(palette.text_secondary)
                        .child(if is_en {
                            "Fast, native desktop clipboard manager"
                        } else {
                            "轻量极速的原生桌面剪贴板工具"
                        }),
                ),
        )
        .into_any_element();

    let stat_item = |label: &'static str, value: String| {
        div()
            .flex_1()
            .flex()
            .flex_col()
            .items_center()
            .gap(px(4.))
            .py(px(16.))
            .child(
                div()
                    .text_size(px(18.))
                    .font_weight(gpui::FontWeight::BOLD)
                    .text_color(palette.text_primary)
                    .child(value),
            )
            .child(
                div()
                    .text_size(px(12.))
                    .text_color(palette.text_secondary)
                    .child(label),
            )
    };

    let stats_section = setting_section(
        if is_en { "Database Overview" } else { "数据概览" },
        palette,
        vec![
            div()
                .w_full()
                .flex()
                .items_center()
                .child(stat_item(
                    if is_en { "Total entries" } else { "历史记录" },
                    total.to_string(),
                ))
                .child(div().w(px(1.)).h(px(36.)).bg(palette.divider))
                .child(stat_item(
                    if is_en { "Starred" } else { "已收藏" },
                    favs.to_string(),
                ))
                .child(div().w(px(1.)).h(px(36.)).bg(palette.divider))
                .child(stat_item(
                    if is_en { "Disk usage" } else { "占用空间" },
                    size_label,
                ))
                .into_any_element(),
        ],
    );

    let d1 = data_dir.clone();
    let d2 = logs_dir.clone();
    let info_section = setting_section(
        if is_en { "Runtime & Links" } else { "运行环境与快捷入口" },
        palette,
        vec![
            setting_row(
                if is_en { "Software Info" } else { "软件信息" },
                Some(if is_en {
                    "Copy app and runtime info for troubleshooting"
                } else {
                    "复制软件与运行环境信息，便于反馈与排查问题"
                }),
                palette,
                ant_outline_btn(
                    "about-copy-info",
                    if is_en { "Copy" } else { "复制" },
                    palette,
                    cx.listener(move |this, _, _, cx| {
                        let info = serde_json::json!({
                            "appName": "SnapPaste",
                            "appVersion": env!("CARGO_PKG_VERSION"),
                            "engine": "Pure Rust + GPUI 0.3 (Direct3D 11)",
                            "platform": std::env::consts::OS,
                            "arch": std::env::consts::ARCH,
                        })
                        .to_string();
                        let fake = ClipItem {
                            id: 0,
                            kind: ClipKind::PlainText,
                            text_content: info,
                            html_content: None,
                            image_path: None,
                            image_width: None,
                            image_height: None,
                            file_paths: vec![],
                            icon_path: None,
                            byte_size: 0,
                            char_count: 0,
                            content_hash: String::new(),
                            is_favorite: false,
                            note: None,
                            created_at: 0,
                            updated_at: 0,
                        };
                        let _ = paste::write_to_clipboard(&fake, true);
                        this.status_message = Some(if is_en {
                            "Copied software info".to_string()
                        } else {
                            "已复制软件信息".to_string()
                        });
                        cx.notify();
                    }),
                )
                .into_any_element(),
            ),
            setting_row(
                if is_en { "Render Engine" } else { "渲染引擎" },
                Some("Direct3D 11 · DirectWrite ClearType · GPUI 0.3"),
                palette,
                div()
                    .text_size(px(13.))
                    .text_color(palette.text_secondary)
                    .child("Rust 2024")
                    .into_any_element(),
            ),
            setting_row(
                if is_en { "Data directory" } else { "数据目录" },
                None,
                palette,
                ant_outline_btn(
                    "about-open-data",
                    if is_en { "Open" } else { "打开文件夹" },
                    palette,
                    move |_, _, _| system::open_folder_in_explorer(&d1),
                )
                .into_any_element(),
            ),
            setting_row(
                if is_en { "Logs directory" } else { "日志目录" },
                None,
                palette,
                ant_outline_btn(
                    "about-open-logs",
                    if is_en { "Open" } else { "打开文件夹" },
                    palette,
                    move |_, _, _| system::open_folder_in_explorer(&d2),
                )
                .into_any_element(),
            ),
        ],
    );

    div()
        .w_full()
        .flex()
        .flex_col()
        .gap(px(20.))
        .child(brand_card)
        .child(stats_section)
        .child(info_section)
        .into_any_element()
}
