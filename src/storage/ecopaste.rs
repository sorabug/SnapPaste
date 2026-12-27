use crate::models::{
    AppSettings, AutoPasteMode, ClipItem, ClipKind, Language, SearchPosition, ThemeMode,
    WindowPosition,
    item::{classify_text, compute_hash_bytes},
};
use crate::platform::shell_icon;
use crate::storage::Database;
use chrono::{Local, NaiveDateTime, TimeZone, Utc};
use rusqlite::{Connection, OpenFlags};
use std::fs;
use std::path::{Path, PathBuf};

#[derive(Debug, Clone)]
pub struct EcoPasteSource {
    pub data_dir: PathBuf,
    pub db_path: PathBuf,
    pub store_json_path: Option<PathBuf>,
    pub total_items: usize,
    pub text_count: usize,
    pub image_count: usize,
    pub files_count: usize,
    pub favorite_count: usize,
}

#[derive(Debug, Clone, Default)]
pub struct MigrationReport {
    pub imported: usize,
    pub merged_existing: usize,
    pub skipped: usize,
    pub images_copied: usize,
    pub settings_migrated: bool,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum MigrationStage {
    Reading,
    Processing,
    WritingDb,
    SyncingSettings,
}

#[derive(Debug, Clone)]
pub struct MigrationProgress {
    pub stage: MigrationStage,
    pub current: usize,
    pub total: usize,
    pub images_copied: usize,
}

impl MigrationProgress {
    pub fn percent(&self) -> f32 {
        match self.stage {
            MigrationStage::Reading => 0.06,
            MigrationStage::Processing => {
                let frac = if self.total == 0 {
                    1.0
                } else {
                    (self.current as f32 / self.total as f32).clamp(0.0, 1.0)
                };
                0.08 + frac * 0.78
            }
            MigrationStage::WritingDb => 0.90,
            MigrationStage::SyncingSettings => 0.96,
        }
    }
}

pub enum MigrationUpdate {
    Progress(MigrationProgress),
    Finished(Result<(MigrationReport, Option<AppSettings>), String>),
}

/// Spawn EcoPaste migration on a dedicated background thread and stream live progress updates.
pub fn spawn_ecopaste_migration(
    source: EcoPasteSource,
    target_data_dir: PathBuf,
    base_settings: Option<AppSettings>,
) -> async_channel::Receiver<MigrationUpdate> {
    let (tx, rx) = async_channel::unbounded::<MigrationUpdate>();
    std::thread::Builder::new()
        .name("snappaste-ecopaste-migrate".to_string())
        .spawn(move || {
            let res = (|| -> Result<(MigrationReport, Option<AppSettings>), String> {
                let _ = tx.try_send(MigrationUpdate::Progress(MigrationProgress {
                    stage: MigrationStage::Reading,
                    current: 0,
                    total: source.total_items,
                    images_copied: 0,
                }));

                let mut target_db = Database::open(&target_data_dir)
                    .map_err(|e| format!("打开 SnapPaste 数据库失败: {}", e))?;

                let mut settings_slot = base_settings;
                let report = migrate_from_ecopaste_inner(
                    &source,
                    &mut target_db,
                    &target_data_dir,
                    settings_slot.as_mut(),
                    |progress| {
                        let _ = tx.try_send(MigrationUpdate::Progress(progress));
                    },
                )?;
                Ok((report, settings_slot))
            })();
            let _ = tx.try_send(MigrationUpdate::Finished(res));
        })
        .expect("spawn ecopaste migration thread");
    rx
}

/// Auto-detect local EcoPaste installation on Windows (`%APPDATA%\com.ayangweb.EcoPaste`,
/// respecting custom `saveDataDir` from `.store.json` if configured).
pub fn detect_default_ecopaste() -> Option<EcoPasteSource> {
    let appdata = std::env::var_os("APPDATA").map(PathBuf::from)?;
    let default_dir = appdata.join("com.ayangweb.EcoPaste");
    if !default_dir.exists() {
        return None;
    }

    let store_json = default_dir.join(".store.json");
    let mut candidate_dirs: Vec<PathBuf> = Vec::new();

    // Check custom saveDataDir inside .store.json first
    if store_json.is_file() {
        if let Ok(raw) = fs::read_to_string(&store_json) {
            if let Ok(val) = serde_json::from_str::<serde_json::Value>(&raw) {
                if let Some(custom) = val
                    .pointer("/globalStore/env/saveDataDir")
                    .and_then(|v| v.as_str())
                {
                    let custom_path = PathBuf::from(custom);
                    if custom_path.exists() {
                        candidate_dirs.push(custom_path);
                    }
                }
            }
        }
    }
    if !candidate_dirs.iter().any(|p| p == &default_dir) {
        candidate_dirs.push(default_dir.clone());
    }

    for dir in candidate_dirs {
        if let Ok(mut src) = inspect_ecopaste_path(&dir) {
            if src.store_json_path.is_none() && store_json.is_file() {
                src.store_json_path = Some(store_json.clone());
            }
            return Some(src);
        }
    }
    None
}

/// Inspect either an EcoPaste data directory or a direct `.db` file path.
pub fn inspect_ecopaste_path(path: &Path) -> Result<EcoPasteSource, String> {
    let (data_dir, db_path) = if path.is_file() {
        let dir = path
            .parent()
            .map(Path::to_path_buf)
            .unwrap_or_else(|| PathBuf::from("."));
        (dir, path.to_path_buf())
    } else if path.is_dir() {
        let prod = path.join("EcoPaste.db");
        let dev = path.join("EcoPaste.dev.db");
        let db = if prod.is_file() {
            prod
        } else if dev.is_file() {
            dev
        } else {
            return Err("未在所选目录中找到 EcoPaste.db 数据库文件".to_string());
        };
        (path.to_path_buf(), db)
    } else {
        return Err("所选路径不存在".to_string());
    };

    let store_json_path = [
        data_dir.join(".store.json"),
        data_dir.join(".store-backup.json"),
    ]
    .into_iter()
    .find(|p| p.is_file());

    let (conn, _temp_guard) = open_ecopaste_readonly(&db_path)?;

    // Verify `history` table exists
    let has_history: i64 = conn
        .query_row(
            "SELECT COUNT(*) FROM sqlite_master WHERE type='table' AND name='history'",
            [],
            |r| r.get(0),
        )
        .map_err(|e| format!("无法读取数据库结构: {}", e))?;
    if has_history == 0 {
        return Err("所选 SQLite 文件不包含 EcoPaste 的 history 表".to_string());
    }

    let total_items: usize = conn
        .query_row("SELECT COUNT(*) FROM history", [], |r| r.get::<_, i64>(0))
        .unwrap_or(0)
        .max(0) as usize;
    let image_count: usize = conn
        .query_row(
            "SELECT COUNT(*) FROM history WHERE type = 'image' OR [group] = 'image'",
            [],
            |r| r.get::<_, i64>(0),
        )
        .unwrap_or(0)
        .max(0) as usize;
    let files_count: usize = conn
        .query_row(
            "SELECT COUNT(*) FROM history WHERE type = 'files' OR [group] = 'files'",
            [],
            |r| r.get::<_, i64>(0),
        )
        .unwrap_or(0)
        .max(0) as usize;
    let favorite_count: usize = conn
        .query_row(
            "SELECT COUNT(*) FROM history WHERE COALESCE(favorite, 0) != 0",
            [],
            |r| r.get::<_, i64>(0),
        )
        .unwrap_or(0)
        .max(0) as usize;
    let text_count = total_items.saturating_sub(image_count + files_count);

    Ok(EcoPasteSource {
        data_dir,
        db_path,
        store_json_path,
        total_items,
        text_count,
        image_count,
        files_count,
        favorite_count,
    })
}

/// Migrate all clipboard items (and optionally compatible settings) from EcoPaste to SnapPaste.
/// EcoPaste's database and files are strictly read-only and never modified.
#[allow(dead_code)]
pub fn migrate_from_ecopaste(
    source: &EcoPasteSource,
    target_db: &mut Database,
    target_data_dir: &Path,
    target_settings: Option<&mut AppSettings>,
) -> Result<MigrationReport, String> {
    migrate_from_ecopaste_inner(source, target_db, target_data_dir, target_settings, |_| {})
}

fn migrate_from_ecopaste_inner<F>(
    source: &EcoPasteSource,
    target_db: &mut Database,
    target_data_dir: &Path,
    target_settings: Option<&mut AppSettings>,
    mut on_progress: F,
) -> Result<MigrationReport, String>
where
    F: FnMut(MigrationProgress),
{
    let (conn, _temp_guard) = open_ecopaste_readonly(&source.db_path)?;

    let target_images_dir = target_data_dir.join("images");
    let target_icons_dir = target_data_dir.join("icons");
    let _ = fs::create_dir_all(&target_images_dir);
    let _ = fs::create_dir_all(&target_icons_dir);

    let mut stmt = conn
        .prepare(
            "SELECT id, type, [group], value, search, count, width, height, favorite, createTime, note, subtype
             FROM history
             ORDER BY createTime ASC",
        )
        .map_err(|e| format!("查询 EcoPaste history 表失败: {}", e))?;

    let mut report = MigrationReport::default();
    let mut items_to_import: Vec<ClipItem> = Vec::new();
    let total = source.total_items.max(1);
    let mut processed = 0usize;

    let rows = stmt
        .query_map([], |row| {
            Ok(EcoRow {
                item_type: row.get::<_, Option<String>>(1)?.unwrap_or_default(),
                group: row.get::<_, Option<String>>(2)?.unwrap_or_default(),
                value: row.get::<_, Option<String>>(3)?.unwrap_or_default(),
                search: row.get::<_, Option<String>>(4)?.unwrap_or_default(),
                count: row.get::<_, Option<i64>>(5)?.unwrap_or(0).max(0) as u64,
                width: row
                    .get::<_, Option<i64>>(6)?
                    .and_then(|v| if v > 0 { Some(v as u32) } else { None }),
                height: row
                    .get::<_, Option<i64>>(7)?
                    .and_then(|v| if v > 0 { Some(v as u32) } else { None }),
                favorite: row.get::<_, Option<i64>>(8)?.unwrap_or(0) != 0,
                create_time: row.get::<_, Option<String>>(9)?.unwrap_or_default(),
                note: row.get::<_, Option<String>>(10)?,
                subtype: row.get::<_, Option<String>>(11)?,
            })
        })
        .map_err(|e| format!("读取 EcoPaste 记录失败: {}", e))?;

    for row_res in rows {
        processed += 1;
        let Ok(row) = row_res else {
            report.skipped += 1;
            continue;
        };

        let ts = parse_ecopaste_timestamp(&row.create_time);
        let note = row
            .note
            .as_deref()
            .map(str::trim)
            .filter(|s| !s.is_empty())
            .map(ToString::to_string);

        let effective_type = if !row.item_type.is_empty() {
            row.item_type.as_str()
        } else {
            row.group.as_str()
        };

        let is_media = matches!(effective_type, "image" | "files");

        match effective_type {
            "files" => {
                let mut paths: Vec<String> = serde_json::from_str(&row.value).unwrap_or_else(|_| {
                    row.value
                        .lines()
                        .map(str::trim)
                        .filter(|s| !s.is_empty())
                        .map(ToString::to_string)
                        .collect()
                });
                paths.retain(|p| !p.trim().is_empty());
                if paths.is_empty() {
                    report.skipped += 1;
                    continue;
                }
                let joined = paths.join("\n");
                let hash = compute_hash_bytes(format!("files:{}", joined).as_bytes());
                let icon_path =
                    copy_or_extract_file_icon(&paths[0], &source.data_dir, target_data_dir);
                let byte_size = if row.count > 0 {
                    row.count
                } else {
                    shell_icon::compute_paths_size(&paths)
                };

                items_to_import.push(ClipItem {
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
                    is_favorite: row.favorite,
                    note,
                    created_at: ts,
                    updated_at: ts,
                });
            }
            "image" => {
                let Some(src_img) = resolve_ecopaste_image(&source.data_dir, &row.value) else {
                    report.skipped += 1;
                    continue;
                };
                let Ok(bytes) = fs::read(&src_img) else {
                    report.skipped += 1;
                    continue;
                };
                if bytes.is_empty() {
                    report.skipped += 1;
                    continue;
                }
                let hash = compute_hash_bytes(&bytes);
                let ext = src_img
                    .extension()
                    .and_then(|e| e.to_str())
                    .filter(|e| !e.is_empty())
                    .unwrap_or("png");
                let dest_img = target_images_dir.join(format!("{}.{}", hash, ext));
                if !dest_img.exists() {
                    if fs::write(&dest_img, &bytes).is_ok() {
                        report.images_copied += 1;
                    }
                }
                let _ = crate::storage::thumbs::ensure_thumb_from_bytes(
                    target_data_dir,
                    &dest_img,
                    &bytes,
                );
                let byte_size = bytes.len() as u64;

                items_to_import.push(ClipItem {
                    id: 0,
                    kind: ClipKind::Image,
                    text_content: String::new(),
                    html_content: None,
                    image_path: Some(dest_img.to_string_lossy().to_string()),
                    image_width: row.width,
                    image_height: row.height,
                    file_paths: vec![],
                    icon_path: None,
                    byte_size,
                    char_count: 0,
                    content_hash: hash,
                    is_favorite: row.favorite,
                    note,
                    created_at: ts,
                    updated_at: ts,
                });
            }
            "html" => {
                let html = row.value.clone();
                let display_text = if !row.search.trim().is_empty() {
                    row.search.clone()
                } else {
                    strip_html_tags(&html)
                };
                if display_text.is_empty() && html.trim().is_empty() {
                    report.skipped += 1;
                    continue;
                }
                let hash =
                    compute_hash_bytes(format!("html:{}:{}", display_text, html).as_bytes());
                let char_count = display_text.chars().count();
                let byte_size = display_text.len() as u64;

                items_to_import.push(ClipItem {
                    id: 0,
                    kind: ClipKind::Html,
                    text_content: display_text,
                    html_content: Some(html),
                    image_path: None,
                    image_width: None,
                    image_height: None,
                    file_paths: vec![],
                    icon_path: None,
                    byte_size,
                    char_count,
                    content_hash: hash,
                    is_favorite: row.favorite,
                    note,
                    created_at: ts,
                    updated_at: ts,
                });
            }
            "rtf" => {
                let display_text = if !row.search.trim().is_empty() {
                    row.search.clone()
                } else {
                    row.value.clone()
                };
                if display_text.is_empty() {
                    report.skipped += 1;
                    continue;
                }
                let kind = classify_text(&display_text, None);
                let hash = compute_hash_bytes(format!("text:{}", display_text).as_bytes());
                let char_count = display_text.chars().count();
                let byte_size = display_text.len() as u64;

                items_to_import.push(ClipItem {
                    id: 0,
                    kind,
                    text_content: display_text,
                    html_content: None,
                    image_path: None,
                    image_width: None,
                    image_height: None,
                    file_paths: vec![],
                    icon_path: None,
                    byte_size,
                    char_count,
                    content_hash: hash,
                    is_favorite: row.favorite,
                    note,
                    created_at: ts,
                    updated_at: ts,
                });
            }
            _ => {
                let display_text = row.value.clone();
                if display_text.is_empty() {
                    report.skipped += 1;
                    continue;
                }
                let kind = match row.subtype.as_deref() {
                    Some("url") => ClipKind::Link,
                    Some("email") => ClipKind::Email,
                    Some("color") => ClipKind::Color,
                    _ => classify_text(&display_text, None),
                };
                let hash = compute_hash_bytes(format!("text:{}", display_text).as_bytes());
                let char_count = display_text.chars().count();
                let byte_size = display_text.len() as u64;

                items_to_import.push(ClipItem {
                    id: 0,
                    kind,
                    text_content: display_text,
                    html_content: None,
                    image_path: None,
                    image_width: None,
                    image_height: None,
                    file_paths: vec![],
                    icon_path: None,
                    byte_size,
                    char_count,
                    content_hash: hash,
                    is_favorite: row.favorite,
                    note,
                    created_at: ts,
                    updated_at: ts,
                });
            }
        }

        if is_media || processed % 10 == 0 || processed >= total {
            on_progress(MigrationProgress {
                stage: MigrationStage::Processing,
                current: processed.min(total),
                total,
                images_copied: report.images_copied,
            });
        }
    }

    on_progress(MigrationProgress {
        stage: MigrationStage::WritingDb,
        current: total,
        total,
        images_copied: report.images_copied,
    });

    let (inserted, merged) = target_db
        .import_items_batch(&items_to_import)
        .map_err(|e| format!("写入 SnapPaste 数据库失败: {}", e))?;
    report.imported = inserted;
    report.merged_existing = merged;

    if let (Some(settings), Some(store_path)) = (target_settings, source.store_json_path.as_ref()) {
        on_progress(MigrationProgress {
            stage: MigrationStage::SyncingSettings,
            current: total,
            total,
            images_copied: report.images_copied,
        });
        if migrate_ecopaste_settings(store_path, settings) {
            report.settings_migrated = true;
        }
    }

    Ok(report)
}

struct EcoRow {
    item_type: String,
    group: String,
    value: String,
    search: String,
    count: u64,
    width: Option<u32>,
    height: Option<u32>,
    favorite: bool,
    create_time: String,
    note: Option<String>,
    subtype: Option<String>,
}

struct TempDirGuard(Option<PathBuf>);
impl Drop for TempDirGuard {
    fn drop(&mut self) {
        if let Some(dir) = self.0.take() {
            let _ = fs::remove_dir_all(dir);
        }
    }
}

/// Safely open EcoPaste's SQLite DB read-only. If SQLite refuses read-only access (e.g., locked WAL
/// while EcoPaste is running), copies the DB + WAL/SHM files into a short-lived temp folder.
fn open_ecopaste_readonly(db_path: &Path) -> Result<(Connection, TempDirGuard), String> {
    if let Ok(conn) =
        Connection::open_with_flags(db_path, OpenFlags::SQLITE_OPEN_READ_ONLY | OpenFlags::SQLITE_OPEN_NO_MUTEX)
    {
        let _ = conn.execute_batch("PRAGMA busy_timeout = 3000; PRAGMA query_only = ON;");
        if conn.query_row("SELECT 1", [], |r| r.get::<_, i64>(0)).is_ok() {
            return Ok((conn, TempDirGuard(None)));
        }
    }

    let tmp_dir = std::env::temp_dir().join(format!("snappaste_eco_{}", uuid::Uuid::new_v4()));
    fs::create_dir_all(&tmp_dir).map_err(|e| format!("创建临时目录失败: {}", e))?;
    let tmp_db = tmp_dir.join("EcoPaste.db");
    fs::copy(db_path, &tmp_db).map_err(|e| format!("复制 EcoPaste 数据库快照失败: {}", e))?;
    for suffix in ["-wal", "-shm"] {
        let sidecar = PathBuf::from(format!("{}{}", db_path.display(), suffix));
        if sidecar.is_file() {
            let _ = fs::copy(&sidecar, tmp_dir.join(format!("EcoPaste.db{}", suffix)));
        }
    }

    let conn = Connection::open_with_flags(
        &tmp_db,
        OpenFlags::SQLITE_OPEN_READ_ONLY | OpenFlags::SQLITE_OPEN_NO_MUTEX,
    )
    .map_err(|e| format!("打开 EcoPaste 数据库失败: {}", e))?;
    let _ = conn.execute_batch("PRAGMA query_only = ON;");
    Ok((conn, TempDirGuard(Some(tmp_dir))))
}

fn resolve_ecopaste_image(eco_data_dir: &Path, raw_value: &str) -> Option<PathBuf> {
    let trimmed = raw_value.trim();
    if trimmed.is_empty() {
        return None;
    }
    let direct = PathBuf::from(trimmed);
    if direct.is_file() {
        return Some(direct);
    }
    let in_images = eco_data_dir.join("images").join(trimmed);
    if in_images.is_file() {
        return Some(in_images);
    }
    if let Some(name) = direct.file_name() {
        let by_name = eco_data_dir.join("images").join(name);
        if by_name.is_file() {
            return Some(by_name);
        }
    }
    None
}

fn copy_or_extract_file_icon(
    file_path: &str,
    eco_data_dir: &Path,
    target_data_dir: &Path,
) -> Option<String> {
    let p = Path::new(file_path);
    let eco_icons = eco_data_dir.join("icons");
    let target_icons = target_data_dir.join("icons");
    let _ = fs::create_dir_all(&target_icons);

    // Try fast O(1) reuse from EcoPaste's cached icons first (matches `<filename>.png` or `<ext>.png`)
    let mut candidates = Vec::new();
    if let Some(fname) = p.file_name().and_then(|s| s.to_str()) {
        candidates.push(format!("{}.png", fname));
    }
    if let Some(ext) = p.extension().and_then(|s| s.to_str()) {
        candidates.push(format!("{}.png", ext.to_ascii_lowercase()));
    }
    for cand in candidates {
        let src = eco_icons.join(&cand);
        if src.is_file() {
            let dest = target_icons.join(format!("eco_{}", cand));
            if dest.is_file() || fs::copy(&src, &dest).is_ok() {
                return Some(dest.to_string_lossy().to_string());
            }
        }
    }

    // Fallback: extract via Windows Shell only if the file actually exists locally
    if p.exists() {
        return shell_icon::extract_and_cache_icon(file_path, target_data_dir);
    }
    None
}

fn parse_ecopaste_timestamp(raw: &str) -> i64 {
    let s = raw.trim();
    if s.is_empty() {
        return Utc::now().timestamp();
    }
    if let Ok(naive) = NaiveDateTime::parse_from_str(s, "%Y-%m-%d %H:%M:%S") {
        if let Some(dt) = Local.from_local_datetime(&naive).single() {
            return dt.timestamp();
        }
        return naive.and_utc().timestamp();
    }
    if let Ok(dt) = chrono::DateTime::parse_from_rfc3339(s) {
        return dt.timestamp();
    }
    if let Ok(num) = s.parse::<i64>() {
        return if num > 10_000_000_000 {
            num / 1000
        } else {
            num
        };
    }
    Utc::now().timestamp()
}

fn strip_html_tags(html: &str) -> String {
    let mut out = String::with_capacity(html.len().min(4096));
    let mut in_tag = false;
    for ch in html.chars() {
        match ch {
            '<' => in_tag = true,
            '>' => in_tag = false,
            _ if !in_tag => out.push(ch),
            _ => {}
        }
    }
    out.trim().to_string()
}

/// Migrate compatible preferences from EcoPaste's `.store.json` (excluding hotkeys & autostart
/// to prevent conflicts with an active EcoPaste installation).
fn migrate_ecopaste_settings(store_path: &Path, target: &mut AppSettings) -> bool {
    let Ok(raw) = fs::read_to_string(store_path) else {
        return false;
    };
    let Ok(val) = serde_json::from_str::<serde_json::Value>(&raw) else {
        return false;
    };

    if let Some(cb) = val.get("clipboardStore") {
        if let Some(win) = cb.get("window") {
            if let Some(pos) = win.get("position").and_then(|v| v.as_str()) {
                target.window_position = match pos {
                    "follow" => WindowPosition::Cursor,
                    "center" => WindowPosition::Center,
                    _ => WindowPosition::Remember,
                };
            }
            if let Some(b) = win.get("backTop").and_then(|v| v.as_bool()) {
                target.scroll_top_on_activate = b;
            }
            if let Some(b) = win.get("showAll").and_then(|v| v.as_bool()) {
                target.reset_group_on_activate = b;
            }
        }
        if let Some(b) = cb.pointer("/audio/copy").and_then(|v| v.as_bool()) {
            target.copy_sound = b;
        }
        if let Some(srch) = cb.get("search") {
            if let Some(pos) = srch.get("position").and_then(|v| v.as_str()) {
                target.search_position = if pos == "bottom" {
                    SearchPosition::Bottom
                } else {
                    SearchPosition::Top
                };
            }
            if let Some(b) = srch.get("defaultFocus").and_then(|v| v.as_bool()) {
                target.search_auto_focus = b;
            }
            if let Some(b) = srch.get("autoClear").and_then(|v| v.as_bool()) {
                target.search_auto_clear = b;
            }
        }
        if let Some(ct) = cb.get("content") {
            if let Some(ap) = ct.get("autoPaste").and_then(|v| v.as_str()) {
                target.auto_paste = match ap {
                    "single" => AutoPasteMode::SingleClick,
                    "double" => AutoPasteMode::DoubleClick,
                    _ => AutoPasteMode::Off,
                };
            }
            if let Some(b) = ct.get("copyPlain").and_then(|v| v.as_bool()) {
                target.copy_as_plain = b;
            }
            if let Some(b) = ct.get("pastePlain").and_then(|v| v.as_bool()) {
                target.paste_as_plain = b;
            }
            if let Some(b) = ct.get("autoFavorite").and_then(|v| v.as_bool()) {
                target.auto_favorite = b;
            }
            if let Some(b) = ct.get("deleteConfirm").and_then(|v| v.as_bool()) {
                target.confirm_delete = b;
            }
            if let Some(b) = ct.get("autoSort").and_then(|v| v.as_bool()) {
                target.auto_sort = b;
            }
            if let Some(arr) = ct.get("operationButtons").and_then(|v| v.as_array()) {
                let btns: Vec<&str> = arr.iter().filter_map(|x| x.as_str()).collect();
                target.show_copy_btn = btns.contains(&"copy");
                target.show_paste_plain_btn = btns.contains(&"pastePlain");
                target.show_note_btn = btns.contains(&"notes") || btns.contains(&"note");
                target.show_favorite_btn = btns.contains(&"star");
                target.show_delete_btn = btns.contains(&"delete");
            }
        }
        if let Some(hist) = cb.get("history") {
            if let Some(d) = hist.get("duration").and_then(|v| v.as_u64()) {
                let unit = hist.get("unit").and_then(|v| v.as_u64()).unwrap_or(1).max(1);
                target.retention_days = (d.saturating_mul(unit)).min(u32::MAX as u64) as u32;
            }
            if let Some(m) = hist.get("maxCount").and_then(|v| v.as_u64()) {
                target.max_items = m.min(u32::MAX as u64) as u32;
            }
        }
    }

    if let Some(gs) = val.get("globalStore") {
        if let Some(app) = gs.get("appearance") {
            if let Some(th) = app.get("theme").and_then(|v| v.as_str()) {
                target.theme_mode = match th {
                    "light" => ThemeMode::Light,
                    "dark" => ThemeMode::Dark,
                    _ => ThemeMode::System,
                };
            }
            if let Some(lang) = app.get("language").and_then(|v| v.as_str()) {
                target.language = if lang.starts_with("en") {
                    Language::EnUs
                } else {
                    Language::ZhCn
                };
            }
        }
    }

    true
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::models::Category;

    #[test]
    fn test_ecopaste_migration_and_idempotency() {
        let base = std::env::temp_dir().join(format!("snappaste_ecomig_{}", uuid::Uuid::new_v4()));
        let eco_dir = base.join("eco");
        let snap_dir = base.join("snap");
        fs::create_dir_all(eco_dir.join("images")).unwrap();
        fs::create_dir_all(&snap_dir).unwrap();

        // Write fake image in EcoPaste images folder
        let img_bytes = b"\x89PNG\r\n\x1a\nFAKEIMAGECONTENT";
        fs::write(eco_dir.join("images").join("sample.png"), img_bytes).unwrap();

        // Write EcoPaste .store.json
        fs::write(
            eco_dir.join(".store.json"),
            r#"{
                "globalStore": {
                    "appearance": { "theme": "dark", "language": "zh-CN" }
                },
                "clipboardStore": {
                    "window": { "position": "follow", "backTop": true, "showAll": true },
                    "search": { "position": "bottom", "defaultFocus": true, "autoClear": false },
                    "content": {
                        "autoPaste": "single",
                        "copyPlain": true,
                        "pastePlain": false,
                        "operationButtons": ["copy", "notes", "star", "delete"],
                        "autoFavorite": true,
                        "deleteConfirm": false,
                        "autoSort": true
                    },
                    "history": { "duration": 90, "unit": 1, "maxCount": 300 }
                }
            }"#,
        )
        .unwrap();

        // Create mock EcoPaste.db
        let eco_db_path = eco_dir.join("EcoPaste.db");
        {
            let conn = Connection::open(&eco_db_path).unwrap();
            conn.execute_batch(
                "CREATE TABLE history (
                    id TEXT PRIMARY KEY,
                    type TEXT,
                    [group] TEXT,
                    value TEXT,
                    search TEXT,
                    count INTEGER,
                    width INTEGER,
                    height INTEGER,
                    favorite INTEGER DEFAULT 0,
                    createTime TEXT,
                    note TEXT,
                    subtype TEXT
                );",
            )
            .unwrap();
            conn.execute(
                "INSERT INTO history VALUES ('1','text','text','https://example.com','https://example.com',19,NULL,NULL,1,'2025-12-01 10:00:00','my bookmark','url')",
                [],
            )
            .unwrap();
            conn.execute(
                "INSERT INTO history VALUES ('2','text','text','#1677FF','#1677FF',7,NULL,NULL,0,'2025-12-01 10:05:00',NULL,'color')",
                [],
            )
            .unwrap();
            conn.execute(
                "INSERT INTO history VALUES ('3','html','text','<b>Hello</b>','Hello',5,NULL,NULL,0,'2025-12-01 10:10:00',NULL,NULL)",
                [],
            )
            .unwrap();
            conn.execute(
                "INSERT INTO history VALUES ('4','image','image','sample.png','',24,320,240,1,'2025-12-01 10:15:00','shot',NULL)",
                [],
            )
            .unwrap();
            conn.execute(
                "INSERT INTO history VALUES ('5','files','files','[\"C:\\\\Windows\\\\notepad.exe\"]','notepad.exe',1024,NULL,NULL,0,'2025-12-01 10:20:00',NULL,NULL)",
                [],
            )
            .unwrap();
        }

        // Inspect
        let source = inspect_ecopaste_path(&eco_dir).unwrap();
        assert_eq!(source.total_items, 5);
        assert_eq!(source.image_count, 1);
        assert_eq!(source.files_count, 1);
        assert_eq!(source.favorite_count, 2);

        // Migrate first time
        let mut target_db = Database::open(&snap_dir).unwrap();
        let mut settings = AppSettings::default();
        let rep1 = migrate_from_ecopaste(&source, &mut target_db, &snap_dir, Some(&mut settings))
            .unwrap();
        assert_eq!(rep1.imported, 5);
        assert_eq!(rep1.merged_existing, 0);
        assert_eq!(rep1.images_copied, 1);
        assert!(rep1.settings_migrated);

        // Verify migrated settings (and preserved non-conflicting hotkeys!)
        assert_eq!(settings.theme_mode, ThemeMode::Dark);
        assert_eq!(settings.window_position, WindowPosition::Cursor);
        assert_eq!(settings.search_position, SearchPosition::Bottom);
        assert_eq!(settings.auto_paste, AutoPasteMode::SingleClick);
        assert!(settings.show_note_btn);
        assert_eq!(settings.retention_days, 90);
        assert_eq!(settings.max_items, 300);
        assert_eq!(settings.open_main_hotkey, "Alt + C");
        assert_eq!(settings.open_pref_hotkey, "Alt + X");

        // Verify items in target DB
        let all = target_db.query_items(Category::All, "").unwrap();
        assert_eq!(all.len(), 5);
        let favs = target_db.query_items(Category::Favorite, "").unwrap();
        assert_eq!(favs.len(), 2);
        let imgs = target_db.query_items(Category::Image, "").unwrap();
        assert_eq!(imgs.len(), 1);
        assert!(Path::new(imgs[0].image_path.as_deref().unwrap()).is_file());
        assert_eq!(imgs[0].image_width, Some(320));
        assert_eq!(imgs[0].note.as_deref(), Some("shot"));

        // Migrate second time -> 100% idempotent, zero duplicates!
        let rep2 = migrate_from_ecopaste(&source, &mut target_db, &snap_dir, None).unwrap();
        assert_eq!(rep2.imported, 0);
        assert_eq!(rep2.merged_existing, 5);
        assert_eq!(target_db.query_items(Category::All, "").unwrap().len(), 5);

        drop(target_db);
        let _ = fs::remove_dir_all(&base);
    }
}
