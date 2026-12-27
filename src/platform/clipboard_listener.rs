use crate::logger;
use crate::models::item::{ClipItem, ClipKind, classify_text, compute_hash_bytes};
use crate::platform::{BRIDGE, PlatformEvent, shell_icon};
use async_channel::Sender;
use chrono::Utc;
use clipboard_rs::{
    Clipboard, ClipboardContext, ClipboardHandler, ClipboardWatcher, ClipboardWatcherContext,
    ContentFormat, common::RustImage,
};
use std::fs;
use std::path::{Path, PathBuf};
use std::sync::Arc;
use std::sync::atomic::{AtomicU32, Ordering};
use std::time::Duration;

static COPY_WAV: &[u8] = include_bytes!("../../assets/copy_tick.wav");
static LAST_CAPTURED_SEQ: AtomicU32 = AtomicU32::new(0);

pub fn play_copy_sound() {
    #[cfg(target_os = "windows")]
    unsafe {
        use windows::Win32::Media::Audio::{PlaySoundW, SND_ASYNC, SND_MEMORY, SND_NODEFAULT};
        use windows::core::PCWSTR;
        let _ = PlaySoundW(
            PCWSTR(COPY_WAV.as_ptr() as *const u16),
            None,
            SND_MEMORY | SND_ASYNC | SND_NODEFAULT,
        );
    }
}

/// Syncs the sequence number right after SnapPaste itself writes to the clipboard,
/// preventing self-write echo loops.
pub fn sync_self_clipboard_seq() {
    #[cfg(target_os = "windows")]
    unsafe {
        use windows::Win32::System::DataExchange::GetClipboardSequenceNumber;
        let seq = GetClipboardSequenceNumber();
        LAST_CAPTURED_SEQ.store(seq, Ordering::SeqCst);
    }
}

#[cfg(target_os = "windows")]
fn current_clipboard_seq() -> u32 {
    unsafe {
        use windows::Win32::System::DataExchange::GetClipboardSequenceNumber;
        GetClipboardSequenceNumber()
    }
}

#[cfg(not(target_os = "windows"))]
fn current_clipboard_seq() -> u32 {
    0
}

struct SnapClipboardHandler {
    tx: Sender<PlatformEvent>,
    data_dir: Arc<PathBuf>,
}

impl ClipboardHandler for SnapClipboardHandler {
    fn on_clipboard_change(&mut self) {
        let seq = current_clipboard_seq();
        handle_clipboard_event("watcher", seq, &self.tx, &self.data_dir);
    }
}

pub fn start_clipboard_listener(tx: Sender<PlatformEvent>, data_dir: PathBuf) {
    let initial_seq = current_clipboard_seq();
    LAST_CAPTURED_SEQ.store(initial_seq, Ordering::SeqCst);
    logger::info(&format!(
        "Starting dual-engine clipboard listener (initial seq={})",
        initial_seq
    ));

    let shared_dir = Arc::new(data_dir);

    // Engine 1: Event-driven OS listener via clipboard-rs (same proven crate as EcoPaste)
    let tx_watch = tx.clone();
    let dir_watch = shared_dir.clone();
    std::thread::Builder::new()
        .name("snappaste-clipboard-watcher".to_string())
        .spawn(move || match ClipboardWatcherContext::new() {
            Ok(mut watcher) => {
                logger::info("clipboard-rs ClipboardWatcherContext created successfully");
                let handler = SnapClipboardHandler {
                    tx: tx_watch,
                    data_dir: dir_watch,
                };
                watcher.add_handler(handler);
                watcher.start_watch();
                logger::info("clipboard-rs watcher loop exited");
            }
            Err(e) => {
                logger::error(&format!("Failed to create ClipboardWatcherContext: {}", e));
            }
        })
        .expect("spawn clipboard watcher thread");

    // Engine 2: Lock-free kernel sequence-number safety net (250ms, 0% CPU)
    // Guarantees zero missed copies even if another clipboard manager races on WM_CLIPBOARDUPDATE.
    let tx_seq = tx;
    let dir_seq = shared_dir;
    std::thread::Builder::new()
        .name("snappaste-clipboard-seq".to_string())
        .spawn(move || loop {
            std::thread::sleep(Duration::from_millis(250));
            let seq = current_clipboard_seq();
            if seq != 0 && seq != LAST_CAPTURED_SEQ.load(Ordering::SeqCst) {
                handle_clipboard_event("seq-fallback", seq, &tx_seq, &dir_seq);
            }
        })
        .expect("spawn clipboard seq fallback thread");
}

fn handle_clipboard_event(
    source: &str,
    seq: u32,
    tx: &Sender<PlatformEvent>,
    data_dir: &Path,
) {
    if BRIDGE.should_ignore_clipboard() {
        LAST_CAPTURED_SEQ.store(seq, Ordering::SeqCst);
        return;
    }

    // Atomically claim this sequence number so watcher + fallback never duplicate work
    let prev = LAST_CAPTURED_SEQ.swap(seq, Ordering::SeqCst);
    if seq != 0 && prev == seq {
        return;
    }

    logger::info(&format!(
        "Clipboard change detected via {} (seq {} -> {})",
        source, prev, seq
    ));

    // Retry up to 15 x 30ms (~450ms) to ride out concurrent locks from EcoPaste/Chrome/VSCode
    for attempt in 0..15 {
        if attempt > 0 {
            std::thread::sleep(Duration::from_millis(30));
        }
        match read_clipboard_item(data_dir) {
            ReadOutcome::Captured(item) => {
                logger::info(&format!(
                    "Captured clipboard item kind={:?} chars={} bytes={} (attempt {})",
                    item.kind,
                    item.char_count,
                    item.byte_size,
                    attempt + 1
                ));
                if BRIDGE.copy_sound.load(Ordering::Relaxed) {
                    play_copy_sound();
                }
                if let Err(e) = tx.try_send(PlatformEvent::ClipboardCaptured(item)) {
                    logger::error(&format!("Failed to send ClipboardCaptured event: {}", e));
                }
                return;
            }
            ReadOutcome::Empty => {
                // Sometimes clipboard is cleared briefly right before new data is written
                if attempt >= 3 {
                    return;
                }
            }
            ReadOutcome::Busy(err) => {
                if attempt == 14 {
                    logger::error(&format!(
                        "Clipboard remained busy/unreadable after 15 attempts: {}",
                        err
                    ));
                }
            }
        }
    }
}

enum ReadOutcome {
    Captured(ClipItem),
    Empty,
    Busy(String),
}

fn read_clipboard_item(data_dir: &Path) -> ReadOutcome {
    let ctx = match ClipboardContext::new() {
        Ok(c) => c,
        Err(e) => return ReadOutcome::Busy(e.to_string()),
    };

    let now = Utc::now().timestamp();
    let copy_as_plain = BRIDGE.copy_as_plain.load(Ordering::Relaxed);

    // 1. Files (highest priority, matching EcoPaste)
    if ctx.has(ContentFormat::Files) {
        match ctx.get_files() {
            Ok(mut paths) => {
                for p in &mut paths {
                    if let Some(stripped) = p.strip_prefix("file:///") {
                        *p = stripped.replace('/', "\\");
                    } else if let Some(stripped) = p.strip_prefix("file://") {
                        *p = stripped.to_string();
                    }
                }
                paths.retain(|p| !p.trim().is_empty());
                if !paths.is_empty() {
                    let joined = paths.join("\n");
                    let hash = compute_hash_bytes(format!("files:{}", joined).as_bytes());
                    let byte_size = shell_icon::compute_paths_size(&paths);
                    let icon_path = shell_icon::extract_and_cache_icon(&paths[0], data_dir);
                    return ReadOutcome::Captured(ClipItem {
                        id: 0,
                        kind: ClipKind::Files,
                        text_content: joined,
                        html_content: None,
                        image_path: None,
                        image_width: None,
                        image_height: None,
                        file_paths: paths,
                        icon_path,
                        byte_size,
                        char_count: 0,
                        content_hash: hash,
                        is_favorite: false,
                        note: None,
                        created_at: now,
                        updated_at: now,
                    });
                }
            }
            Err(e) => return ReadOutcome::Busy(format!("get_files: {}", e)),
        }
    }

    // 2. Image
    if ctx.has(ContentFormat::Image) {
        match ctx.get_image() {
            Ok(img) => {
                let (w, h) = img.get_size();
                match img.to_png() {
                    Ok(png_buf) => {
                        let png_bytes = png_buf.get_bytes();
                        if !png_bytes.is_empty() {
                            let hash = compute_hash_bytes(png_bytes);
                            let images_dir = data_dir.join("images");
                            let _ = fs::create_dir_all(&images_dir);
                            let img_path = images_dir.join(format!("{}.png", hash));
                            if !img_path.exists() {
                                let _ = fs::write(&img_path, png_bytes);
                            }
                            let _ = crate::storage::thumbs::ensure_thumb_from_bytes(
                                data_dir, &img_path, png_bytes,
                            );
                            return ReadOutcome::Captured(ClipItem {
                                id: 0,
                                kind: ClipKind::Image,
                                text_content: String::new(),
                                html_content: None,
                                image_path: Some(img_path.to_string_lossy().to_string()),
                                image_width: Some(w),
                                image_height: Some(h),
                                file_paths: vec![],
                                icon_path: None,
                                byte_size: png_bytes.len() as u64,
                                char_count: 0,
                                content_hash: hash,
                                is_favorite: false,
                                note: None,
                                created_at: now,
                                updated_at: now,
                            });
                        }
                    }
                    Err(e) => return ReadOutcome::Busy(format!("to_png: {}", e)),
                }
            }
            Err(e) => {
                // Some apps expose an empty DIB alongside text; fall through to text if present
                if !ctx.has(ContentFormat::Text) {
                    return ReadOutcome::Busy(format!("get_image: {}", e));
                }
            }
        }
    }

    // 3. Text / HTML / Link / Email / Color
    let has_html = !copy_as_plain && ctx.has(ContentFormat::Html);
    let has_text = ctx.has(ContentFormat::Text);
    if has_text || has_html {
        let plain = ctx.get_text().unwrap_or_default();
        let html_content = if has_html {
            ctx.get_html()
                .ok()
                .filter(|h| !h.trim().is_empty())
        } else {
            None
        };

        if plain.is_empty() && html_content.is_none() {
            return ReadOutcome::Empty;
        }

        let display_text = if plain.is_empty() {
            html_content.clone().unwrap_or_default()
        } else {
            plain
        };

        let kind = classify_text(&display_text, html_content.as_deref());
        let hash_input = match &html_content {
            Some(h) if kind == ClipKind::Html => format!("html:{}:{}", display_text, h),
            _ => format!("text:{}", display_text),
        };
        let hash = compute_hash_bytes(hash_input.as_bytes());
        let char_count = display_text.chars().count();
        let byte_size = display_text.len() as u64;

        return ReadOutcome::Captured(ClipItem {
            id: 0,
            kind,
            text_content: display_text,
            html_content,
            image_path: None,
            image_width: None,
            image_height: None,
            file_paths: vec![],
            icon_path: None,
            byte_size,
            char_count,
            content_hash: hash,
            is_favorite: false,
            note: None,
            created_at: now,
            updated_at: now,
        });
    }

    ReadOutcome::Empty
}
