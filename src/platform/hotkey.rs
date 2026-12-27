use crate::models::AppSettings;
use crate::platform::PlatformEvent;
use async_channel::Sender;
use std::sync::OnceLock;
use std::sync::atomic::{AtomicU32, Ordering};
use std::sync::mpsc;
use std::time::Duration;

const ID_OPEN_MAIN: i32 = 1;
const ID_OPEN_PREF: i32 = 2;
const ID_PASTE_PLAIN: i32 = 3;
const ID_QUICK_BASE: i32 = 100; // 101..=109

enum HotkeyCommand {
    Reload {
        settings: AppSettings,
        reply: Option<mpsc::Sender<Vec<String>>>,
    },
    Suspend,
}

static HOTKEY_THREAD_ID: AtomicU32 = AtomicU32::new(0);
static CMD_SLOT: OnceLock<parking_lot::Mutex<Option<HotkeyCommand>>> = OnceLock::new();

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct ParsedHotkey {
    pub modifiers: u32,
    pub vk: u32,
}

/// Parses hotkey string like `"Alt + V"`, `"Ctrl + Shift + C"`, `"Win + Shift"`.
pub fn parse_hotkey(spec: &str) -> Option<ParsedHotkey> {
    const MOD_ALT: u32 = 0x0001;
    const MOD_CONTROL: u32 = 0x0002;
    const MOD_SHIFT: u32 = 0x0004;
    const MOD_WIN: u32 = 0x0008;
    const MOD_NOREPEAT: u32 = 0x4000;

    let trimmed = spec.trim();
    if trimmed.is_empty() {
        return None;
    }

    let mut mods = MOD_NOREPEAT;
    let mut vk: Option<u32> = None;

    for part in trimmed.split('+') {
        let token = part.trim().to_ascii_uppercase();
        match token.as_str() {
            "CTRL" | "CONTROL" => mods |= MOD_CONTROL,
            "ALT" => mods |= MOD_ALT,
            "SHIFT" => mods |= MOD_SHIFT,
            "WIN" | "SUPER" | "META" | "CMD" => mods |= MOD_WIN,
            "SPACE" => vk = Some(0x20),
            "ENTER" | "RETURN" => vk = Some(0x0D),
            "TAB" => vk = Some(0x09),
            "ESC" | "ESCAPE" => vk = Some(0x1B),
            "BACKSPACE" => vk = Some(0x08),
            "UP" => vk = Some(0x26),
            "DOWN" => vk = Some(0x28),
            "LEFT" => vk = Some(0x25),
            "RIGHT" => vk = Some(0x27),
            "INSERT" => vk = Some(0x2D),
            "DELETE" => vk = Some(0x2E),
            "HOME" => vk = Some(0x24),
            "END" => vk = Some(0x23),
            "PAGEUP" => vk = Some(0x21),
            "PAGEDOWN" => vk = Some(0x22),
            "-" | "MINUS" => vk = Some(0xBD),
            "=" | "EQUAL" => vk = Some(0xBB),
            "[" => vk = Some(0xDB),
            "]" => vk = Some(0xDD),
            ";" => vk = Some(0xBA),
            "'" => vk = Some(0xDE),
            "," => vk = Some(0xBC),
            "." => vk = Some(0xBE),
            "/" => vk = Some(0xBF),
            "`" => vk = Some(0xC0),
            "\\" => vk = Some(0xDC),
            s if s.starts_with('F') && s.len() >= 2 => {
                if let Ok(n) = s[1..].parse::<u32>() {
                    if (1..=12).contains(&n) {
                        vk = Some(0x70 + (n - 1));
                    }
                }
            }
            s if s.len() == 1 => {
                let ch = s.as_bytes()[0];
                if ch.is_ascii_alphanumeric() {
                    vk = Some(ch as u32);
                }
            }
            _ => {}
        }
    }

    let vk = vk?;
    Some(ParsedHotkey {
        modifiers: mods,
        vk,
    })
}

pub fn parse_modifiers_only(spec: &str) -> u32 {
    const MOD_ALT: u32 = 0x0001;
    const MOD_CONTROL: u32 = 0x0002;
    const MOD_SHIFT: u32 = 0x0004;
    const MOD_WIN: u32 = 0x0008;
    const MOD_NOREPEAT: u32 = 0x4000;

    let mut mods = MOD_NOREPEAT;
    for part in spec.split('+') {
        match part.trim().to_ascii_uppercase().as_str() {
            "CTRL" | "CONTROL" => mods |= MOD_CONTROL,
            "ALT" => mods |= MOD_ALT,
            "SHIFT" => mods |= MOD_SHIFT,
            "WIN" | "SUPER" | "META" | "CMD" => mods |= MOD_WIN,
            _ => {}
        }
    }
    mods
}

/// Immediately hot-reload global Win32 hotkeys on the hotkey thread and return any
/// shortcut labels that failed to register (e.g. occupied by another app).
pub fn reload_hotkeys(settings: AppSettings) -> Vec<String> {
    #[cfg(target_os = "windows")]
    {
        use windows::Win32::Foundation::{LPARAM, WPARAM};
        use windows::Win32::UI::WindowsAndMessaging::{PostThreadMessageW, WM_APP};

        let tid = HOTKEY_THREAD_ID.load(Ordering::SeqCst);
        if tid == 0 {
            return Vec::new();
        }
        let (reply_tx, reply_rx) = mpsc::channel();
        let slot = CMD_SLOT.get_or_init(|| parking_lot::Mutex::new(None));
        *slot.lock() = Some(HotkeyCommand::Reload {
            settings,
            reply: Some(reply_tx),
        });
        unsafe {
            let _ = PostThreadMessageW(tid, WM_APP + 1, WPARAM(0), LPARAM(0));
        }
        reply_rx
            .recv_timeout(Duration::from_millis(500))
            .unwrap_or_default()
    }
    #[cfg(not(target_os = "windows"))]
    {
        let _ = settings;
        Vec::new()
    }
}

/// Temporarily unregister SnapPaste's own global hotkeys while recording a new shortcut
/// so pressing an existing SnapPaste hotkey reaches the recorder instead of triggering WM_HOTKEY.
pub fn suspend_hotkeys() {
    #[cfg(target_os = "windows")]
    {
        use windows::Win32::Foundation::{LPARAM, WPARAM};
        use windows::Win32::UI::WindowsAndMessaging::{PostThreadMessageW, WM_APP};

        let tid = HOTKEY_THREAD_ID.load(Ordering::SeqCst);
        if tid == 0 {
            return;
        }
        let slot = CMD_SLOT.get_or_init(|| parking_lot::Mutex::new(None));
        *slot.lock() = Some(HotkeyCommand::Suspend);
        unsafe {
            let _ = PostThreadMessageW(tid, WM_APP + 1, WPARAM(0), LPARAM(0));
        }
    }
}

#[cfg(target_os = "windows")]
pub fn start_hotkey_listener(tx: Sender<PlatformEvent>, initial_settings: AppSettings) {
    use windows::Win32::System::Threading::GetCurrentThreadId;
    use windows::Win32::UI::Input::KeyboardAndMouse::{
        HOT_KEY_MODIFIERS, RegisterHotKey, UnregisterHotKey,
    };
    use windows::Win32::UI::WindowsAndMessaging::{
        GetMessageW, MSG, PeekMessageW, PM_NOREMOVE, WM_APP, WM_HOTKEY,
    };

    std::thread::Builder::new()
        .name("snappaste-hotkeys".to_string())
        .spawn(move || unsafe {
            let tid = GetCurrentThreadId();
            HOTKEY_THREAD_ID.store(tid, Ordering::SeqCst);

            // Force creation of message queue for this thread
            let mut msg = MSG::default();
            let _ = PeekMessageW(&mut msg, None, 0, 0, PM_NOREMOVE);

            let unregister_all = || {
                let _ = UnregisterHotKey(None, ID_OPEN_MAIN);
                let _ = UnregisterHotKey(None, ID_OPEN_PREF);
                let _ = UnregisterHotKey(None, ID_PASTE_PLAIN);
                for i in 1..=9 {
                    let _ = UnregisterHotKey(None, ID_QUICK_BASE + i);
                }
            };

            let apply_all = |s: &AppSettings| -> Vec<String> {
                unregister_all();
                let mut failed = Vec::new();

                if let Some(hk) = parse_hotkey(&s.open_main_hotkey) {
                    if let Err(e) = RegisterHotKey(
                        None,
                        ID_OPEN_MAIN,
                        HOT_KEY_MODIFIERS(hk.modifiers),
                        hk.vk,
                    ) {
                        crate::logger::error(&format!(
                            "RegisterHotKey failed for open_main '{}': {}",
                            s.open_main_hotkey, e
                        ));
                        failed.push(s.open_main_hotkey.clone());
                    } else {
                        crate::logger::info(&format!(
                            "Registered hotkey open_main='{}'",
                            s.open_main_hotkey
                        ));
                    }
                }
                if let Some(hk) = parse_hotkey(&s.open_pref_hotkey) {
                    if let Err(e) = RegisterHotKey(
                        None,
                        ID_OPEN_PREF,
                        HOT_KEY_MODIFIERS(hk.modifiers),
                        hk.vk,
                    ) {
                        crate::logger::error(&format!(
                            "RegisterHotKey failed for open_pref '{}': {}",
                            s.open_pref_hotkey, e
                        ));
                        failed.push(s.open_pref_hotkey.clone());
                    } else {
                        crate::logger::info(&format!(
                            "Registered hotkey open_pref='{}'",
                            s.open_pref_hotkey
                        ));
                    }
                }
                if let Some(hk) = parse_hotkey(&s.paste_plain_hotkey) {
                    if let Err(e) = RegisterHotKey(
                        None,
                        ID_PASTE_PLAIN,
                        HOT_KEY_MODIFIERS(hk.modifiers),
                        hk.vk,
                    ) {
                        crate::logger::error(&format!(
                            "RegisterHotKey failed for paste_plain '{}': {}",
                            s.paste_plain_hotkey, e
                        ));
                        failed.push(s.paste_plain_hotkey.clone());
                    } else {
                        crate::logger::info(&format!(
                            "Registered hotkey paste_plain='{}'",
                            s.paste_plain_hotkey
                        ));
                    }
                }
                if s.quick_paste_enabled {
                    let mods = parse_modifiers_only(&s.quick_paste_modifiers);
                    if mods != 0x4000 {
                        let mut qp_failed = false;
                        for i in 1..=9i32 {
                            let vk = (b'0' + i as u8) as u32;
                            if RegisterHotKey(
                                None,
                                ID_QUICK_BASE + i,
                                HOT_KEY_MODIFIERS(mods),
                                vk,
                            )
                            .is_err()
                            {
                                qp_failed = true;
                            }
                        }
                        if qp_failed {
                            failed.push(format!("{} + 1~9", s.quick_paste_modifiers));
                        }
                    }
                }
                failed
            };

            let _ = apply_all(&initial_settings);

            while GetMessageW(&mut msg, None, 0, 0).as_bool() {
                if msg.message == WM_APP + 1 {
                    if let Some(slot) = CMD_SLOT.get() {
                        if let Some(cmd) = slot.lock().take() {
                            match cmd {
                                HotkeyCommand::Reload { settings, reply } => {
                                    let failed = apply_all(&settings);
                                    if let Some(tx_reply) = reply {
                                        let _ = tx_reply.send(failed);
                                    }
                                }
                                HotkeyCommand::Suspend => {
                                    unregister_all();
                                    crate::logger::info("Hotkeys suspended during shortcut recording");
                                }
                            }
                        }
                    }
                } else if msg.message == WM_HOTKEY {
                    let id = msg.wParam.0 as i32;
                    match id {
                        ID_OPEN_MAIN => {
                            let _ = tx.try_send(PlatformEvent::ToggleMainWindow);
                        }
                        ID_OPEN_PREF => {
                            let _ = tx.try_send(PlatformEvent::OpenPrefWindow);
                        }
                        ID_PASTE_PLAIN => {
                            let _ = tx.try_send(PlatformEvent::PasteSelectedPlain);
                        }
                        101..=109 => {
                            let idx = (id - 101) as usize;
                            let _ = tx.try_send(PlatformEvent::QuickPasteIndex(idx));
                        }
                        _ => {}
                    }
                }
            }
        })
        .expect("spawn hotkey thread");
}

#[cfg(not(target_os = "windows"))]
pub fn start_hotkey_listener(_tx: Sender<PlatformEvent>, _initial_settings: AppSettings) {}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn test_parse_hotkey() {
        let hk = parse_hotkey("Alt + V").unwrap();
        assert_eq!(hk.vk, b'V' as u32);
        assert_ne!(hk.modifiers & 0x0001, 0);

        let hk2 = parse_hotkey("Ctrl + Shift + F2").unwrap();
        assert_eq!(hk2.vk, 0x71);
        assert_ne!(hk2.modifiers & 0x0002, 0);
        assert_ne!(hk2.modifiers & 0x0004, 0);

        assert!(parse_hotkey("").is_none());
    }
}
