use crate::models::{ClipItem, ClipKind};
use crate::platform::{BRIDGE, window_ctrl};
use std::sync::atomic::Ordering;

pub fn write_to_clipboard(item: &ClipItem, force_plain: bool) -> bool {
    BRIDGE.suppress_clipboard_capture(600);
    let ok = write_to_clipboard_impl(item, force_plain);
    crate::platform::clipboard_listener::sync_self_clipboard_seq();
    ok
}

pub fn write_and_paste(item: &ClipItem, force_plain: bool, auto_paste: bool) {
    let ok = write_to_clipboard(item, force_plain);
    if !ok || !auto_paste {
        return;
    }

    let main_hwnd = BRIDGE.main_hwnd.load(Ordering::SeqCst);
    let target_hwnd = BRIDGE.last_target_hwnd.load(Ordering::SeqCst);

    if main_hwnd != 0 && !BRIDGE.is_pinned.load(Ordering::SeqCst) {
        let _ = window_ctrl::hide_main_window(main_hwnd);
    }

    // Run focus restore + SendInput off the UI thread so GPUI never blocks
    std::thread::spawn(move || {
        send_ctrl_v_to(target_hwnd);
    });
}

#[cfg(target_os = "windows")]
fn write_to_clipboard_impl(item: &ClipItem, force_plain: bool) -> bool {
    use windows::Win32::Foundation::{HANDLE, HGLOBAL};
    use windows::Win32::System::DataExchange::{
        CloseClipboard, EmptyClipboard, OpenClipboard, RegisterClipboardFormatW, SetClipboardData,
    };
    use windows::Win32::System::Memory::{GMEM_MOVEABLE, GlobalAlloc, GlobalLock, GlobalUnlock};
    use windows::Win32::System::Ole::{CF_DIB, CF_HDROP, CF_UNICODETEXT};
    use windows::core::w;

    unsafe fn set_bytes(format: u32, bytes: &[u8]) -> bool {
        unsafe {
            let Ok(hmem) = GlobalAlloc(GMEM_MOVEABLE, bytes.len()) else {
                return false;
            };
            let dst = GlobalLock(hmem) as *mut u8;
            if dst.is_null() {
                return false;
            }
            std::ptr::copy_nonoverlapping(bytes.as_ptr(), dst, bytes.len());
            let _ = GlobalUnlock(hmem);
            SetClipboardData(format, Some(HANDLE(hmem.0))).is_ok()
        }
    }

    unsafe {
        let mut opened = false;
        for _ in 0..5 {
            if OpenClipboard(None).is_ok() {
                opened = true;
                break;
            }
            std::thread::sleep(std::time::Duration::from_millis(12));
        }
        if !opened {
            return false;
        }
        let _ = EmptyClipboard();

        let ok = match item.kind {
            ClipKind::PlainText | ClipKind::Link | ClipKind::Email | ClipKind::Color | ClipKind::Html => {
                let wide: Vec<u16> = item
                    .text_content
                    .encode_utf16()
                    .chain(std::iter::once(0))
                    .collect();
                let bytes =
                    std::slice::from_raw_parts(wide.as_ptr() as *const u8, wide.len() * 2);
                let text_ok = set_bytes(CF_UNICODETEXT.0 as u32, bytes);

                if !force_plain {
                    if let Some(ref html) = item.html_content {
                        let fmt = RegisterClipboardFormatW(w!("HTML Format"));
                        if fmt != 0 {
                            let mut hbytes = html.as_bytes().to_vec();
                            hbytes.push(0);
                            let _ = set_bytes(fmt, &hbytes);
                        }
                    }
                }
                text_ok
            }
            ClipKind::Image => {
                if force_plain {
                    // When forced plain, copy image path
                    let text = item.image_path.as_deref().unwrap_or("");
                    let wide: Vec<u16> =
                        text.encode_utf16().chain(std::iter::once(0)).collect();
                    let bytes =
                        std::slice::from_raw_parts(wide.as_ptr() as *const u8, wide.len() * 2);
                    set_bytes(CF_UNICODETEXT.0 as u32, bytes)
                } else if let Some(ref path) = item.image_path {
                    if let Ok(raw_png) = std::fs::read(path) {
                        let png_fmt = RegisterClipboardFormatW(w!("PNG"));
                        let mut any_ok = false;
                        if png_fmt != 0 {
                            any_ok |= set_bytes(png_fmt, &raw_png);
                        }
                        if let Ok(img) = image::load_from_memory(&raw_png) {
                            let mut bmp_buf = Vec::new();
                            let mut cursor = std::io::Cursor::new(&mut bmp_buf);
                            if img.write_to(&mut cursor, image::ImageFormat::Bmp).is_ok()
                                && bmp_buf.len() > 14
                            {
                                any_ok |= set_bytes(CF_DIB.0 as u32, &bmp_buf[14..]);
                            }
                        }
                        any_ok
                    } else {
                        false
                    }
                } else {
                    false
                }
            }
            ClipKind::Files => {
                if force_plain {
                    let text = item.file_paths.join("\n");
                    let wide: Vec<u16> =
                        text.encode_utf16().chain(std::iter::once(0)).collect();
                    let bytes =
                        std::slice::from_raw_parts(wide.as_ptr() as *const u8, wide.len() * 2);
                    set_bytes(CF_UNICODETEXT.0 as u32, bytes)
                } else {
                    // DROPFILES struct (20 bytes) + double-null-terminated UTF-16 paths
                    let mut buf = Vec::<u8>::with_capacity(20 + 256);
                    buf.extend_from_slice(&20u32.to_le_bytes()); // pFiles offset
                    buf.extend_from_slice(&0i32.to_le_bytes()); // pt.x
                    buf.extend_from_slice(&0i32.to_le_bytes()); // pt.y
                    buf.extend_from_slice(&0u32.to_le_bytes()); // fNC
                    buf.extend_from_slice(&1u32.to_le_bytes()); // fWide = TRUE
                    for p in &item.file_paths {
                        for unit in p.encode_utf16() {
                            buf.extend_from_slice(&unit.to_le_bytes());
                        }
                        buf.extend_from_slice(&0u16.to_le_bytes());
                    }
                    buf.extend_from_slice(&0u16.to_le_bytes());
                    set_bytes(CF_HDROP.0 as u32, &buf)
                }
            }
        };

        let _ = HGLOBAL(std::ptr::null_mut());
        let _ = CloseClipboard();
        ok
    }
}

#[cfg(target_os = "windows")]
fn send_ctrl_v_to(target_hwnd: isize) {
    use windows::Win32::Foundation::HWND;
    use windows::Win32::UI::Input::KeyboardAndMouse::{
        INPUT, INPUT_0, INPUT_KEYBOARD, KEYBDINPUT, KEYEVENTF_KEYUP, SendInput, VK_CONTROL, VK_V,
    };
    use windows::Win32::UI::WindowsAndMessaging::SetForegroundWindow;

    unsafe {
        if target_hwnd != 0 {
            let _ = SetForegroundWindow(HWND(target_hwnd as *mut _));
        }
        std::thread::sleep(std::time::Duration::from_millis(45));

        let make_key = |vk: windows::Win32::UI::Input::KeyboardAndMouse::VIRTUAL_KEY, up: bool| {
            INPUT {
                r#type: INPUT_KEYBOARD,
                Anonymous: INPUT_0 {
                    ki: KEYBDINPUT {
                        wVk: vk,
                        dwFlags: if up {
                            KEYEVENTF_KEYUP
                        } else {
                            Default::default()
                        },
                        ..Default::default()
                    },
                },
            }
        };

        let inputs = [
            make_key(VK_CONTROL, false),
            make_key(VK_V, false),
            make_key(VK_V, true),
            make_key(VK_CONTROL, true),
        ];
        SendInput(&inputs, std::mem::size_of::<INPUT>() as i32);
    }
}

#[cfg(not(target_os = "windows"))]
fn write_to_clipboard_impl(_item: &ClipItem, _force_plain: bool) -> bool {
    false
}
#[cfg(not(target_os = "windows"))]
fn send_ctrl_v_to(_target_hwnd: isize) {}
