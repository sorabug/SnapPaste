use crate::app_state::AppShared;
use crate::models::default_data_dir;
use crate::platform::system;
use crate::storage::{
    Database, backup,
    ecopaste::{self, MigrationProgress, MigrationStage, MigrationUpdate},
};
use crate::ui::pref_window::PrefWindow;
use crate::ui::theme::SnapPalette;
use crate::ui::widgets::{ant_outline_btn, migration_progress_card, setting_section};
use gpui::{
    AnyElement, Context, InteractiveElement, IntoElement, ParentElement, StatefulInteractiveElement,
    Styled, div, prelude::FluentBuilder, px, rgb, svg,
};

/// 1:1 with 11.png + EcoPaste direct migration card
pub fn render(
    this: &mut PrefWindow,
    palette: SnapPalette,
    is_en: bool,
    cx: &mut Context<PrefWindow>,
) -> AnyElement {
    let (data_dir, logs_dir) = {
        let s = cx.global::<AppShared>();
        (s.data_dir.clone(), s.logs_dir.clone())
    };
    let data_dir_str = data_dir.to_string_lossy().to_string();
    let logs_dir_str = logs_dir.to_string_lossy().to_string();
    let data_dir_open = data_dir.clone();
    let logs_dir_open = logs_dir.clone();

    let section_storage = setting_section(
        if is_en { "Storage" } else { "存储设置" },
        palette,
        vec![
            div()
                .w_full()
                .px(px(18.))
                .py(px(14.))
                .flex()
                .items_center()
                .justify_between()
                .gap(px(16.))
                .child(
                    div()
                        .id("data-dir-open")
                        .occlude()
                        .flex_1()
                        .min_w_0()
                        .flex()
                        .flex_col()
                        .gap(px(4.))
                        .cursor_pointer()
                        .on_click(move |_, _, _| {
                            system::open_folder_in_explorer(&data_dir_open);
                        })
                        .child(
                            div()
                                .text_size(px(14.))
                                .text_color(palette.text_primary)
                                .child(if is_en {
                                    "Data directory"
                                } else {
                                    "数据存储路径"
                                }),
                        )
                        .child(
                            div()
                                .text_size(px(12.))
                                .text_color(palette.text_secondary)
                                .truncate()
                                .child(data_dir_str),
                        ),
                )
                .child(
                    div()
                        .h(px(32.))
                        .rounded(px(6.))
                        .border_1()
                        .border_color(palette.input_border)
                        .bg(palette.input_bg)
                        .flex()
                        .items_center()
                        .overflow_hidden()
                        .flex_shrink_0()
                        .child(
                            div()
                                .id("btn-pick-data-dir")
                                .occlude()
                                .w(px(36.))
                                .h_full()
                                .flex()
                                .items_center()
                                .justify_center()
                                .cursor_pointer()
                                .hover(move |s| s.bg(palette.hover_bg))
                                .on_click(cx.listener(move |this, _, _, cx| {
                                    if let Some(folder) = rfd::FileDialog::new().pick_folder() {
                                        let msg = {
                                            let shared = cx.global_mut::<AppShared>();
                                            shared.settings.custom_data_dir =
                                                Some(folder.to_string_lossy().to_string());
                                            shared.save_settings();
                                            if let Ok(new_db) = Database::open(&folder) {
                                                shared.data_dir = folder;
                                                shared.db = new_db;
                                                Some(if is_en {
                                                    "Data directory updated".to_string()
                                                } else {
                                                    "已更新数据存储路径".to_string()
                                                })
                                            } else {
                                                None
                                            }
                                        };
                                        if let Some(msg) = msg {
                                            AppShared::reload_main_items(cx);
                                            this.status_message = Some(msg);
                                            cx.notify();
                                        }
                                    }
                                }))
                                .child(
                                    svg()
                                        .path("icons/folder-cog.svg")
                                        .size(px(16.))
                                        .text_color(palette.text_primary),
                                ),
                        )
                        .child(div().w(px(1.)).h_full().bg(palette.input_border))
                        .child(
                            div()
                                .id("btn-reset-data-dir")
                                .occlude()
                                .w(px(36.))
                                .h_full()
                                .flex()
                                .items_center()
                                .justify_center()
                                .cursor_pointer()
                                .hover(move |s| s.bg(palette.hover_bg))
                                .on_click(cx.listener(move |this, _, _, cx| {
                                    let def = default_data_dir();
                                    let ok = {
                                        let shared = cx.global_mut::<AppShared>();
                                        shared.settings.custom_data_dir = None;
                                        if let Ok(new_db) = Database::open(&def) {
                                            shared.data_dir = def;
                                            shared.db = new_db;
                                            shared.save_settings();
                                            true
                                        } else {
                                            false
                                        }
                                    };
                                    if ok {
                                        AppShared::reload_main_items(cx);
                                        this.status_message = Some(if is_en {
                                            "Reset to default directory".to_string()
                                        } else {
                                            "已重置为默认存储路径".to_string()
                                        });
                                        cx.notify();
                                    }
                                }))
                                .child(
                                    svg()
                                        .path("icons/rotate-ccw.svg")
                                        .size(px(15.))
                                        .text_color(palette.text_secondary),
                                ),
                        ),
                )
                .into_any_element(),
            div()
                .id("logs-dir-open")
                .occlude()
                .w_full()
                .px(px(18.))
                .py(px(14.))
                .flex()
                .flex_col()
                .gap(px(4.))
                .cursor_pointer()
                .hover(move |s| s.bg(palette.hover_bg))
                .on_click(move |_, _, _| {
                    system::open_folder_in_explorer(&logs_dir_open);
                })
                .child(
                    div()
                        .text_size(px(14.))
                        .text_color(palette.text_primary)
                        .child(if is_en { "Logs directory" } else { "日志存储路径" }),
                )
                .child(
                    div()
                        .text_size(px(12.))
                        .text_color(palette.text_secondary)
                        .truncate()
                        .child(logs_dir_str),
                )
                .into_any_element(),
        ],
    );

    let section_io = setting_section(
        if is_en {
            "Import & Export"
        } else {
            "导入和导出"
        },
        palette,
        vec![
            div()
                .w_full()
                .p(px(16.))
                .flex()
                .gap(px(14.))
                .child(
                    div()
                        .id("btn-import-data")
                        .occlude()
                        .flex_1()
                        .h(px(112.))
                        .rounded(px(8.))
                        .bg(palette.backup_tile_bg)
                        .flex()
                        .flex_col()
                        .items_center()
                        .justify_center()
                        .gap(px(10.))
                        .cursor_pointer()
                        .hover(move |s| s.bg(palette.backup_tile_hover))
                        .on_click(cx.listener(move |this, _, _, cx| {
                            if let Some(zip_path) = rfd::FileDialog::new()
                                .add_filter("SnapPaste Backup", &["zip"])
                                .pick_file()
                            {
                                let data_dir = cx.global::<AppShared>().data_dir.clone();
                                let res = backup::import_backup(&zip_path, &data_dir);
                                match res {
                                    Ok(()) => {
                                        {
                                            let shared = cx.global_mut::<AppShared>();
                                            if let Ok(db) = Database::open(&data_dir) {
                                                shared.db = db;
                                            }
                                            shared.settings =
                                                crate::models::AppSettings::load(&data_dir);
                                        }
                                        AppShared::apply_settings_side_effects(cx, true);
                                        AppShared::reload_main_items(cx);
                                        this.status_message = Some(if is_en {
                                            "Backup imported successfully".to_string()
                                        } else {
                                            "数据导入成功".to_string()
                                        });
                                    }
                                    Err(e) => {
                                        this.status_message = Some(format!(
                                            "{}: {}",
                                            if is_en { "Import failed" } else { "导入失败" },
                                            e
                                        ));
                                    }
                                }
                                cx.notify();
                            }
                        }))
                        .child(
                            svg()
                                .path("icons/database-import.svg")
                                .size(px(30.))
                                .text_color(palette.text_primary),
                        )
                        .child(
                            div()
                                .text_size(px(14.))
                                .text_color(palette.text_primary)
                                .child(if is_en { "Import Data" } else { "导入数据" }),
                        ),
                )
                .child(
                    div()
                        .id("btn-export-data")
                        .occlude()
                        .flex_1()
                        .h(px(112.))
                        .rounded(px(8.))
                        .bg(palette.backup_tile_bg)
                        .flex()
                        .flex_col()
                        .items_center()
                        .justify_center()
                        .gap(px(10.))
                        .cursor_pointer()
                        .hover(move |s| s.bg(palette.backup_tile_hover))
                        .on_click(cx.listener(move |this, _, _, cx| {
                            let default_name = format!(
                                "SnapPaste-Backup-{}.zip",
                                chrono::Local::now().format("%Y%m%d")
                            );
                            if let Some(target) = rfd::FileDialog::new()
                                .set_file_name(&default_name)
                                .add_filter("SnapPaste Backup", &["zip"])
                                .save_file()
                            {
                                let data_dir = cx.global::<AppShared>().data_dir.clone();
                                match backup::export_backup(&data_dir, &target) {
                                    Ok(()) => {
                                        this.status_message = Some(if is_en {
                                            "Backup exported successfully".to_string()
                                        } else {
                                            format!("数据导出成功：{}", target.display())
                                        });
                                    }
                                    Err(e) => {
                                        this.status_message = Some(format!(
                                            "{}: {}",
                                            if is_en { "Export failed" } else { "导出失败" },
                                            e
                                        ));
                                    }
                                }
                                cx.notify();
                            }
                        }))
                        .child(
                            svg()
                                .path("icons/database-export.svg")
                                .size(px(30.))
                                .text_color(palette.text_primary),
                        )
                        .child(
                            div()
                                .text_size(px(14.))
                                .text_color(palette.text_primary)
                                .child(if is_en { "Export Data" } else { "导出数据" }),
                        ),
                )
                .into_any_element(),
        ],
    );

    let eco_detected = this.detected_ecopaste.clone();
    let eco_inc_settings = this.migrate_ecopaste_settings;
    let eco_migrating = this.is_migrating;
    let eco_progress = this.migration_progress.clone();
    let eco_anim_frame = this.migration_anim_frame;

    let eco_subtitle = if let Some(ref src) = eco_detected {
        if is_en {
            format!(
                "Detected {} items ({} text, {} images, {} files, {} starred)",
                src.total_items, src.text_count, src.image_count, src.files_count, src.favorite_count
            )
        } else {
            format!(
                "已检测到本地 EcoPaste.db：共 {} 条（文本 {} · 图片 {} · 文件 {} · 收藏 {}）",
                src.total_items, src.text_count, src.image_count, src.files_count, src.favorite_count
            )
        }
    } else if is_en {
        "Import history, images, notes, favorites and settings from EcoPaste.db (read-only)".to_string()
    } else {
        "直接从 EcoPaste.db 只读导入历史记录、图片、备注与收藏（支持手动选择文件）".to_string()
    };

    let section_ecopaste = setting_section(
        if is_en {
            "Migrate from EcoPaste"
        } else {
            "从 EcoPaste 迁移"
        },
        palette,
        vec![
            div()
                .w_full()
                .px(px(18.))
                .py(px(14.))
                .flex()
                .flex_col()
                .gap(px(12.))
                .child(
                    div()
                        .w_full()
                        .flex()
                        .items_center()
                        .justify_between()
                        .gap(px(14.))
                        .child(
                            div()
                                .flex_1()
                                .min_w_0()
                                .flex()
                                .flex_col()
                                .gap(px(4.))
                                .child(
                                    div()
                                        .text_size(px(14.))
                                        .text_color(palette.text_primary)
                                        .child(if is_en {
                                            "EcoPaste SQLite Database"
                                        } else {
                                            "EcoPaste 数据库一键迁移"
                                        }),
                                )
                                .child(
                                    div()
                                        .text_size(px(12.))
                                        .text_color(palette.text_secondary)
                                        .child(eco_subtitle),
                                ),
                        )
                        .child(
                            div()
                                .flex()
                                .items_center()
                                .gap(px(8.))
                                .flex_shrink_0()
                                .when_some(eco_detected.clone(), |row, src| {
                                    row.child(
                                        div()
                                            .id("btn-eco-migrate-now")
                                            .occlude()
                                            .h(px(30.))
                                            .px(px(14.))
                                            .rounded(px(6.))
                                            .bg(palette.primary)
                                            .opacity(if eco_migrating { 0.6 } else { 1.0 })
                                            .flex()
                                            .items_center()
                                            .justify_center()
                                            .text_size(px(13.))
                                            .text_color(rgb(0xFFFFFF))
                                            .cursor_pointer()
                                            .hover(move |s| s.bg(palette.primary_hover))
                                            .on_click(cx.listener(move |this, _, _, cx| {
                                                if !this.is_migrating {
                                                    start_backup_tab_migration(this, src.clone(), cx);
                                                }
                                            }))
                                            .child(if eco_migrating {
                                                if is_en { "Migrating..." } else { "迁移中..." }
                                            } else if is_en {
                                                "Migrate"
                                            } else {
                                                "一键迁移"
                                            }),
                                    )
                                })
                                .child(ant_outline_btn(
                                    "btn-eco-pick-db",
                                    if is_en { "Choose DB..." } else { "选择 EcoPaste.db" },
                                    palette,
                                    cx.listener(move |this, _, _, cx| {
                                        if this.is_migrating {
                                            return;
                                        }
                                        if let Some(path) = rfd::FileDialog::new()
                                            .set_title("选择 EcoPaste.db 数据库文件")
                                            .add_filter("EcoPaste Database", &["db"])
                                            .pick_file()
                                        {
                                            match ecopaste::inspect_ecopaste_path(&path) {
                                                Ok(src) => {
                                                    this.detected_ecopaste = Some(src.clone());
                                                    start_backup_tab_migration(this, src, cx);
                                                }
                                                Err(e) => {
                                                    this.status_message = Some(e);
                                                    cx.notify();
                                                }
                                            }
                                        }
                                    }),
                                )),
                        ),
                )
                .when(eco_migrating, |col| {
                    let fallback = MigrationProgress {
                        stage: MigrationStage::Reading,
                        current: 0,
                        total: eco_detected.as_ref().map(|s| s.total_items).unwrap_or(0),
                        images_copied: 0,
                    };
                    let prog = eco_progress.as_ref().unwrap_or(&fallback);
                    col.child(migration_progress_card(prog, eco_anim_frame, palette, is_en))
                })
                .child(
                    div()
                        .id("eco-inc-settings-toggle")
                        .occlude()
                        .flex()
                        .items_center()
                        .gap(px(8.))
                        .cursor_pointer()
                        .on_click(cx.listener(|this, _, _, cx| {
                            this.migrate_ecopaste_settings = !this.migrate_ecopaste_settings;
                            cx.notify();
                        }))
                        .child(
                            div()
                                .size(px(16.))
                                .rounded(px(4.))
                                .border_1()
                                .border_color(if eco_inc_settings {
                                    palette.primary
                                } else {
                                    palette.input_border
                                })
                                .bg(if eco_inc_settings {
                                    palette.primary
                                } else {
                                    palette.input_bg
                                })
                                .flex()
                                .items_center()
                                .justify_center()
                                .when(eco_inc_settings, |b| {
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
                                .text_size(px(12.5))
                                .text_color(palette.text_secondary)
                                .child(if is_en {
                                    "Also sync EcoPaste preferences from .store.json (keeps SnapPaste hotkeys)"
                                } else {
                                    "同时同步 EcoPaste 偏好设置（自动保留 SnapPaste 快捷键避免冲突）"
                                }),
                        ),
                )
                .into_any_element(),
        ],
    );

    div()
        .w_full()
        .flex()
        .flex_col()
        .gap(px(20.))
        .child(section_storage)
        .child(section_io)
        .child(section_ecopaste)
        .into_any_element()
}

fn start_backup_tab_migration(
    this: &mut PrefWindow,
    src: ecopaste::EcoPasteSource,
    cx: &mut Context<PrefWindow>,
) {
    let include_settings = this.migrate_ecopaste_settings;
    let (data_dir, base_settings) = {
        let shared = cx.global::<AppShared>();
        (
            shared.data_dir.clone(),
            if include_settings {
                Some(shared.settings.clone())
            } else {
                None
            },
        )
    };

    this.is_migrating = true;
    this.status_message = None;
    this.migration_anim_frame = 0;
    this.migration_progress = Some(MigrationProgress {
        stage: MigrationStage::Reading,
        current: 0,
        total: src.total_items,
        images_copied: 0,
    });
    cx.notify();

    let rx = ecopaste::spawn_ecopaste_migration(src, data_dir, base_settings);

    cx.spawn(async move |this, cx| {
        loop {
            cx.background_executor()
                .timer(std::time::Duration::from_millis(60))
                .await;

            let mut latest_progress: Option<MigrationProgress> = None;
            let mut finished = None;

            while let Ok(msg) = rx.try_recv() {
                match msg {
                    MigrationUpdate::Progress(p) => latest_progress = Some(p),
                    MigrationUpdate::Finished(res) => {
                        finished = Some(res);
                        break;
                    }
                }
            }

            if let Some(res) = finished {
                let _ = this.update(cx, |this, cx| {
                    this.is_migrating = false;
                    this.migration_progress = None;
                    let is_en = cx.global::<AppShared>().is_en();
                    match res {
                        Ok((report, migrated_settings)) => {
                            {
                                let shared = cx.global_mut::<AppShared>();
                                if let Some(mut s) = migrated_settings {
                                    s.onboarding_completed = true;
                                    shared.settings = s;
                                } else {
                                    shared.settings.onboarding_completed = true;
                                }
                                shared.save_settings();
                            }
                            AppShared::apply_settings_side_effects(cx, false);
                            AppShared::reload_main_items(cx);
                            this.status_message = Some(if is_en {
                                format!(
                                    "EcoPaste migrated: +{} new, {} merged, {} images copied{}",
                                    report.imported,
                                    report.merged_existing,
                                    report.images_copied,
                                    if report.settings_migrated {
                                        ", settings synced"
                                    } else {
                                        ""
                                    }
                                )
                            } else {
                                format!(
                                    "EcoPaste 迁移成功：新增 {} 条，合并去重 {} 条，复制图片 {} 张{}",
                                    report.imported,
                                    report.merged_existing,
                                    report.images_copied,
                                    if report.settings_migrated {
                                        "，已同步偏好设置"
                                    } else {
                                        ""
                                    }
                                )
                            });
                        }
                        Err(err) => {
                            this.status_message = Some(err);
                        }
                    }
                    cx.notify();
                });
                break;
            }

            let still_alive = this
                .update(cx, |this, cx| {
                    this.migration_anim_frame = this.migration_anim_frame.wrapping_add(1);
                    if let Some(p) = latest_progress {
                        this.migration_progress = Some(p);
                    }
                    cx.notify();
                })
                .is_ok();
            if !still_alive {
                break;
            }
        }
    })
    .detach();
}
