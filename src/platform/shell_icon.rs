use crate::models::item::compute_hash_bytes;
use image::{ImageBuffer, Rgba};
use std::fs;
use std::path::Path;

/// Computes total size for files/folders with a bounded walk so huge directories don't stall.
pub fn compute_paths_size(paths: &[String]) -> u64 {
    let mut total = 0u64;
    let mut visited = 0usize;
    const MAX_FILES: usize = 4000;

    for raw in paths {
        let p = Path::new(raw);
        if let Ok(meta) = fs::metadata(p) {
            if meta.is_file() {
                total = total.saturating_add(meta.len());
            } else if meta.is_dir() {
                for entry in walkdir::WalkDir::new(p).max_depth(6).into_iter().flatten() {
                    if visited >= MAX_FILES {
                        break;
                    }
                    if let Ok(m) = entry.metadata() {
                        if m.is_file() {
                            total = total.saturating_add(m.len());
                            visited += 1;
                        }
                    }
                }
            }
        }
    }
    total
}

/// Extracts a 64x64 RGBA icon for the given file/folder path using Windows Shell APIs
/// and caches it as a PNG under `<data_dir>/icons/`.
#[cfg(target_os = "windows")]
pub fn extract_and_cache_icon(file_path: &str, data_dir: &Path) -> Option<String> {
    use windows::Win32::Foundation::SIZE;
    use windows::Win32::Graphics::Gdi::DeleteObject;
    use windows::Win32::System::Com::{COINIT_APARTMENTTHREADED, CoInitializeEx, CoUninitialize};
    use windows::Win32::UI::Shell::{
        IShellItemImageFactory, SHCreateItemFromParsingName, SHFILEINFOW, SHGFI_ICON,
        SHGFI_LARGEICON, SHGetFileInfoW, SIIGBF_ICONONLY,
    };
    use windows::Win32::UI::WindowsAndMessaging::{DestroyIcon, GetIconInfo, ICONINFO};
    use windows::core::PCWSTR;

    let icons_dir = data_dir.join("icons");
    let _ = fs::create_dir_all(&icons_dir);

    let ext_key = Path::new(file_path)
        .extension()
        .and_then(|e| e.to_str())
        .map(|s| s.to_lowercase())
        .unwrap_or_default();
    let cache_key = if matches!(ext_key.as_str(), "exe" | "lnk" | "ico") || Path::new(file_path).is_dir() {
        compute_hash_bytes(file_path.as_bytes())
    } else {
        compute_hash_bytes(format!("ext:{}", ext_key).as_bytes())
    };
    let out_path = icons_dir.join(format!("{}.png", cache_key));
    if out_path.exists() {
        return Some(out_path.to_string_lossy().to_string());
    }

    let wide: Vec<u16> = file_path.encode_utf16().chain(std::iter::once(0)).collect();

    unsafe {
        let com_hr = CoInitializeEx(None, COINIT_APARTMENTTHREADED);
        let did_init = com_hr.is_ok();

        let mut extracted_rgba: Option<(u32, u32, Vec<u8>)> = None;

        // Primary: IShellItemImageFactory for crisp 64x64 / high-DPI icons
        if let Ok(factory) =
            SHCreateItemFromParsingName::<PCWSTR, _, IShellItemImageFactory>(PCWSTR(wide.as_ptr()), None)
        {
            if let Ok(hbitmap) = factory.GetImage(SIZE { cx: 96, cy: 96 }, SIIGBF_ICONONLY) {
                extracted_rgba = hbitmap_to_rgba(hbitmap);
                let _ = DeleteObject(hbitmap.into());
            }
        }

        // Fallback: SHGetFileInfoW
        if extracted_rgba.is_none() {
            let mut shfi = SHFILEINFOW::default();
            let res = SHGetFileInfoW(
                PCWSTR(wide.as_ptr()),
                Default::default(),
                Some(&mut shfi),
                std::mem::size_of::<SHFILEINFOW>() as u32,
                SHGFI_ICON | SHGFI_LARGEICON,
            );
            if res != 0 && !shfi.hIcon.is_invalid() {
                let mut ii = ICONINFO::default();
                if GetIconInfo(shfi.hIcon, &mut ii).is_ok() {
                    if !ii.hbmColor.is_invalid() {
                        extracted_rgba = hbitmap_to_rgba(ii.hbmColor);
                        let _ = DeleteObject(ii.hbmColor.into());
                    }
                    if !ii.hbmMask.is_invalid() {
                        let _ = DeleteObject(ii.hbmMask.into());
                    }
                }
                let _ = DestroyIcon(shfi.hIcon);
            }
        }

        if did_init {
            CoUninitialize();
        }

        let (w, h, rgba) = extracted_rgba?;
        let img: ImageBuffer<Rgba<u8>, Vec<u8>> = ImageBuffer::from_raw(w, h, rgba)?;
        img.save(&out_path).ok()?;
        Some(out_path.to_string_lossy().to_string())
    }
}

#[cfg(target_os = "windows")]
unsafe fn hbitmap_to_rgba(
    hbitmap: windows::Win32::Graphics::Gdi::HBITMAP,
) -> Option<(u32, u32, Vec<u8>)> {
    use windows::Win32::Graphics::Gdi::{
        BI_RGB, BITMAP, BITMAPINFO, BITMAPINFOHEADER, CreateCompatibleDC, DIB_RGB_COLORS,
        DeleteDC, GetDIBits, GetObjectW,
    };

    unsafe {
        let mut bm = BITMAP::default();
        if GetObjectW(
            hbitmap.into(),
            std::mem::size_of::<BITMAP>() as i32,
            Some(&mut bm as *mut _ as *mut _),
        ) == 0
        {
            return None;
        }
        let w = bm.bmWidth;
        let h = bm.bmHeight.abs();
        if w <= 0 || h <= 0 {
            return None;
        }

        let mut bmi = BITMAPINFO {
            bmiHeader: BITMAPINFOHEADER {
                biSize: std::mem::size_of::<BITMAPINFOHEADER>() as u32,
                biWidth: w,
                biHeight: -h, // top-down
                biPlanes: 1,
                biBitCount: 32,
                biCompression: BI_RGB.0,
                ..Default::default()
            },
            ..Default::default()
        };

        let mut bgra = vec![0u8; (w * h * 4) as usize];
        let hdc = CreateCompatibleDC(None);
        let lines = GetDIBits(
            hdc,
            hbitmap,
            0,
            h as u32,
            Some(bgra.as_mut_ptr() as *mut _),
            &mut bmi,
            DIB_RGB_COLORS,
        );
        let _ = DeleteDC(hdc);
        if lines == 0 {
            return None;
        }

        let any_alpha = bgra.chunks_exact(4).any(|p| p[3] != 0);
        for px in bgra.chunks_exact_mut(4) {
            px.swap(0, 2); // BGRA -> RGBA
            if !any_alpha {
                px[3] = 255;
            }
        }
        Some((w as u32, h as u32, bgra))
    }
}

#[cfg(not(target_os = "windows"))]
pub fn extract_and_cache_icon(_file_path: &str, _data_dir: &Path) -> Option<String> {
    None
}
