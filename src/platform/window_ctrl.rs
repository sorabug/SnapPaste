use crate::models::{AppSettings, WindowPosition};
use crate::platform::BRIDGE;
use raw_window_handle::{HasWindowHandle, RawWindowHandle};
use std::sync::atomic::Ordering;

pub fn hwnd_from_window(window: &gpui::Window) -> Option<isize> {
    let handle = HasWindowHandle::window_handle(window).ok()?;
    match handle.as_raw() {
        RawWindowHandle::Win32(w32) => Some(w32.hwnd.get()),
        _ => None,
    }
}

#[cfg(target_os = "windows")]
pub fn apply_win11_style(hwnd_raw: isize, is_dark: bool, show_taskbar: bool) {
    use windows::Win32::Foundation::HWND;
    use windows::Win32::Graphics::Dwm::{
        DWMWA_USE_IMMERSIVE_DARK_MODE, DWMWA_WINDOW_CORNER_PREFERENCE, DwmSetWindowAttribute,
        DWMWCP_ROUND,
    };
    use windows::Win32::UI::WindowsAndMessaging::{
        GWL_EXSTYLE, GetWindowLongPtrW, SWP_FRAMECHANGED, SWP_NOACTIVATE, SWP_NOMOVE, SWP_NOSIZE,
        SWP_NOZORDER, SetWindowLongPtrW, SetWindowPos, WS_EX_APPWINDOW, WS_EX_TOOLWINDOW,
    };

    if hwnd_raw == 0 {
        return;
    }
    let hwnd = HWND(hwnd_raw as *mut _);
    unsafe {
        let corner = DWMWCP_ROUND;
        let _ = DwmSetWindowAttribute(
            hwnd,
            DWMWA_WINDOW_CORNER_PREFERENCE,
            &corner as *const _ as *const _,
            std::mem::size_of_val(&corner) as u32,
        );
        let dark_val: i32 = if is_dark { 1 } else { 0 };
        let _ = DwmSetWindowAttribute(
            hwnd,
            DWMWA_USE_IMMERSIVE_DARK_MODE,
            &dark_val as *const _ as *const _,
            std::mem::size_of_val(&dark_val) as u32,
        );

        let mut ex_style = GetWindowLongPtrW(hwnd, GWL_EXSTYLE);
        if show_taskbar {
            ex_style &= !(WS_EX_TOOLWINDOW.0 as isize);
            ex_style |= WS_EX_APPWINDOW.0 as isize;
        } else {
            ex_style &= !(WS_EX_APPWINDOW.0 as isize);
            ex_style |= WS_EX_TOOLWINDOW.0 as isize;
        }
        SetWindowLongPtrW(hwnd, GWL_EXSTYLE, ex_style);
        let _ = SetWindowPos(
            hwnd,
            None,
            0,
            0,
            0,
            0,
            SWP_NOMOVE | SWP_NOSIZE | SWP_NOZORDER | SWP_NOACTIVATE | SWP_FRAMECHANGED,
        );
    }
}

#[cfg(target_os = "windows")]
pub fn set_always_on_top(hwnd_raw: isize, pinned: bool) {
    use windows::Win32::Foundation::HWND;
    use windows::Win32::UI::WindowsAndMessaging::{
        HWND_NOTOPMOST, HWND_TOPMOST, SWP_NOACTIVATE, SWP_NOMOVE, SWP_NOSIZE, SetWindowPos,
    };

    BRIDGE.is_pinned.store(pinned, Ordering::SeqCst);
    if hwnd_raw == 0 {
        return;
    }
    let hwnd = HWND(hwnd_raw as *mut _);
    let insert_after = if pinned { HWND_TOPMOST } else { HWND_NOTOPMOST };
    unsafe {
        let _ = SetWindowPos(
            hwnd,
            Some(insert_after),
            0,
            0,
            0,
            0,
            SWP_NOMOVE | SWP_NOSIZE | SWP_NOACTIVATE,
        );
    }
}

#[cfg(target_os = "windows")]
pub fn set_window_size_no_show(hwnd_raw: isize, phys_w: i32, phys_h: i32) {
    use windows::Win32::Foundation::HWND;
    use windows::Win32::UI::WindowsAndMessaging::{
        SWP_NOACTIVATE, SWP_NOMOVE, SWP_NOZORDER, SetWindowPos,
    };

    if hwnd_raw == 0 || phys_w <= 0 || phys_h <= 0 {
        return;
    }
    unsafe {
        let _ = SetWindowPos(
            HWND(hwnd_raw as *mut _),
            None,
            0,
            0,
            phys_w,
            phys_h,
            SWP_NOMOVE | SWP_NOZORDER | SWP_NOACTIVATE,
        );
    }
}

#[cfg(target_os = "windows")]
pub fn show_main_window(
    hwnd_raw: isize,
    settings: &AppSettings,
    default_phys_size: Option<(i32, i32)>,
    force_default_size: bool,
) {
    use windows::Win32::Foundation::{HWND, POINT, RECT};
    use windows::Win32::Graphics::Gdi::{
        GetMonitorInfoW, MONITOR_DEFAULTTONEAREST, MONITORINFO, MonitorFromPoint,
    };
    use windows::Win32::UI::WindowsAndMessaging::{
        GetCursorPos, GetForegroundWindow, GetWindowRect, HWND_TOPMOST, SW_SHOW, SWP_NOSIZE,
        SWP_SHOWWINDOW, SetForegroundWindow, SetWindowPos, ShowWindow,
    };

    if hwnd_raw == 0 {
        return;
    }
    let hwnd = HWND(hwnd_raw as *mut _);
    let pref_raw = BRIDGE.pref_hwnd.load(Ordering::SeqCst);

    unsafe {
        // Save the user's current foreground input window before stealing focus
        let fg = GetForegroundWindow();
        let fg_raw = fg.0 as isize;
        if fg_raw != 0 && fg_raw != hwnd_raw && fg_raw != pref_raw {
            BRIDGE.last_target_hwnd.store(fg_raw, Ordering::SeqCst);
        }

        let mut rect = RECT::default();
        let _ = GetWindowRect(hwnd, &mut rect);
        let cur_w = rect.right - rect.left;
        let cur_h = rect.bottom - rect.top;
        // Guarantee exact 360x610 on first show (blocks Windows CW_USEDEFAULT oversized bounds on silent start)
        let (win_w, win_h, force_resize) = match default_phys_size {
            Some((dw, dh)) if force_default_size || cur_w <= 0 || cur_h <= 0 || cur_w > (dw * 2) => {
                (dw, dh, true)
            }
            Some((dw, dh)) => (cur_w.max(dw / 2), cur_h.max(dh / 2), false),
            None => (cur_w.max(360), cur_h.max(610), false),
        };

        let (mut x, mut y) = match settings.window_position {
            WindowPosition::Cursor => {
                let mut pt = POINT::default();
                let _ = GetCursorPos(&mut pt);
                (pt.x, pt.y)
            }
            WindowPosition::Center => {
                let mut pt = POINT::default();
                let _ = GetCursorPos(&mut pt);
                let monitor = MonitorFromPoint(pt, MONITOR_DEFAULTTONEAREST);
                let mut mi = MONITORINFO {
                    cbSize: std::mem::size_of::<MONITORINFO>() as u32,
                    ..Default::default()
                };
                if GetMonitorInfoW(monitor, &mut mi).as_bool() {
                    let rc = mi.rcWork;
                    (
                        rc.left + (rc.right - rc.left - win_w) / 2,
                        rc.top + (rc.bottom - rc.top - win_h) / 2,
                    )
                } else {
                    (rect.left, rect.top)
                }
            }
            WindowPosition::Remember => settings.last_window_pos.unwrap_or_else(|| {
                // Fresh launch with no saved position: center cleanly on current monitor
                let mut pt = POINT::default();
                let _ = GetCursorPos(&mut pt);
                let monitor = MonitorFromPoint(pt, MONITOR_DEFAULTTONEAREST);
                let mut mi = MONITORINFO {
                    cbSize: std::mem::size_of::<MONITORINFO>() as u32,
                    ..Default::default()
                };
                if GetMonitorInfoW(monitor, &mut mi).as_bool() {
                    let rc = mi.rcWork;
                    (
                        rc.left + (rc.right - rc.left - win_w) / 2,
                        rc.top + (rc.bottom - rc.top - win_h) / 2,
                    )
                } else {
                    (rect.left, rect.top)
                }
            }),
        };

        // Clamp within nearest monitor work area so window never opens off-screen
        let monitor = MonitorFromPoint(POINT { x: x + win_w / 2, y: y + 20 }, MONITOR_DEFAULTTONEAREST);
        let mut mi = MONITORINFO {
            cbSize: std::mem::size_of::<MONITORINFO>() as u32,
            ..Default::default()
        };
        if GetMonitorInfoW(monitor, &mut mi).as_bool() {
            let rc = mi.rcWork;
            x = x.clamp(rc.left, (rc.right - win_w).max(rc.left));
            y = y.clamp(rc.top, (rc.bottom - win_h).max(rc.top));
        }

        let flags = if force_resize {
            SWP_SHOWWINDOW
        } else {
            SWP_NOSIZE | SWP_SHOWWINDOW
        };
        let _ = SetWindowPos(
            hwnd,
            Some(HWND_TOPMOST),
            x,
            y,
            win_w,
            win_h,
            flags,
        );
        let _ = ShowWindow(hwnd, SW_SHOW);
        let _ = SetForegroundWindow(hwnd);
        BRIDGE.is_main_visible.store(true, Ordering::SeqCst);

        if !BRIDGE.is_pinned.load(Ordering::SeqCst) {
            set_always_on_top(hwnd_raw, false);
        }
    }
}

#[cfg(target_os = "windows")]
pub fn hide_main_window(hwnd_raw: isize) -> Option<(i32, i32)> {
    use windows::Win32::Foundation::{HWND, RECT};
    use windows::Win32::UI::WindowsAndMessaging::{GetWindowRect, SW_HIDE, ShowWindow};

    if hwnd_raw == 0 {
        return None;
    }
    let hwnd = HWND(hwnd_raw as *mut _);
    unsafe {
        let mut rect = RECT::default();
        let pos = if GetWindowRect(hwnd, &mut rect).is_ok() {
            Some((rect.left, rect.top))
        } else {
            None
        };
        let _ = ShowWindow(hwnd, SW_HIDE);
        BRIDGE.is_main_visible.store(false, Ordering::SeqCst);
        pos
    }
}

#[cfg(target_os = "windows")]
pub fn focus_window(hwnd_raw: isize) {
    use windows::Win32::Foundation::HWND;
    use windows::Win32::UI::WindowsAndMessaging::{SW_RESTORE, SW_SHOW, SetForegroundWindow, ShowWindow};
    if hwnd_raw == 0 {
        return;
    }
    let hwnd = HWND(hwnd_raw as *mut _);
    unsafe {
        let _ = ShowWindow(hwnd, SW_SHOW);
        let _ = ShowWindow(hwnd, SW_RESTORE);
        let _ = SetForegroundWindow(hwnd);
    }
}

#[cfg(target_os = "windows")]
pub fn start_foreground_observer() {
    use windows::Win32::Foundation::HWND;
    use windows::Win32::UI::Accessibility::{HWINEVENTHOOK, SetWinEventHook};
    use windows::Win32::UI::WindowsAndMessaging::{
        DispatchMessageW, EVENT_SYSTEM_FOREGROUND, GetClassNameW, GetMessageW, MSG,
        TranslateMessage, WINEVENT_OUTOFCONTEXT,
    };

    unsafe extern "system" fn hook_proc(
        _hook: HWINEVENTHOOK,
        event: u32,
        hwnd: HWND,
        _id_object: i32,
        _id_child: i32,
        _thread_id: u32,
        _time: u32,
    ) {
        if event != EVENT_SYSTEM_FOREGROUND || hwnd.0.is_null() {
            return;
        }
        let raw = hwnd.0 as isize;
        let main_raw = BRIDGE.main_hwnd.load(Ordering::SeqCst);
        let pref_raw = BRIDGE.pref_hwnd.load(Ordering::SeqCst);
        if raw == main_raw || raw == pref_raw {
            return;
        }
        // Ignore Windows taskbar & tray overflow so tray-click still remembers user's real editor
        let mut cls = [0u16; 64];
        let len = unsafe { GetClassNameW(hwnd, &mut cls) };
        if len > 0 {
            let name = String::from_utf16_lossy(&cls[..len as usize]);
            if matches!(
                name.as_str(),
                "Shell_TrayWnd" | "Shell_SecondaryTrayWnd" | "NotifyIconOverflowWindow" | "Progman"
            ) {
                return;
            }
        }
        BRIDGE.last_target_hwnd.store(raw, Ordering::SeqCst);
    }

    std::thread::Builder::new()
        .name("snappaste-fg-hook".to_string())
        .spawn(move || unsafe {
            let hook = SetWinEventHook(
                EVENT_SYSTEM_FOREGROUND,
                EVENT_SYSTEM_FOREGROUND,
                None,
                Some(hook_proc),
                0,
                0,
                WINEVENT_OUTOFCONTEXT,
            );
            if hook.is_invalid() {
                crate::logger::error("SetWinEventHook(EVENT_SYSTEM_FOREGROUND) failed");
                return;
            }
            let mut msg = MSG::default();
            while GetMessageW(&mut msg, None, 0, 0).as_bool() {
                let _ = TranslateMessage(&msg);
                DispatchMessageW(&msg);
            }
        })
        .expect("spawn foreground observer thread");
}

#[cfg(not(target_os = "windows"))]
pub fn start_foreground_observer() {}

#[allow(dead_code)]
#[cfg(target_os = "windows")]
pub fn begin_window_drag(hwnd_raw: isize) {
    use windows::Win32::Foundation::{HWND, LPARAM, WPARAM};
    use windows::Win32::UI::Input::KeyboardAndMouse::ReleaseCapture;
    use windows::Win32::UI::WindowsAndMessaging::{
        HTCAPTION, PostMessageW, SC_MOVE, WM_SYSCOMMAND,
    };
    if hwnd_raw == 0 {
        return;
    }
    unsafe {
        let _ = ReleaseCapture();
        let _ = PostMessageW(
            Some(HWND(hwnd_raw as *mut _)),
            WM_SYSCOMMAND,
            WPARAM((SC_MOVE as usize) | (HTCAPTION as usize)),
            LPARAM(0),
        );
    }
}

#[cfg(not(target_os = "windows"))]
pub fn begin_window_drag(_hwnd_raw: isize) {}

#[cfg(target_os = "windows")]
pub fn is_window_visible(hwnd_raw: isize) -> bool {
    use windows::Win32::Foundation::HWND;
    use windows::Win32::UI::WindowsAndMessaging::IsWindowVisible;
    if hwnd_raw == 0 {
        return false;
    }
    unsafe { IsWindowVisible(HWND(hwnd_raw as *mut _)).as_bool() }
}

#[cfg(not(target_os = "windows"))]
pub fn apply_win11_style(_hwnd_raw: isize, _is_dark: bool, _show_taskbar: bool) {}
#[cfg(not(target_os = "windows"))]
pub fn set_always_on_top(_hwnd_raw: isize, _pinned: bool) {}
#[cfg(not(target_os = "windows"))]
pub fn set_window_size_no_show(_hwnd_raw: isize, _phys_w: i32, _phys_h: i32) {}
#[cfg(not(target_os = "windows"))]
pub fn show_main_window(
    _hwnd_raw: isize,
    _settings: &AppSettings,
    _default_phys_size: Option<(i32, i32)>,
    _force_default_size: bool,
) {
}
#[cfg(not(target_os = "windows"))]
pub fn hide_main_window(_hwnd_raw: isize) -> Option<(i32, i32)> {
    None
}
#[cfg(not(target_os = "windows"))]
pub fn focus_window(_hwnd_raw: isize) {}
#[cfg(not(target_os = "windows"))]
pub fn is_window_visible(_hwnd_raw: isize) -> bool {
    false
}
