use crate::models::{Category, ClipItem, ClipKind};
use chrono::Utc;
use rusqlite::{Connection, Result, params};
use std::fs;
use std::path::{Path, PathBuf};

pub struct Database {
    conn: Connection,
    data_dir: PathBuf,
}

impl Database {
    pub fn open(data_dir: &Path) -> Result<Self> {
        let _ = fs::create_dir_all(data_dir);
        let _ = fs::create_dir_all(data_dir.join("images"));
        let _ = fs::create_dir_all(data_dir.join("thumbs"));
        let _ = fs::create_dir_all(data_dir.join("icons"));

        let db_path = data_dir.join("SnapPaste.db");
        let legacy_db = data_dir.join("snappaste.db");
        if !db_path.is_file() && legacy_db.is_file() {
            let _ = fs::rename(&legacy_db, &db_path);
            for suffix in ["-wal", "-shm"] {
                let old_sc = data_dir.join(format!("snappaste.db{}", suffix));
                let new_sc = data_dir.join(format!("SnapPaste.db{}", suffix));
                if old_sc.is_file() && !new_sc.exists() {
                    let _ = fs::rename(&old_sc, &new_sc);
                }
            }
        }
        let conn = Connection::open(db_path)?;
        conn.execute_batch(
            "PRAGMA journal_mode = WAL;
             PRAGMA synchronous = NORMAL;
             PRAGMA busy_timeout = 5000;
             PRAGMA cache_size = -1024;
             PRAGMA mmap_size = 0;
             CREATE TABLE IF NOT EXISTS clipboard_items (
                 id INTEGER PRIMARY KEY AUTOINCREMENT,
                 kind TEXT NOT NULL,
                 text_content TEXT NOT NULL DEFAULT '',
                 html_content TEXT,
                 image_path TEXT,
                 image_width INTEGER,
                 image_height INTEGER,
                 file_paths_json TEXT NOT NULL DEFAULT '[]',
                 icon_path TEXT,
                 byte_size INTEGER NOT NULL DEFAULT 0,
                 char_count INTEGER NOT NULL DEFAULT 0,
                 content_hash TEXT NOT NULL,
                 is_favorite INTEGER NOT NULL DEFAULT 0,
                 note TEXT,
                 created_at INTEGER NOT NULL,
                 updated_at INTEGER NOT NULL
             );
             CREATE INDEX IF NOT EXISTS idx_items_updated ON clipboard_items(updated_at DESC);
             CREATE INDEX IF NOT EXISTS idx_items_hash ON clipboard_items(content_hash);",
        )?;
        // Migrate existing databases that were created before `note` column existed
        let _ = conn.execute("ALTER TABLE clipboard_items ADD COLUMN note TEXT", []);
        // Rewrite any legacy `com.snappaste.app` asset paths after folder rename to `SnapPaste`
        let _ = conn.execute(
            "UPDATE clipboard_items
             SET image_path = REPLACE(image_path, 'com.snappaste.app', 'SnapPaste'),
                 icon_path  = REPLACE(icon_path, 'com.snappaste.app', 'SnapPaste')
             WHERE image_path LIKE '%com.snappaste.app%' OR icon_path LIKE '%com.snappaste.app%'",
            [],
        );

        Ok(Self {
            conn,
            data_dir: data_dir.to_path_buf(),
        })
    }

    #[allow(dead_code)]
    pub fn data_dir(&self) -> &Path {
        &self.data_dir
    }

    pub fn shrink_memory(&self) {
        let _ = self.conn.execute_batch("PRAGMA shrink_memory;");
    }

    fn next_top_timestamp(&self) -> i64 {
        let now = Utc::now().timestamp();
        let max_ts: i64 = self
            .conn
            .query_row(
                "SELECT COALESCE(MAX(updated_at), 0) FROM clipboard_items",
                [],
                |r| r.get(0),
            )
            .unwrap_or(0);
        now.max(max_ts + 1)
    }

    pub fn insert_or_bump(&self, item: &ClipItem, auto_sort: bool) -> Result<i64> {
        let next_ts = self.next_top_timestamp();
        let mut existing: Option<(i64, i64)> = self
            .conn
            .query_row(
                "SELECT id, is_favorite FROM clipboard_items WHERE content_hash = ?1 ORDER BY updated_at DESC LIMIT 1",
                params![item.content_hash],
                |r| Ok((r.get(0)?, r.get(1)?)),
            )
            .ok();

        // Fallback match for text/HTML copied from apps that vary dynamic CF_HTML headers
        if existing.is_none()
            && !item.text_content.is_empty()
            && matches!(
                item.kind,
                ClipKind::PlainText | ClipKind::Link | ClipKind::Email | ClipKind::Color | ClipKind::Html
            )
        {
            existing = self
                .conn
                .query_row(
                    "SELECT id, is_favorite FROM clipboard_items
                     WHERE kind IN ('plain_text', 'link', 'email', 'color', 'html')
                       AND text_content = ?1
                     ORDER BY updated_at DESC LIMIT 1",
                    params![item.text_content],
                    |r| Ok((r.get(0)?, r.get(1)?)),
                )
                .ok();
        }

        if let Some((existing_id, _)) = existing {
            if auto_sort {
                self.conn.execute(
                    "UPDATE clipboard_items SET updated_at = ?1 WHERE id = ?2",
                    params![next_ts, existing_id],
                )?;
            }
            return Ok(existing_id);
        }

        let now = Utc::now().timestamp();
        let created_ts = item.created_at;
        let updated_ts = if item.updated_at >= now - 2 {
            item.updated_at.max(next_ts)
        } else {
            item.updated_at
        };
        let file_paths_json =
            serde_json::to_string(&item.file_paths).unwrap_or_else(|_| "[]".to_string());
        self.conn.execute(
            "INSERT INTO clipboard_items (
                kind, text_content, html_content, image_path, image_width, image_height,
                file_paths_json, icon_path, byte_size, char_count, content_hash,
                is_favorite, note, created_at, updated_at
             ) VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8, ?9, ?10, ?11, ?12, ?13, ?14, ?15)",
            params![
                item.kind.as_db_str(),
                item.text_content,
                item.html_content,
                item.image_path,
                item.image_width.map(|v| v as i64),
                item.image_height.map(|v| v as i64),
                file_paths_json,
                item.icon_path,
                item.byte_size as i64,
                item.char_count as i64,
                item.content_hash,
                if item.is_favorite { 1i64 } else { 0i64 },
                item.note,
                created_ts,
                updated_ts,
            ],
        )?;
        Ok(self.conn.last_insert_rowid())
    }

    /// Bulk-import historical items (e.g. from EcoPaste) inside a single transaction,
    /// preserving original timestamps, favorites, and notes without duplicating existing hashes.
    /// Returns `(inserted_count, merged_existing_count)`.
    pub fn import_items_batch(&mut self, items: &[ClipItem]) -> Result<(usize, usize)> {
        let tx = self.conn.transaction()?;
        let mut inserted = 0usize;
        let mut merged = 0usize;

        for item in items {
            let existing: Option<(i64, i64, Option<String>)> = tx
                .query_row(
                    "SELECT id, is_favorite, note FROM clipboard_items WHERE content_hash = ?1 LIMIT 1",
                    params![item.content_hash],
                    |r| Ok((r.get(0)?, r.get(1)?, r.get(2)?)),
                )
                .ok();

            if let Some((existing_id, existing_fav, existing_note)) = existing {
                let next_fav = if existing_fav != 0 || item.is_favorite {
                    1i64
                } else {
                    0i64
                };
                let next_note = existing_note
                    .filter(|s| !s.trim().is_empty())
                    .or_else(|| item.note.clone());
                tx.execute(
                    "UPDATE clipboard_items SET is_favorite = ?1, note = ?2 WHERE id = ?3",
                    params![next_fav, next_note, existing_id],
                )?;
                merged += 1;
                continue;
            }

            let file_paths_json =
                serde_json::to_string(&item.file_paths).unwrap_or_else(|_| "[]".to_string());
            tx.execute(
                "INSERT INTO clipboard_items (
                    kind, text_content, html_content, image_path, image_width, image_height,
                    file_paths_json, icon_path, byte_size, char_count, content_hash,
                    is_favorite, note, created_at, updated_at
                 ) VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8, ?9, ?10, ?11, ?12, ?13, ?14, ?15)",
                params![
                    item.kind.as_db_str(),
                    item.text_content,
                    item.html_content,
                    item.image_path,
                    item.image_width.map(|v| v as i64),
                    item.image_height.map(|v| v as i64),
                    file_paths_json,
                    item.icon_path,
                    item.byte_size as i64,
                    item.char_count as i64,
                    item.content_hash,
                    if item.is_favorite { 1i64 } else { 0i64 },
                    item.note,
                    item.created_at,
                    item.updated_at,
                ],
            )?;
            inserted += 1;
        }

        tx.commit()?;
        Ok((inserted, merged))
    }

    /// Paginated lightweight summary query for list rendering:
    /// truncates `text_content` to 240 chars and omits `html_content` so RAM stays minimal.
    pub fn query_items_page(
        &self,
        category: Category,
        search: &str,
        limit: usize,
        offset: usize,
    ) -> Result<Vec<ClipItem>> {
        let mut sql = String::from(
            "SELECT id, kind, SUBSTR(text_content, 1, 240), NULL, image_path, image_width, image_height,
                    file_paths_json, icon_path, byte_size, char_count, content_hash,
                    is_favorite, note, created_at, updated_at
             FROM clipboard_items WHERE 1=1",
        );

        match category {
            Category::All => {}
            Category::Text => {
                sql.push_str(" AND kind IN ('plain_text', 'link', 'email', 'color', 'html')");
            }
            Category::Image => {
                sql.push_str(" AND kind = 'image'");
            }
            Category::Files => {
                sql.push_str(" AND kind = 'files'");
            }
            Category::Favorite => {
                sql.push_str(" AND is_favorite = 1");
            }
        }

        let needle = search.trim().to_lowercase();
        let has_search = !needle.is_empty();
        if has_search {
            sql.push_str(
                " AND (LOWER(text_content) LIKE ?1 OR LOWER(file_paths_json) LIKE ?1 OR LOWER(COALESCE(note, '')) LIKE ?1)",
            );
            sql.push_str(" ORDER BY updated_at DESC, id DESC LIMIT ?2 OFFSET ?3");
        } else {
            sql.push_str(" ORDER BY updated_at DESC, id DESC LIMIT ?1 OFFSET ?2");
        }

        let mut stmt = self.conn.prepare(&sql)?;
        let mapper = Self::map_row;

        let mut out = Vec::new();
        if has_search {
            let pattern = format!("%{}%", needle);
            let rows = stmt.query_map(params![pattern, limit as i64, offset as i64], mapper)?;
            for r in rows {
                out.push(r?);
            }
        } else {
            let rows = stmt.query_map(params![limit as i64, offset as i64], mapper)?;
            for r in rows {
                out.push(r?);
            }
        }
        Ok(out)
    }

    /// Fetch the full item record (including complete `text_content` and `html_content`) by ID.
    pub fn get_item_by_id(&self, id: i64) -> Result<Option<ClipItem>> {
        let mut stmt = self.conn.prepare(
            "SELECT id, kind, text_content, html_content, image_path, image_width, image_height,
                    file_paths_json, icon_path, byte_size, char_count, content_hash,
                    is_favorite, note, created_at, updated_at
             FROM clipboard_items WHERE id = ?1 LIMIT 1",
        )?;
        match stmt.query_row(params![id], Self::map_row) {
            Ok(item) => Ok(Some(item)),
            Err(rusqlite::Error::QueryReturnedNoRows) => Ok(None),
            Err(e) => Err(e),
        }
    }

    /// Fetch the full item at `index` in the All category (used by Quick Paste 1~9).
    pub fn get_nth_all_item(&self, index: usize) -> Result<Option<ClipItem>> {
        let mut stmt = self.conn.prepare(
            "SELECT id, kind, text_content, html_content, image_path, image_width, image_height,
                    file_paths_json, icon_path, byte_size, char_count, content_hash,
                    is_favorite, note, created_at, updated_at
             FROM clipboard_items
             ORDER BY updated_at DESC, id DESC
             LIMIT 1 OFFSET ?1",
        )?;
        match stmt.query_row(params![index as i64], Self::map_row) {
            Ok(item) => Ok(Some(item)),
            Err(rusqlite::Error::QueryReturnedNoRows) => Ok(None),
            Err(e) => Err(e),
        }
    }

    fn map_row(row: &rusqlite::Row<'_>) -> Result<ClipItem> {
        let kind_str: String = row.get(1)?;
        let file_json: String = row.get(7)?;
        let file_paths: Vec<String> = serde_json::from_str(&file_json).unwrap_or_default();
        Ok(ClipItem {
            id: row.get(0)?,
            kind: ClipKind::from_db_str(&kind_str),
            text_content: row.get(2)?,
            html_content: row.get(3)?,
            image_path: row.get(4)?,
            image_width: row.get::<_, Option<i64>>(5)?.map(|v| v as u32),
            image_height: row.get::<_, Option<i64>>(6)?.map(|v| v as u32),
            file_paths,
            icon_path: row.get(8)?,
            byte_size: row.get::<_, i64>(9)?.max(0) as u64,
            char_count: row.get::<_, i64>(10)?.max(0) as usize,
            content_hash: row.get(11)?,
            is_favorite: row.get::<_, i64>(12)? != 0,
            note: row.get(13)?,
            created_at: row.get(14)?,
            updated_at: row.get(15)?,
        })
    }

    #[allow(dead_code)]
    pub fn query_items(&self, category: Category, search: &str) -> Result<Vec<ClipItem>> {
        let mut sql = String::from(
            "SELECT id, kind, text_content, html_content, image_path, image_width, image_height,
                    file_paths_json, icon_path, byte_size, char_count, content_hash,
                    is_favorite, note, created_at, updated_at
             FROM clipboard_items WHERE 1=1",
        );

        match category {
            Category::All => {}
            Category::Text => {
                sql.push_str(" AND kind IN ('plain_text', 'link', 'email', 'color', 'html')");
            }
            Category::Image => {
                sql.push_str(" AND kind = 'image'");
            }
            Category::Files => {
                sql.push_str(" AND kind = 'files'");
            }
            Category::Favorite => {
                sql.push_str(" AND is_favorite = 1");
            }
        }

        let needle = search.trim().to_lowercase();
        let has_search = !needle.is_empty();
        if has_search {
            sql.push_str(
                " AND (LOWER(text_content) LIKE ?1 OR LOWER(file_paths_json) LIKE ?1 OR LOWER(COALESCE(note, '')) LIKE ?1)",
            );
        }
        sql.push_str(" ORDER BY updated_at DESC, id DESC");

        let mut stmt = self.conn.prepare(&sql)?;
        let pattern = format!("%{}%", needle);

        let mapper = |row: &rusqlite::Row<'_>| -> Result<ClipItem> {
            let kind_str: String = row.get(1)?;
            let file_json: String = row.get(7)?;
            let file_paths: Vec<String> = serde_json::from_str(&file_json).unwrap_or_default();
            Ok(ClipItem {
                id: row.get(0)?,
                kind: ClipKind::from_db_str(&kind_str),
                text_content: row.get(2)?,
                html_content: row.get(3)?,
                image_path: row.get(4)?,
                image_width: row.get::<_, Option<i64>>(5)?.map(|v| v as u32),
                image_height: row.get::<_, Option<i64>>(6)?.map(|v| v as u32),
                file_paths,
                icon_path: row.get(8)?,
                byte_size: row.get::<_, i64>(9)?.max(0) as u64,
                char_count: row.get::<_, i64>(10)?.max(0) as usize,
                content_hash: row.get(11)?,
                is_favorite: row.get::<_, i64>(12)? != 0,
                note: row.get(13)?,
                created_at: row.get(14)?,
                updated_at: row.get(15)?,
            })
        };

        let mut out = Vec::new();
        if has_search {
            let rows = stmt.query_map(params![pattern], mapper)?;
            for r in rows {
                out.push(r?);
            }
        } else {
            let rows = stmt.query_map([], mapper)?;
            for r in rows {
                out.push(r?);
            }
        }
        Ok(out)
    }

    pub fn toggle_favorite(&self, id: i64) -> Result<bool> {
        let current: i64 = self.conn.query_row(
            "SELECT is_favorite FROM clipboard_items WHERE id = ?1",
            params![id],
            |r| r.get(0),
        )?;
        let next = if current == 0 { 1i64 } else { 0i64 };
        self.conn.execute(
            "UPDATE clipboard_items SET is_favorite = ?1 WHERE id = ?2",
            params![next, id],
        )?;
        Ok(next != 0)
    }

    pub fn bump_to_top(&self, id: i64) -> Result<()> {
        let next_ts = self.next_top_timestamp();
        self.conn.execute(
            "UPDATE clipboard_items SET updated_at = ?1 WHERE id = ?2",
            params![next_ts, id],
        )?;
        Ok(())
    }

    pub fn delete_item(&self, id: i64) -> Result<()> {
        if let Ok((img, _icon)) = self.conn.query_row(
            "SELECT image_path, icon_path FROM clipboard_items WHERE id = ?1",
            params![id],
            |r| Ok((r.get::<_, Option<String>>(0)?, r.get::<_, Option<String>>(1)?)),
        ) {
            if let Some(p) = img {
                crate::storage::thumbs::remove_thumb_for(&self.data_dir, Path::new(&p));
                let _ = fs::remove_file(p);
            }
        }
        self.conn
            .execute("DELETE FROM clipboard_items WHERE id = ?1", params![id])?;
        Ok(())
    }

    pub fn update_note(&self, id: i64, note: Option<&str>, auto_favorite: bool) -> Result<()> {
        let cleaned = note.map(|s| s.trim()).filter(|s| !s.is_empty());
        if auto_favorite && cleaned.is_some() {
            self.conn.execute(
                "UPDATE clipboard_items SET note = ?1, is_favorite = 1 WHERE id = ?2",
                params![cleaned, id],
            )?;
        } else {
            self.conn.execute(
                "UPDATE clipboard_items SET note = ?1 WHERE id = ?2",
                params![cleaned, id],
            )?;
        }
        Ok(())
    }

    pub fn clear_history_range(
        &self,
        since_seconds: Option<i64>,
        include_favorites: bool,
    ) -> Result<usize> {
        let mut conds = Vec::new();
        if !include_favorites {
            conds.push("is_favorite = 0".to_string());
        }
        let cutoff = since_seconds.map(|secs| Utc::now().timestamp() - secs);
        if cutoff.is_some() {
            conds.push("updated_at >= ?1".to_string());
        }
        let where_clause = if conds.is_empty() {
            String::new()
        } else {
            format!(" WHERE {}", conds.join(" AND "))
        };

        let select_sql = format!("SELECT image_path FROM clipboard_items{}", where_clause);
        let delete_sql = format!("DELETE FROM clipboard_items{}", where_clause);

        let paths: Vec<Option<String>> = if let Some(c) = cutoff {
            let mut stmt = self.conn.prepare(&select_sql)?;
            let mapped = stmt
                .query_map(params![c], |r| r.get(0))?
                .filter_map(|r| r.ok())
                .collect();
            mapped
        } else {
            let mut stmt = self.conn.prepare(&select_sql)?;
            let mapped = stmt
                .query_map([], |r| r.get(0))?
                .filter_map(|r| r.ok())
                .collect();
            mapped
        };
        for p in paths.into_iter().flatten() {
            crate::storage::thumbs::remove_thumb_for(&self.data_dir, Path::new(&p));
            let _ = fs::remove_file(p);
        }

        let deleted = if let Some(c) = cutoff {
            self.conn.execute(&delete_sql, params![c])?
        } else {
            self.conn.execute(&delete_sql, [])?
        };
        Ok(deleted)
    }

    #[allow(dead_code)]
    pub fn clear_history(&self, include_favorites: bool) -> Result<usize> {
        self.clear_history_range(None, include_favorites)
    }

    /// Prunes ONLY non-favorite items (`is_favorite = 0`) exceeding retention_days or max_items.
    pub fn prune_history(&self, retention_days: u32, max_items: u32) -> Result<usize> {
        let mut total_deleted = 0usize;

        if retention_days > 0 {
            let cutoff = Utc::now().timestamp() - (retention_days as i64) * 86_400;
            let mut stmt = self.conn.prepare(
                "SELECT image_path FROM clipboard_items WHERE is_favorite = 0 AND updated_at < ?1",
            )?;
            let paths: Vec<Option<String>> = stmt
                .query_map(params![cutoff], |r| r.get(0))?
                .filter_map(|r| r.ok())
                .collect();
            for p in paths.into_iter().flatten() {
                let _ = fs::remove_file(p);
            }
            total_deleted += self.conn.execute(
                "DELETE FROM clipboard_items WHERE is_favorite = 0 AND updated_at < ?1",
                params![cutoff],
            )?;
        }

        if max_items > 0 {
            let mut stmt = self.conn.prepare(
                "SELECT id, image_path FROM clipboard_items
                 WHERE is_favorite = 0
                 ORDER BY updated_at DESC, id DESC
                 LIMIT -1 OFFSET ?1",
            )?;
            let victims: Vec<(i64, Option<String>)> = stmt
                .query_map(params![max_items as i64], |r| Ok((r.get(0)?, r.get(1)?)))?
                .filter_map(|r| r.ok())
                .collect();
            for (id, img) in victims {
                if let Some(p) = img {
                    crate::storage::thumbs::remove_thumb_for(&self.data_dir, Path::new(&p));
                    let _ = fs::remove_file(p);
                }
                total_deleted += self
                    .conn
                    .execute("DELETE FROM clipboard_items WHERE id = ?1", params![id])?;
            }
        }

        Ok(total_deleted)
    }

    pub fn stats(&self) -> (usize, usize, u64) {
        let total: usize = self
            .conn
            .query_row("SELECT COUNT(*) FROM clipboard_items", [], |r| r.get(0))
            .unwrap_or(0);
        let favorites: usize = self
            .conn
            .query_row(
                "SELECT COUNT(*) FROM clipboard_items WHERE is_favorite = 1",
                [],
                |r| r.get(0),
            )
            .unwrap_or(0);
        let bytes = dir_size_bytes(&self.data_dir);
        (total, favorites, bytes)
    }
}

fn dir_size_bytes(dir: &Path) -> u64 {
    walkdir::WalkDir::new(dir)
        .into_iter()
        .filter_map(|e| e.ok())
        .filter_map(|e| e.metadata().ok())
        .filter(|m| m.is_file())
        .map(|m| m.len())
        .sum()
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::models::item::compute_hash_bytes;

    fn make_text_item(text: &str, is_favorite: bool, ts: i64) -> ClipItem {
        ClipItem {
            id: 0,
            kind: ClipKind::PlainText,
            text_content: text.to_string(),
            html_content: None,
            image_path: None,
            image_width: None,
            image_height: None,
            file_paths: vec![],
            icon_path: None,
            byte_size: text.len() as u64,
            char_count: text.chars().count(),
            content_hash: compute_hash_bytes(text.as_bytes()),
            is_favorite,
            note: None,
            created_at: ts,
            updated_at: ts,
        }
    }

    #[test]
    fn test_dedupe_and_prune_preserves_favorites() {
        let tmp = std::env::temp_dir().join(format!("snappaste_test_{}", uuid::Uuid::new_v4()));
        let db = Database::open(&tmp).unwrap();
        let now = Utc::now().timestamp();

        db.insert_or_bump(&make_text_item("fav-old", true, now - 200 * 86_400), true)
            .unwrap();
        db.insert_or_bump(&make_text_item("normal-old", false, now - 200 * 86_400), true)
            .unwrap();
        db.insert_or_bump(&make_text_item("a", false, now - 10), true)
            .unwrap();
        db.insert_or_bump(&make_text_item("b", false, now - 5), true)
            .unwrap();
        db.insert_or_bump(&make_text_item("c", false, now - 1), true)
            .unwrap();
        // Duplicate "a" should not increase count
        db.insert_or_bump(&make_text_item("a", false, now), true)
            .unwrap();

        let all = db.query_items(Category::All, "").unwrap();
        assert_eq!(all.len(), 5);
        assert_eq!(all[0].text_content, "a");

        // Prune: retention 120 days, max 2 non-favorite items
        db.prune_history(120, 2).unwrap();
        let remaining = db.query_items(Category::All, "").unwrap();
        // fav-old must survive + top 2 non-favorites ("a", "c")
        assert_eq!(remaining.len(), 3);
        assert!(remaining.iter().any(|i| i.text_content == "fav-old"));

        drop(db);
        let _ = fs::remove_dir_all(&tmp);
    }

    #[test]
    fn test_auto_sort_same_second_bump() {
        let tmp = std::env::temp_dir().join(format!("snappaste_sort_{}", uuid::Uuid::new_v4()));
        let db = Database::open(&tmp).unwrap();
        let now = Utc::now().timestamp();

        let id_a = db.insert_or_bump(&make_text_item("first", false, now), true).unwrap();
        let _id_b = db.insert_or_bump(&make_text_item("second", false, now), true).unwrap();
        let _id_c = db.insert_or_bump(&make_text_item("third", false, now), true).unwrap();

        let items = db.query_items(Category::All, "").unwrap();
        assert_eq!(items[0].text_content, "third");

        // Re-copy "first" within the same second with auto_sort = false -> order unchanged
        db.insert_or_bump(&make_text_item("first", false, now), false).unwrap();
        let items = db.query_items(Category::All, "").unwrap();
        assert_eq!(items[0].text_content, "third");

        // Re-copy "first" within the same second with auto_sort = true -> jumps strictly to index 0
        db.insert_or_bump(&make_text_item("first", false, now), true).unwrap();
        let items = db.query_items(Category::All, "").unwrap();
        assert_eq!(items[0].text_content, "first");

        // Manual bump_to_top (e.g. clicking Copy button) within the same second -> jumps to index 0
        let id_second = items.iter().find(|i| i.text_content == "second").unwrap().id;
        db.bump_to_top(id_second).unwrap();
        let items = db.query_items(Category::All, "").unwrap();
        assert_eq!(items[0].text_content, "second");
        assert_ne!(id_a, id_second);

        drop(db);
        let _ = fs::remove_dir_all(&tmp);
    }

    #[test]
    fn test_summary_pagination_and_full_fetch() {
        let tmp = std::env::temp_dir().join(format!("snappaste_page_{}", uuid::Uuid::new_v4()));
        let db = Database::open(&tmp).unwrap();
        let now = Utc::now().timestamp();

        let long_text = "A".repeat(1200);
        let long_html = format!("<div>{}</div>", long_text);
        let mut rich = make_text_item(&long_text, false, now);
        rich.kind = ClipKind::Html;
        rich.html_content = Some(long_html.clone());
        let id_rich = db.insert_or_bump(&rich, true).unwrap();

        for i in 0..5 {
            db.insert_or_bump(&make_text_item(&format!("item-{}", i), false, now), true)
                .unwrap();
        }

        // Page 1 (limit 3) and Page 2 (limit 3, offset 3) cover all 6 items without duplicates
        let p1 = db.query_items_page(Category::All, "", 3, 0).unwrap();
        let p2 = db.query_items_page(Category::All, "", 3, 3).unwrap();
        assert_eq!(p1.len(), 3);
        assert_eq!(p2.len(), 3);

        let summary_rich = p2.iter().find(|i| i.id == id_rich).unwrap();
        assert_eq!(summary_rich.text_content.chars().count(), 240);
        assert!(summary_rich.html_content.is_none());

        // Full fetch restores complete text & HTML
        let full_rich = db.get_item_by_id(id_rich).unwrap().unwrap();
        assert_eq!(full_rich.text_content.len(), 1200);
        assert_eq!(full_rich.html_content.as_deref(), Some(long_html.as_str()));

        db.shrink_memory();
        drop(db);
        let _ = fs::remove_dir_all(&tmp);
    }
}
