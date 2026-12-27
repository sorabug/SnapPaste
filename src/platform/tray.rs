use crate::platform::PlatformEvent;
use async_channel::Sender;
use std::sync::atomic::{AtomicBool, Ordering};
use tray_icon::menu::{Menu, MenuEvent, MenuItem, PredefinedMenuItem};
use tray_icon::{Icon, MouseButton, MouseButtonState, TrayIcon, TrayIconBuilder, TrayIconEvent};

static TRAY_VISIBLE: AtomicBool = AtomicBool::new(true);

pub struct TrayHandle {
    _tray: Option<TrayIcon>,
}

impl TrayHandle {
    pub fn new(tx: Sender<PlatformEvent>, visible: bool) -> Self {
        TRAY_VISIBLE.store(visible, Ordering::SeqCst);
        let tray = if visible { create_tray(tx) } else { None };
        Self { _tray: tray }
    }

    pub fn set_visible(&mut self, visible: bool, tx: Sender<PlatformEvent>) {
        TRAY_VISIBLE.store(visible, Ordering::SeqCst);
        if visible && self._tray.is_none() {
            self._tray = create_tray(tx);
        } else if !visible {
            self._tray = None;
        }
    }
}

fn create_tray(tx: Sender<PlatformEvent>) -> Option<TrayIcon> {
    let menu = Menu::new();
    let item_open = MenuItem::with_id("open_main", "打开剪贴板", true, None);
    let item_pref = MenuItem::with_id("open_pref", "偏好设置", true, None);
    let item_quit = MenuItem::with_id("quit_app", "退出 SnapPaste", true, None);
    let _ = menu.append(&item_open);
    let _ = menu.append(&item_pref);
    let _ = menu.append(&PredefinedMenuItem::separator());
    let _ = menu.append(&item_quit);

    let icon = load_tray_icon();

    let mut builder = TrayIconBuilder::new()
        .with_menu(Box::new(menu))
        .with_tooltip("SnapPaste - 极速剪贴板")
        .with_menu_on_left_click(false);
    if let Some(icon) = icon {
        builder = builder.with_icon(icon);
    }

    let tray = builder.build().ok()?;

    // Forward click & menu events into async_channel
    let tx_click = tx.clone();
    TrayIconEvent::set_event_handler(Some(move |event: TrayIconEvent| {
        if let TrayIconEvent::Click {
            button: MouseButton::Left,
            button_state: MouseButtonState::Up,
            ..
        } = event
        {
            let _ = tx_click.try_send(PlatformEvent::ToggleMainWindow);
        }
    }));

    MenuEvent::set_event_handler(Some(move |event: MenuEvent| match event.id.0.as_str() {
        "open_main" => {
            let _ = tx.try_send(PlatformEvent::ToggleMainWindow);
        }
        "open_pref" => {
            let _ = tx.try_send(PlatformEvent::OpenPrefWindow);
        }
        "quit_app" => {
            let _ = tx.try_send(PlatformEvent::QuitApp);
        }
        _ => {}
    }));

    Some(tray)
}

fn load_tray_icon() -> Option<Icon> {
    let png_bytes = include_bytes!("../../assets/logo_256.png");
    let img = image::load_from_memory_with_format(png_bytes, image::ImageFormat::Png).ok()?;
    let rgba = img.resize_exact(32, 32, image::imageops::FilterType::Lanczos3).to_rgba8();
    Icon::from_rgba(rgba.into_raw(), 32, 32).ok()
}
