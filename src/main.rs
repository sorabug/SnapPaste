#![cfg_attr(not(debug_assertions), windows_subsystem = "windows")]

mod app_state;
mod assets;
mod logger;
mod models;
mod platform;
mod storage;
mod ui;

use app_state::AppShared;
use assets::SnapAssets;
use gpui::App;
use models::{AppSettings, default_data_dir, default_logs_dir};
use platform::{BRIDGE, PlatformEvent, clipboard_listener, hotkey, system, tray, window_ctrl};
use std::fs;
use std::sync::atomic::Ordering;
use storage::Database;

fn main() {
    #[cfg(target_os = "windows")]
    if !acquire_single_instance_mutex() {
        return;
    }

    let logs_dir = default_logs_dir();
    let _ = fs::create_dir_all(&logs_dir);
    logger::init(logs_dir.clone());
    models::settings::migrate_legacy_data_dir_if_needed();

    std::panic::set_hook(Box::new(|info| {
        let loc = info
            .location()
            .map(|l| format!("{}:{}:{}", l.file(), l.line(), l.column()))
            .unwrap_or_else(|| "unknown".to_string());
        let payload = if let Some(s) = info.payload().downcast_ref::<&str>() {
            (*s).to_string()
        } else if let Some(s) = info.payload().downcast_ref::<String>() {
            s.clone()
        } else {
            "non-string panic payload".to_string()
        };
        logger::error(&format!("PANIC at {}: {}", loc, payload));
    }));

    let default_dir = default_data_dir();
    let mut settings = AppSettings::load(&default_dir);
    let data_dir = settings.effective_data_dir();
    if data_dir != default_dir {
        settings = AppSettings::load(&data_dir);
        if settings.custom_data_dir.is_none() {
            settings.custom_data_dir = Some(data_dir.to_string_lossy().to_string());
        }
    }

    let db = Database::open(&data_dir).expect("failed to initialize SnapPaste database");
    let _ = db.prune_history(settings.retention_days, settings.max_items);

    let (event_tx, event_rx) = async_channel::unbounded::<PlatformEvent>();

    BRIDGE
        .copy_as_plain
        .store(settings.copy_as_plain, Ordering::SeqCst);
    BRIDGE
        .copy_sound
        .store(settings.copy_sound, Ordering::SeqCst);

    // Start Win32 background listeners (EcoPaste-grade clipboard-rs + foreground hook + hotkeys)
    clipboard_listener::start_clipboard_listener(event_tx.clone(), data_dir.clone());
    hotkey::start_hotkey_listener(event_tx.clone(), settings.clone());
    window_ctrl::start_foreground_observer();
    let tray_handle = tray::TrayHandle::new(event_tx.clone(), settings.show_tray_icon);

    let initial_silent = settings.silent_start;
    let initial_dark = match settings.theme_mode {
        models::ThemeMode::Light => false,
        models::ThemeMode::Dark => true,
        models::ThemeMode::System => system::is_windows_dark_mode(),
    };

    gpui_platform::application()
        .with_assets(SnapAssets)
        .run(move |cx: &mut App| {
            gpui_component::init(cx);
            ui::theme::sync_gpui_component_theme(initial_dark, cx);

            cx.set_global(AppShared {
                settings: settings.clone(),
                db,
                data_dir,
                logs_dir,
                event_tx,
                tray: tray_handle,
                main_handle: None,
                pref_handle: None,
                main_view: None,
                pref_view: None,
                main_opening: false,
                main_shown_once: false,
                main_default_phys_size: None,
                hide_trim_generation: 0,
            });

            if !initial_silent {
                AppShared::ensure_main_window(cx, true);
            } else {
                // Strategy B: on silent start, delay D3D11 window pre-warm by 3s so boot stays light,
                // then pre-warm hidden and immediately trim working set so first Alt+C is instant (<20ms).
                cx.spawn(async move |cx| {
                    cx.background_executor()
                        .timer(std::time::Duration::from_secs(3))
                        .await;
                    let _ = cx.update(|cx| {
                        AppShared::ensure_main_window(cx, false);
                    });
                })
                .detach();
            }

            // Spawn async bridge consuming Win32 events inside GPUI's event loop
            cx.spawn(async move |cx| {
                while let Ok(event) = event_rx.recv().await {
                    let should_quit = cx.update(|cx| {
                        match event {
                            PlatformEvent::ClipboardCaptured(item) => {
                                let (auto_sort, days, max_items) = {
                                    let s = &cx.global::<AppShared>().settings;
                                    (s.auto_sort, s.retention_days, s.max_items)
                                };
                                let db = &cx.global::<AppShared>().db;
                                match db.insert_or_bump(&item, auto_sort) {
                                    Ok(id) => {
                                        logger::info(&format!(
                                            "Saved item id={} kind={:?} to DB",
                                            id, item.kind
                                        ));
                                    }
                                    Err(e) => {
                                        logger::error(&format!("DB insert_or_bump failed: {}", e));
                                    }
                                }
                                let _ = db.prune_history(days, max_items);
                                AppShared::reload_main_items(cx);
                            }
                            PlatformEvent::ToggleMainWindow => {
                                AppShared::toggle_main_window(cx);
                            }
                            PlatformEvent::OpenPrefWindow => {
                                AppShared::open_or_focus_pref(cx);
                            }
                            PlatformEvent::PasteSelectedPlain => {
                                if let Some(mv) = cx.global::<AppShared>().main_view.clone() {
                                    mv.update(cx, |v, cx| v.paste_selected(true, cx));
                                }
                            }
                            PlatformEvent::QuickPasteIndex(idx) => {
                                if let Some(mv) = cx.global::<AppShared>().main_view.clone() {
                                    mv.update(cx, |v, cx| v.quick_paste_index(idx, cx));
                                }
                            }
                            PlatformEvent::QuitApp => {
                                cx.quit();
                                return true;
                            }
                        }
                        false
                    });
                    if should_quit {
                        break;
                    }
                }
            })
            .detach();
        });
}

#[cfg(target_os = "windows")]
fn acquire_single_instance_mutex() -> bool {
    use windows::Win32::Foundation::{ERROR_ALREADY_EXISTS, GetLastError};
    use windows::Win32::System::Threading::CreateMutexW;
    use windows::core::w;

    unsafe {
        let handle = CreateMutexW(None, false, w!("Local\\SnapPasteSingleInstance"));
        if handle.is_err() {
            return true;
        }
        if GetLastError() == ERROR_ALREADY_EXISTS {
            return false;
        }
        // Keep handle leaked for process lifetime
        std::mem::forget(handle);
        true
    }
}
