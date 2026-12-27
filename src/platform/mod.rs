pub mod clipboard_listener;
pub mod hotkey;
pub mod paste;
pub mod shell_icon;
pub mod system;
pub mod tray;
pub mod window_ctrl;

use crate::models::ClipItem;
use std::sync::atomic::{AtomicBool, AtomicI64, AtomicIsize, Ordering};

#[derive(Debug, Clone)]
pub enum PlatformEvent {
    ClipboardCaptured(ClipItem),
    ToggleMainWindow,
    OpenPrefWindow,
    PasteSelectedPlain,
    QuickPasteIndex(usize),
    QuitApp,
}

/// Shared atomic state coordinating the Win32 threads and GPUI UI.
pub struct SharedBridge {
    pub main_hwnd: AtomicIsize,
    pub pref_hwnd: AtomicIsize,
    pub last_target_hwnd: AtomicIsize,
    pub is_main_visible: AtomicBool,
    pub is_pinned: AtomicBool,
    pub ignore_clipboard_until_ms: AtomicI64,
    pub copy_as_plain: AtomicBool,
    pub copy_sound: AtomicBool,
}

impl SharedBridge {
    pub const fn new() -> Self {
        Self {
            main_hwnd: AtomicIsize::new(0),
            pref_hwnd: AtomicIsize::new(0),
            last_target_hwnd: AtomicIsize::new(0),
            is_main_visible: AtomicBool::new(false),
            is_pinned: AtomicBool::new(false),
            ignore_clipboard_until_ms: AtomicI64::new(0),
            copy_as_plain: AtomicBool::new(false),
            copy_sound: AtomicBool::new(false),
        }
    }

    pub fn suppress_clipboard_capture(&self, duration_ms: i64) {
        let now = chrono::Utc::now().timestamp_millis();
        self.ignore_clipboard_until_ms
            .store(now + duration_ms, Ordering::SeqCst);
    }

    pub fn should_ignore_clipboard(&self) -> bool {
        let now = chrono::Utc::now().timestamp_millis();
        now < self.ignore_clipboard_until_ms.load(Ordering::SeqCst)
    }
}

pub static BRIDGE: SharedBridge = SharedBridge::new();
