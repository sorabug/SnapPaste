use crate::models::{AppSettings, Category, ClipItem, ThemeMode};
use crate::platform::{BRIDGE, PlatformEvent, hotkey, system, tray::TrayHandle, window_ctrl};
use crate::storage::Database;
use async_channel::Sender;
use gpui::{App, AppContext, Global, WindowHandle};
use std::path::PathBuf;
use std::sync::atomic::Ordering;

pub struct AppShared {
    pub settings: AppSettings,
    pub db: Database,
    pub data_dir: PathBuf,
    pub logs_dir: PathBuf,
    pub event_tx: Sender<PlatformEvent>,
    pub tray: TrayHandle,
    pub main_handle: Option<WindowHandle<gpui_component::Root>>,
    pub pref_handle: Option<WindowHandle<gpui_component::Root>>,
    pub main_view: Option<gpui::Entity<crate::ui::main_window::MainWindow>>,
    pub pref_view: Option<gpui::Entity<crate::ui::pref_window::PrefWindow>>,
    pub main_opening: bool,
    pub main_shown_once: bool,
    pub main_default_phys_size: Option<(i32, i32)>,
    pub hide_trim_generation: u64,
}

impl Global for AppShared {}

impl AppShared {
    pub fn is_dark(&self) -> bool {
        match self.settings.theme_mode {
            ThemeMode::Light => false,
            ThemeMode::Dark => true,
            ThemeMode::System => system::is_windows_dark_mode(),
        }
    }

    pub fn is_en(&self) -> bool {
        self.settings.language.is_en()
    }

    pub fn sync_bridge_flags(&self) {
        BRIDGE
            .copy_as_plain
            .store(self.settings.copy_as_plain, Ordering::SeqCst);
        BRIDGE
            .copy_sound
            .store(self.settings.copy_sound, Ordering::SeqCst);
    }

    pub fn save_settings(&self) {
        let _ = self.settings.save(&self.data_dir);
    }

    pub fn apply_settings_side_effects(cx: &mut App, reload_hk: bool) -> Vec<String> {
        let (is_dark, show_taskbar, show_tray, event_tx, settings_clone, mv_opt, pv_opt) = {
            let shared = cx.global::<AppShared>();
            shared.sync_bridge_flags();
            shared.save_settings();
            (
                shared.is_dark(),
                shared.settings.show_taskbar_icon,
                shared.settings.show_tray_icon,
                shared.event_tx.clone(),
                shared.settings.clone(),
                shared.main_view.clone(),
                shared.pref_view.clone(),
            )
        };

        let failed_hotkeys = if reload_hk {
            hotkey::reload_hotkeys(settings_clone)
        } else {
            Vec::new()
        };

        let main_hwnd = BRIDGE.main_hwnd.load(Ordering::SeqCst);
        let pref_hwnd = BRIDGE.pref_hwnd.load(Ordering::SeqCst);
        if main_hwnd != 0 {
            window_ctrl::apply_win11_style(main_hwnd, is_dark, show_taskbar);
        }
        if pref_hwnd != 0 {
            window_ctrl::apply_win11_style(pref_hwnd, is_dark, true);
        }

        cx.global_mut::<AppShared>()
            .tray
            .set_visible(show_tray, event_tx);

        crate::ui::theme::sync_gpui_component_theme(is_dark, cx);

        // Defer view updates so callers inside MainWindow / PrefWindow listeners
        // never trigger a re-entrant entity borrow panic.
        cx.defer(move |cx| {
            if let Some(mv) = mv_opt {
                mv.update(cx, |v, cx| v.on_settings_changed(cx));
            }
            if let Some(pv) = pv_opt {
                pv.update(cx, |v, cx| v.on_settings_changed(cx));
            }
            cx.refresh_windows();
        });

        failed_hotkeys
    }

    pub fn reload_main_items(cx: &mut App) {
        let mv_opt = cx.global::<AppShared>().main_view.clone();
        cx.defer(move |cx| {
            if let Some(mv) = mv_opt {
                mv.update(cx, |v, cx| v.reload_items(cx));
            }
        });
    }

    /// Ensure the Main Clipboard Window exists (creating it if needed).
    /// Supports Strategy B: silent pre-warm (`show_immediately = false`) creates the window hidden
    /// and immediately trims idle caches + working set so the first `Alt + C` is < 20ms.
    pub fn ensure_main_window(cx: &mut App, show_immediately: bool) {
        let (already_open, is_opening, settings, is_dark) = {
            let s = cx.global::<AppShared>();
            (
                s.main_handle.is_some() || BRIDGE.main_hwnd.load(Ordering::SeqCst) != 0,
                s.main_opening,
                s.settings.clone(),
                s.is_dark(),
            )
        };
        if already_open {
            if show_immediately {
                Self::show_main_window(cx);
            }
            return;
        }
        if is_opening {
            return;
        }

        cx.global_mut::<AppShared>().main_opening = true;

        // Always initialize WindowOptions with clean logical 360x610 centered bounds
        // (physical last_window_pos is applied via Win32 SetWindowPos on show, avoiding DPI double-scaling)
        let bounds = gpui::Bounds::centered(None, gpui::size(gpui::px(360.), gpui::px(610.)), cx);

        let show_taskbar = settings.show_taskbar_icon;
        let options = gpui::WindowOptions {
            window_bounds: Some(gpui::WindowBounds::Windowed(bounds)),
            window_min_size: Some(gpui::size(gpui::px(320.), gpui::px(440.))),
            titlebar: None,
            is_movable: true,
            show: show_immediately,
            app_owns_titlebar_drag: false,
            ..Default::default()
        };

        let open_task = cx.open_window(options, move |window, cx| {
            let hwnd = window_ctrl::hwnd_from_window(window).unwrap_or(0);
            BRIDGE.main_hwnd.store(hwnd, Ordering::SeqCst);
            let scale = window.scale_factor().max(1.0);
            let phys_w = (360.0 * scale).round() as i32;
            let phys_h = (610.0 * scale).round() as i32;
            cx.global_mut::<AppShared>().main_default_phys_size = Some((phys_w, phys_h));
            if hwnd != 0 {
                window_ctrl::apply_win11_style(hwnd, is_dark, show_taskbar);
                // When opened with `show: false`, gpui_platform_windows skips SetWindowPlacement and leaves
                // the HWND at Windows' CW_USEDEFAULT (~1900x1100). Resize immediately to exact 360x610!
                window_ctrl::set_window_size_no_show(hwnd, phys_w, phys_h);
            }

            let view = cx.new(|cx| crate::ui::main_window::MainWindow::new(window, cx));
            cx.global_mut::<AppShared>().main_view = Some(view.clone());
            cx.new(|cx| gpui_component::Root::new(view, window, cx))
        });

        cx.spawn(async move |cx| {
            if let Ok(handle) = open_task.await {
                let _ = cx.update(|cx| {
                    {
                        let shared = cx.global_mut::<AppShared>();
                        shared.main_handle = Some(handle);
                        shared.main_opening = false;
                    }
                    // Ensure HWND stays exact 360x610 even after gpui's post-create hook runs
                    let main_hwnd = BRIDGE.main_hwnd.load(Ordering::SeqCst);
                    if let Some((pw, ph)) = cx.global::<AppShared>().main_default_phys_size {
                        if !show_immediately {
                            window_ctrl::set_window_size_no_show(main_hwnd, pw, ph);
                        }
                    }
                    BRIDGE
                        .is_main_visible
                        .store(show_immediately, Ordering::SeqCst);
                    if show_immediately {
                        Self::show_main_window(cx);
                    } else {
                        // Strategy B: trim immediately after hidden pre-warm finishes
                        Self::schedule_hide_trim(cx, std::time::Duration::from_millis(800));
                    }
                });
            } else {
                let _ = cx.update(|cx| {
                    cx.global_mut::<AppShared>().main_opening = false;
                });
            }
        })
        .detach();
    }

    pub fn toggle_main_window(cx: &mut App) {
        let main_hwnd = BRIDGE.main_hwnd.load(Ordering::SeqCst);
        if main_hwnd == 0 {
            Self::ensure_main_window(cx, true);
            return;
        }
        if window_ctrl::is_window_visible(main_hwnd) {
            Self::hide_main_window(cx);
        } else {
            Self::show_main_window(cx);
        }
    }

    pub fn show_main_window(cx: &mut App) {
        let main_hwnd = BRIDGE.main_hwnd.load(Ordering::SeqCst);
        if main_hwnd == 0 {
            Self::ensure_main_window(cx, true);
            return;
        }
        // Cancel any pending hide-trim timer
        {
            let shared = cx.global_mut::<AppShared>();
            shared.hide_trim_generation = shared.hide_trim_generation.wrapping_add(1);
        }
        let (settings_clone, mv_opt, default_phys_size, first_show) = {
            let shared = cx.global_mut::<AppShared>();
            let first = !shared.main_shown_once;
            shared.main_shown_once = true;
            (
                shared.settings.clone(),
                shared.main_view.clone(),
                shared.main_default_phys_size,
                first,
            )
        };
        if let Some(mv) = mv_opt {
            mv.update(cx, |v, cx| {
                v.on_activated(&settings_clone, cx);
            });
        }
        window_ctrl::show_main_window(main_hwnd, &settings_clone, default_phys_size, first_show);
    }

    pub fn hide_main_window(cx: &mut App) {
        let main_hwnd = BRIDGE.main_hwnd.load(Ordering::SeqCst);
        if main_hwnd == 0 {
            return;
        }
        if let Some(pos) = window_ctrl::hide_main_window(main_hwnd) {
            let shared = cx.global_mut::<AppShared>();
            if shared.settings.window_position == crate::models::WindowPosition::Remember {
                shared.settings.last_window_pos = Some(pos);
                shared.save_settings();
            }
        }
        // Debounce 3s after hide, then release GPU image cache, SQLite pages, and OS working set
        Self::schedule_hide_trim(cx, std::time::Duration::from_secs(3));
    }

    fn schedule_hide_trim(cx: &mut App, delay: std::time::Duration) {
        let trim_gen = {
            let shared = cx.global_mut::<AppShared>();
            shared.hide_trim_generation = shared.hide_trim_generation.wrapping_add(1);
            shared.hide_trim_generation
        };
        cx.spawn(async move |cx| {
            cx.background_executor().timer(delay).await;
            let _ = cx.update(|cx| {
                let (cur_gen, main_handle, main_view) = {
                    let s = cx.global::<AppShared>();
                    (s.hide_trim_generation, s.main_handle, s.main_view.clone())
                };
                if cur_gen != trim_gen || BRIDGE.is_main_visible.load(Ordering::SeqCst) {
                    return;
                }
                if let (Some(handle), Some(mv)) = (main_handle, main_view) {
                    let _ = handle.update(cx, |_, window, cx| {
                        mv.update(cx, |view, cx| {
                            view.clear_caches_on_hide(window, cx);
                        });
                    });
                }
                cx.global::<AppShared>().db.shrink_memory();
                system::trim_process_working_set();
                crate::logger::info("Idle memory trim executed (image cache + SQLite + working set)");
            });
        })
        .detach();
    }

    pub fn trim_idle_memory(cx: &mut App) {
        cx.global::<AppShared>().db.shrink_memory();
        system::trim_process_working_set();
    }

    pub fn open_or_focus_pref(cx: &mut App) {
        let existing_handle = cx.global::<AppShared>().pref_handle;
        if let Some(handle) = existing_handle {
            let pref_hwnd = BRIDGE.pref_hwnd.load(Ordering::SeqCst);
            if pref_hwnd != 0 {
                window_ctrl::focus_window(pref_hwnd);
                let _ = handle.update(cx, |_, window, cx| {
                    window.activate_window();
                    cx.notify();
                });
                return;
            }
        }

        // Open new Preferences window (700 x 715 px matching screenshots 6-11)
        let bounds = gpui::Bounds::centered(
            None,
            gpui::size(gpui::px(700.), gpui::px(715.)),
            cx,
        );
        let options = gpui::WindowOptions {
            window_bounds: Some(gpui::WindowBounds::Windowed(bounds)),
            window_min_size: Some(gpui::size(gpui::px(640.), gpui::px(580.))),
            titlebar: None,
            is_movable: true,
            app_owns_titlebar_drag: false,
            ..Default::default()
        };

        let is_dark = cx.global::<AppShared>().is_dark();
        let open_task = cx.open_window(options, move |window, cx| {
            let hwnd = window_ctrl::hwnd_from_window(window).unwrap_or(0);
            BRIDGE.pref_hwnd.store(hwnd, Ordering::SeqCst);
            if hwnd != 0 {
                window_ctrl::apply_win11_style(hwnd, is_dark, true);
            }

            let view = cx.new(|cx| crate::ui::pref_window::PrefWindow::new(window, cx));
            cx.global_mut::<AppShared>().pref_view = Some(view.clone());
            cx.new(|cx| gpui_component::Root::new(view, window, cx))
        });

        cx.spawn(async move |cx| {
            if let Ok(handle) = open_task.await {
                let _ = cx.update(|cx| {
                    cx.global_mut::<AppShared>().pref_handle = Some(handle);
                });
            }
        })
        .detach();
    }

    pub fn clear_pref_refs(cx: &mut App) {
        cx.global_mut::<AppShared>().pref_handle = None;
        cx.global_mut::<AppShared>().pref_view = None;
        BRIDGE.pref_hwnd.store(0, Ordering::SeqCst);
    }

    #[allow(dead_code)]
    pub fn close_pref_window(cx: &mut App) {
        let handle = cx.global_mut::<AppShared>().pref_handle.take();
        cx.global_mut::<AppShared>().pref_view = None;
        BRIDGE.pref_hwnd.store(0, Ordering::SeqCst);
        if let Some(h) = handle {
            let _ = h.update(cx, |_, window, _| {
                window.remove_window();
            });
        }
    }

    pub fn query_items_page(
        &self,
        category: Category,
        search: &str,
        limit: usize,
        offset: usize,
    ) -> Vec<ClipItem> {
        self.db
            .query_items_page(category, search, limit, offset)
            .unwrap_or_default()
    }

    pub fn get_item_by_id(&self, id: i64) -> Option<ClipItem> {
        self.db.get_item_by_id(id).ok().flatten()
    }

    pub fn get_nth_all_item(&self, index: usize) -> Option<ClipItem> {
        self.db.get_nth_all_item(index).ok().flatten()
    }

    pub fn prune_and_reload(cx: &mut App) {
        let (days, max_items) = {
            let s = &cx.global::<AppShared>().settings;
            (s.retention_days, s.max_items)
        };
        let _ = cx.global::<AppShared>().db.prune_history(days, max_items);
        Self::reload_main_items(cx);
    }
}
