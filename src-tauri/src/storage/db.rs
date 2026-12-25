use crate::models::{ClipboardItem, Settings};
use crate::storage::crypto::AppCipher;
use rusqlite::{params, Connection, OptionalExtension};
use sha2::{Digest, Sha256};
use std::path::{Path, PathBuf};

pub struct Database {
    conn: Connection,
    db_path: PathBuf,
    cipher: AppCipher,
}

pub fn compute_dedupe_hash(item: &ClipboardItem) -> String {
    let mut hasher = Sha256::new();
    hasher.update(item.item_type.as_bytes());
    hasher.update(b"\0");
    hasher.update(item.content.as_bytes());
    hasher.update(b"\0");
    if let Some(html) = &item.html {
        hasher.update(html.as_bytes());
    }
    hasher.update(b"\0");
    if let Some(rtf) = &item.rtf {
        hasher.update(rtf.as_bytes());
    }
    hasher.update(b"\0");
    if let Some(files) = &item.files {
        for f in files {
            hasher.update(f.as_bytes());
            hasher.update(b"\0");
        }
    }
    format!("{:x}", hasher.finalize())
}

/// Encrypt and INSERT/UPDATE a single item row. Shared by `upsert_item` and the
/// incremental `sync_changes` path so the SQL and encryption live in one place.
fn upsert_conn(conn: &Connection, cipher: &AppCipher, item: &ClipboardItem) -> Result<(), String> {
    let dedupe_hash = compute_dedupe_hash(item);
    let content_enc = cipher.encrypt_string(&item.content)?;
    let html_enc = match &item.html {
        Some(h) if !h.is_empty() => Some(cipher.encrypt_string(h)?),
        _ => None,
    };
    let rtf_enc = match &item.rtf {
        Some(r) if !r.is_empty() => Some(cipher.encrypt_string(r)?),
        _ => None,
    };
    let files_enc = match &item.files {
        Some(f) if !f.is_empty() => {
            let json = serde_json::to_string(f).unwrap_or_default();
            Some(cipher.encrypt_string(&json)?)
        }
        _ => None,
    };
    let ocr_text_enc = match &item.ocr_text {
        Some(o) if !o.trim().is_empty() => Some(cipher.encrypt_string(o)?),
        _ => None,
    };
    let title_enc = match &item.title {
        Some(t) if !t.trim().is_empty() => Some(cipher.encrypt_string(t)?),
        _ => None,
    };
    let tags_json = serde_json::to_string(&item.tags).unwrap_or_else(|_| "[]".to_string());
    let copy_ts_json =
        serde_json::to_string(&item.copy_timestamps).unwrap_or_else(|_| "[]".to_string());

    conn.execute(
        "INSERT INTO items (
            id, dedupe_hash, item_type, content_enc, html_enc, rtf_enc, files_enc, image_path,
            timestamp, first_timestamp, copy_count, pinned, favorited,
            tags_json, copy_timestamps_json, workspace, workspace_manual, source_application, ocr_text_enc, title_enc
        ) VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8, ?9, ?10, ?11, ?12, ?13, ?14, ?15, ?16, ?17, ?18, ?19, ?20)
        ON CONFLICT(id) DO UPDATE SET
            dedupe_hash = excluded.dedupe_hash,
            item_type = excluded.item_type,
            content_enc = excluded.content_enc,
            html_enc = excluded.html_enc,
            rtf_enc = excluded.rtf_enc,
            files_enc = excluded.files_enc,
            image_path = excluded.image_path,
            timestamp = excluded.timestamp,
            first_timestamp = excluded.first_timestamp,
            copy_count = excluded.copy_count,
            pinned = excluded.pinned,
            favorited = excluded.favorited,
            tags_json = excluded.tags_json,
            copy_timestamps_json = excluded.copy_timestamps_json,
            workspace = excluded.workspace,
            workspace_manual = excluded.workspace_manual,
            source_application = excluded.source_application,
            ocr_text_enc = excluded.ocr_text_enc,
            title_enc = excluded.title_enc",
        params![
            item.id,
            dedupe_hash,
            item.item_type,
            content_enc,
            html_enc,
            rtf_enc,
            files_enc,
            item.image_path,
            item.timestamp,
            item.first_timestamp,
            item.copy_count,
            if item.pinned { 1i64 } else { 0i64 },
            if item.favorited { 1i64 } else { 0i64 },
            tags_json,
            copy_ts_json,
            item.workspace,
            if item.workspace_manual { 1i64 } else { 0i64 },
            item.source_application,
            ocr_text_enc,
            title_enc,
        ],
    )
    .map_err(|e| format!("Failed to upsert item: {e}"))?;
    Ok(())
}

impl Database {
    pub fn open(db_path: &Path, cipher: AppCipher) -> Result<Self, String> {
        if let Some(parent) = db_path.parent() {
            std::fs::create_dir_all(parent)
                .map_err(|e| format!("Failed to create database directory: {e}"))?;
        }
        let conn = Connection::open(db_path)
            .map_err(|e| format!("Failed to open SQLite database: {e}"))?;

        conn.execute_batch(
            "
            PRAGMA journal_mode = WAL;
            -- NORMAL is crash-safe under WAL and avoids a full fsync on every
            -- commit; the clipboard hot path commits far more often than FULL allows.
            -- Tradeoff: an OS/power-loss crash can drop the last few transactions.
            PRAGMA synchronous = NORMAL;
            -- Keep temp B-trees (ORDER BY / sorts during load) in memory.
            PRAGMA temp_store = MEMORY;
            -- 16 MiB page cache (negative = KiB) so hot rows/pages stay resident.
            PRAGMA cache_size = -16000;
            -- Memory-map up to 256 MiB of the DB file to cut read() syscalls on load.
            PRAGMA mmap_size = 268435456;
            PRAGMA foreign_keys = ON;
            PRAGMA busy_timeout = 5000;

            CREATE TABLE IF NOT EXISTS items (
                id TEXT PRIMARY KEY,
                dedupe_hash TEXT NOT NULL,
                item_type TEXT NOT NULL,
                content_enc BLOB NOT NULL,
                html_enc BLOB,
                rtf_enc BLOB,
                files_enc BLOB,
                image_path TEXT,
                timestamp INTEGER NOT NULL,
                first_timestamp INTEGER NOT NULL,
                copy_count INTEGER NOT NULL DEFAULT 1,
                pinned INTEGER NOT NULL DEFAULT 0,
                favorited INTEGER NOT NULL DEFAULT 0,
                tags_json TEXT NOT NULL DEFAULT '[]',
                copy_timestamps_json TEXT NOT NULL DEFAULT '[]',
                workspace TEXT,
                workspace_manual INTEGER NOT NULL DEFAULT 0,
                source_application TEXT
            );

            CREATE INDEX IF NOT EXISTS idx_items_timestamp ON items(timestamp DESC);
            CREATE INDEX IF NOT EXISTS idx_items_dedupe ON items(dedupe_hash);

            CREATE TABLE IF NOT EXISTS settings (
                key TEXT PRIMARY KEY,
                value_enc BLOB NOT NULL
            );

            CREATE TABLE IF NOT EXISTS meta (
                key TEXT PRIMARY KEY,
                value TEXT NOT NULL
            );
            ",
        )
        .map_err(|e| format!("Failed to initialize SQLite schema: {e}"))?;

        // Non-destructive schema migrations: add newer encrypted columns when upgrading old DBs.
        let existing_cols = {
            let mut stmt = conn
                .prepare("PRAGMA table_info(items)")
                .map_err(|e| format!("Failed to inspect items schema: {e}"))?;
            let cols: Vec<String> = stmt
                .query_map([], |row| row.get::<_, String>(1))
                .map_err(|e| format!("Failed to read table_info: {e}"))?
                .filter_map(Result::ok)
                .collect();
            cols
        };
        if !existing_cols.iter().any(|c| c == "ocr_text_enc") {
            conn.execute("ALTER TABLE items ADD COLUMN ocr_text_enc BLOB", [])
                .map_err(|e| format!("Failed to migrate items table with ocr_text_enc: {e}"))?;
        }
        if !existing_cols.iter().any(|c| c == "title_enc") {
            conn.execute("ALTER TABLE items ADD COLUMN title_enc BLOB", [])
                .map_err(|e| format!("Failed to migrate items table with title_enc: {e}"))?;
        }

        Ok(Self {
            conn,
            db_path: db_path.to_path_buf(),
            cipher,
        })
    }

    pub fn db_path(&self) -> &Path {
        &self.db_path
    }

    pub fn db_size_bytes(&self) -> u64 {
        std::fs::metadata(&self.db_path)
            .map(|m| m.len())
            .unwrap_or(0)
    }

    pub fn load_all_items(&self) -> Result<Vec<ClipboardItem>, String> {
        let mut stmt = self
            .conn
            .prepare(
                "SELECT id, item_type, content_enc, html_enc, rtf_enc, files_enc, image_path,
                        timestamp, first_timestamp, copy_count, pinned, favorited,
                        tags_json, copy_timestamps_json, workspace, workspace_manual, source_application, ocr_text_enc, title_enc
                 FROM items
                 ORDER BY timestamp DESC",
            )
            .map_err(|e| format!("Failed to prepare load_all_items: {e}"))?;

        let rows = stmt
            .query_map([], |row| {
                let id: String = row.get(0)?;
                let item_type: String = row.get(1)?;
                let content_enc: Vec<u8> = row.get(2)?;
                let html_enc: Option<Vec<u8>> = row.get(3)?;
                let rtf_enc: Option<Vec<u8>> = row.get(4)?;
                let files_enc: Option<Vec<u8>> = row.get(5)?;
                let image_path: Option<String> = row.get(6)?;
                let timestamp: i64 = row.get(7)?;
                let first_timestamp: i64 = row.get(8)?;
                let copy_count: i64 = row.get(9)?;
                let pinned: i64 = row.get(10)?;
                let favorited: i64 = row.get(11)?;
                let tags_json: String = row.get(12)?;
                let copy_timestamps_json: String = row.get(13)?;
                let workspace: Option<String> = row.get(14)?;
                let workspace_manual: i64 = row.get(15)?;
                let source_application: Option<String> = row.get(16)?;
                let ocr_text_enc: Option<Vec<u8>> = row.get(17)?;
                let title_enc: Option<Vec<u8>> = row.get(18)?;
                Ok((
                    id,
                    item_type,
                    content_enc,
                    html_enc,
                    rtf_enc,
                    files_enc,
                    image_path,
                    timestamp,
                    first_timestamp,
                    copy_count,
                    pinned,
                    favorited,
                    tags_json,
                    copy_timestamps_json,
                    workspace,
                    workspace_manual,
                    source_application,
                    ocr_text_enc,
                    title_enc,
                ))
            })
            .map_err(|e| format!("Failed to query items: {e}"))?;

        let mut items = Vec::new();
        for row_res in rows {
            let (
                id,
                item_type,
                content_enc,
                html_enc,
                rtf_enc,
                files_enc,
                image_path,
                timestamp,
                first_timestamp,
                copy_count,
                pinned,
                favorited,
                tags_json,
                copy_timestamps_json,
                workspace,
                workspace_manual,
                source_application,
                ocr_text_enc,
                title_enc,
            ) = match row_res {
                Ok(r) => r,
                Err(_) => continue,
            };

            let Ok(content) = self.cipher.decrypt_string(&content_enc) else {
                continue;
            };
            let html = html_enc.and_then(|b| self.cipher.decrypt_string(&b).ok());
            let rtf = rtf_enc.and_then(|b| self.cipher.decrypt_string(&b).ok());
            let ocr_text = ocr_text_enc
                .and_then(|b| self.cipher.decrypt_string(&b).ok())
                .filter(|s| !s.trim().is_empty());
            let title = title_enc
                .and_then(|b| self.cipher.decrypt_string(&b).ok())
                .filter(|s| !s.trim().is_empty());
            let files: Option<Vec<String>> = files_enc
                .and_then(|b| self.cipher.decrypt_string(&b).ok())
                .and_then(|s| serde_json::from_str(&s).ok());
            let tags: Vec<String> = serde_json::from_str(&tags_json).unwrap_or_default();
            let copy_timestamps: Vec<i64> =
                serde_json::from_str(&copy_timestamps_json).unwrap_or_else(|_| vec![timestamp]);

            items.push(ClipboardItem {
                id,
                title,
                content,
                has_html: html.as_ref().is_some_and(|h| !h.is_empty()),
                has_rtf: rtf.as_ref().is_some_and(|r| !r.is_empty()),
                html,
                rtf,
                item_type,
                timestamp,
                pinned: pinned != 0,
                favorited: favorited != 0,
                copy_count: copy_count.max(1),
                first_timestamp: if first_timestamp > 0 {
                    first_timestamp
                } else {
                    timestamp
                },
                copy_timestamps,
                workspace,
                workspace_manual: workspace_manual != 0,
                source_application,
                image_path,
                files,
                tags,
                ocr_text,
                content_truncated: false,
                content_length: 0,
                ocr_truncated: false,
                has_template: false,
                has_interactive_template: false,
            });
        }

        Ok(items)
    }

    pub fn upsert_item(&self, item: &ClipboardItem) -> Result<(), String> {
        upsert_conn(&self.conn, &self.cipher, item)
    }

    /// Persist only the rows that actually changed on a hot path, inside one
    /// transaction. This avoids re-encrypting and rewriting the whole `items`
    /// table (see `replace_all_items`) on every single clipboard copy.
    pub fn sync_changes(
        &mut self,
        upserts: &[&ClipboardItem],
        delete_ids: &[&str],
    ) -> Result<(), String> {
        if upserts.is_empty() && delete_ids.is_empty() {
            return Ok(());
        }
        let tx = self
            .conn
            .transaction()
            .map_err(|e| format!("Failed to begin sync transaction: {e}"))?;
        if !delete_ids.is_empty() {
            let mut stmt = tx
                .prepare("DELETE FROM items WHERE id = ?1")
                .map_err(|e| format!("Failed to prepare sync delete: {e}"))?;
            for id in delete_ids {
                // A failed delete (e.g. transient lock) must not silently leave a
                // stale row encrypted on disk: surface it, but keep the rest of the
                // incremental sync going rather than aborting the whole batch.
                if let Err(e) = stmt.execute(params![id]) {
                    log::warn!("sync_changes: failed to delete item {id}: {e}");
                }
            }
        }
        for item in upserts {
            upsert_conn(&tx, &self.cipher, item)?;
        }
        tx.commit()
            .map_err(|e| format!("Failed to commit sync_changes: {e}"))?;
        Ok(())
    }

    pub fn update_item_ocr(&self, id: &str, ocr_text: &str) -> Result<(), String> {
        let ocr_text_enc = if ocr_text.trim().is_empty() {
            None
        } else {
            Some(self.cipher.encrypt_string(ocr_text)?)
        };
        self.conn
            .execute(
                "UPDATE items SET ocr_text_enc = ?1 WHERE id = ?2",
                params![ocr_text_enc, id],
            )
            .map_err(|e| format!("Failed to update item OCR text: {e}"))?;
        Ok(())
    }

    pub fn replace_all_items(&mut self, items: &[ClipboardItem]) -> Result<(), String> {
        let tx = self
            .conn
            .transaction()
            .map_err(|e| format!("Failed to begin transaction: {e}"))?;
        tx.execute("DELETE FROM items", [])
            .map_err(|e| format!("Failed to clear items table: {e}"))?;

        {
            let mut stmt = tx
                .prepare(
                    "INSERT INTO items (
                        id, dedupe_hash, item_type, content_enc, html_enc, rtf_enc, files_enc, image_path,
                        timestamp, first_timestamp, copy_count, pinned, favorited,
                        tags_json, copy_timestamps_json, workspace, workspace_manual, source_application, ocr_text_enc, title_enc
                    ) VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8, ?9, ?10, ?11, ?12, ?13, ?14, ?15, ?16, ?17, ?18, ?19, ?20)",
                )
                .map_err(|e| format!("Failed to prepare batch insert: {e}"))?;

            for item in items {
                let dedupe_hash = compute_dedupe_hash(item);
                let content_enc = self.cipher.encrypt_string(&item.content)?;
                let html_enc = match &item.html {
                    Some(h) if !h.is_empty() => Some(self.cipher.encrypt_string(h)?),
                    _ => None,
                };
                let rtf_enc = match &item.rtf {
                    Some(r) if !r.is_empty() => Some(self.cipher.encrypt_string(r)?),
                    _ => None,
                };
                let files_enc = match &item.files {
                    Some(f) if !f.is_empty() => {
                        let json = serde_json::to_string(f).unwrap_or_default();
                        Some(self.cipher.encrypt_string(&json)?)
                    }
                    _ => None,
                };
                let ocr_text_enc = match &item.ocr_text {
                    Some(o) if !o.trim().is_empty() => Some(self.cipher.encrypt_string(o)?),
                    _ => None,
                };
                let title_enc = match &item.title {
                    Some(t) if !t.trim().is_empty() => Some(self.cipher.encrypt_string(t)?),
                    _ => None,
                };
                let tags_json =
                    serde_json::to_string(&item.tags).unwrap_or_else(|_| "[]".to_string());
                let copy_ts_json = serde_json::to_string(&item.copy_timestamps)
                    .unwrap_or_else(|_| "[]".to_string());

                stmt.execute(params![
                    item.id,
                    dedupe_hash,
                    item.item_type,
                    content_enc,
                    html_enc,
                    rtf_enc,
                    files_enc,
                    item.image_path,
                    item.timestamp,
                    item.first_timestamp,
                    item.copy_count,
                    if item.pinned { 1i64 } else { 0i64 },
                    if item.favorited { 1i64 } else { 0i64 },
                    tags_json,
                    copy_ts_json,
                    item.workspace,
                    if item.workspace_manual { 1i64 } else { 0i64 },
                    item.source_application,
                    ocr_text_enc,
                    title_enc,
                ])
                .map_err(|e| format!("Failed to insert item in transaction: {e}"))?;
            }
        }

        tx.commit()
            .map_err(|e| format!("Failed to commit replace_all_items: {e}"))?;
        Ok(())
    }

    pub fn delete_items_by_ids(&mut self, ids: &[String]) -> Result<(), String> {
        if ids.is_empty() {
            return Ok(());
        }
        let tx = self
            .conn
            .transaction()
            .map_err(|e| format!("Failed to begin delete transaction: {e}"))?;
        {
            let mut stmt = tx
                .prepare("DELETE FROM items WHERE id = ?1")
                .map_err(|e| format!("Failed to prepare delete: {e}"))?;
            for id in ids {
                if let Err(e) = stmt.execute(params![id]) {
                    log::warn!("delete_items_by_ids: failed to delete item {id}: {e}");
                }
            }
        }
        tx.commit()
            .map_err(|e| format!("Failed to commit delete transaction: {e}"))?;
        Ok(())
    }

    pub fn load_settings(&self) -> Settings {
        let blob: Option<Vec<u8>> = self
            .conn
            .query_row(
                "SELECT value_enc FROM settings WHERE key = 'app_settings'",
                [],
                |row| row.get(0),
            )
            .optional()
            .ok()
            .flatten();

        let Some(enc) = blob else {
            return Settings::default();
        };
        let Ok(json_str) = self.cipher.decrypt_string(&enc) else {
            return Settings::default();
        };
        serde_json::from_str::<Settings>(&json_str)
            .map(Settings::sanitize)
            .unwrap_or_default()
    }

    pub fn save_settings(&self, settings: &Settings) -> Result<(), String> {
        let json = serde_json::to_string(settings)
            .map_err(|e| format!("Failed to serialize settings: {e}"))?;
        let enc = self.cipher.encrypt_string(&json)?;
        self.conn
            .execute(
                "INSERT INTO settings (key, value_enc) VALUES ('app_settings', ?1)
                 ON CONFLICT(key) DO UPDATE SET value_enc = excluded.value_enc",
                params![enc],
            )
            .map_err(|e| format!("Failed to save settings: {e}"))?;
        Ok(())
    }

    pub fn get_meta(&self, key: &str) -> Option<String> {
        self.conn
            .query_row(
                "SELECT value FROM meta WHERE key = ?1",
                params![key],
                |row| row.get(0),
            )
            .optional()
            .ok()
            .flatten()
    }

    pub fn set_meta(&self, key: &str, value: &str) -> Result<(), String> {
        self.conn
            .execute(
                "INSERT INTO meta (key, value) VALUES (?1, ?2)
                 ON CONFLICT(key) DO UPDATE SET value = excluded.value",
                params![key, value],
            )
            .map_err(|e| format!("Failed to set meta {key}: {e}"))?;
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn sqlite_wal_encrypted_roundtrip() {
        let dir = std::env::temp_dir().join(format!("cm-db-test-{}", uuid::Uuid::new_v4()));
        std::fs::create_dir_all(&dir).unwrap();
        let db_path = dir.join("clipmaster.db");
        let cipher = AppCipher::from_raw_key([0x55u8; 32]);

        let db = Database::open(&db_path, cipher.clone()).unwrap();
        let item = ClipboardItem {
            id: "id-1".to_string(),
            title: Some("Invoice note".to_string()),
            content: "secret clipboard text 123".to_string(),
            html: Some("<b>secret</b>".to_string()),
            rtf: None,
            has_html: true,
            has_rtf: false,
            item_type: "text".to_string(),
            timestamp: 1700000000000,
            pinned: true,
            favorited: false,
            copy_count: 3,
            first_timestamp: 1699999999000,
            copy_timestamps: vec![1700000000000],
            workspace: Some("VS Code".to_string()),
            workspace_manual: false,
            source_application: Some("Code".to_string()),
            image_path: None,
            files: None,
            tags: vec!["dev".to_string()],
            ocr_text: Some("OCR secret invoice 9988".to_string()),
            content_truncated: false,
            content_length: 0,
            ocr_truncated: false,
            has_template: false,
            has_interactive_template: false,
        };
        db.upsert_item(&item).unwrap();

        let loaded = db.load_all_items().unwrap();
        assert_eq!(loaded.len(), 1);
        assert_eq!(loaded[0].title.as_deref(), Some("Invoice note"));
        assert_eq!(loaded[0].content, "secret clipboard text 123");
        assert_eq!(loaded[0].tags, vec!["dev"]);
        assert_eq!(
            loaded[0].ocr_text.as_deref(),
            Some("OCR secret invoice 9988")
        );
        assert!(loaded[0].pinned);

        db.update_item_ocr("id-1", "updated OCR text 777").unwrap();
        let reloaded = db.load_all_items().unwrap();
        assert_eq!(
            reloaded[0].ocr_text.as_deref(),
            Some("updated OCR text 777")
        );

        // Verify plaintext does not appear raw inside SQLite database file
        drop(db);
        let raw_db = std::fs::read(&db_path).unwrap();
        assert!(!raw_db
            .windows(b"secret clipboard text 123".len())
            .any(|w| w == b"secret clipboard text 123"));
        assert!(!raw_db
            .windows(b"updated OCR text 777".len())
            .any(|w| w == b"updated OCR text 777"));
        assert!(!raw_db
            .windows(b"Invoice note".len())
            .any(|w| w == b"Invoice note"));

        let mut db2 = Database::open(&db_path, cipher).unwrap();
        let settings = Settings {
            theme: "ocean".to_string(),
            ..Settings::default()
        };
        db2.save_settings(&settings).unwrap();
        assert_eq!(db2.load_settings().theme, "ocean");
        db2.delete_items_by_ids(&["id-1".to_string()]).unwrap();
        assert!(db2.load_all_items().unwrap().is_empty());

        drop(db2);
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn sync_changes_upserts_and_deletes_incrementally() {
        let dir = std::env::temp_dir().join(format!("cm-sync-test-{}", uuid::Uuid::new_v4()));
        std::fs::create_dir_all(&dir).unwrap();
        let db_path = dir.join("clipmaster.db");
        let cipher = AppCipher::from_raw_key([0x33u8; 32]);
        let mut db = Database::open(&db_path, cipher).unwrap();

        let make = |id: &str, content: &str, ts: i64| ClipboardItem {
            id: id.to_string(),
            title: None,
            content: content.to_string(),
            html: None,
            rtf: None,
            has_html: false,
            has_rtf: false,
            item_type: "text".to_string(),
            timestamp: ts,
            pinned: false,
            favorited: false,
            copy_count: 1,
            first_timestamp: ts,
            copy_timestamps: vec![ts],
            workspace: None,
            workspace_manual: false,
            source_application: None,
            image_path: None,
            files: None,
            tags: Vec::new(),
            ocr_text: None,
            content_truncated: false,
            content_length: 0,
            ocr_truncated: false,
            has_template: false,
            has_interactive_template: false,
        };

        let a = make("a", "alpha", 1000);
        let b = make("b", "bravo", 2000);
        db.sync_changes(&[&a, &b], &[]).unwrap();
        assert_eq!(db.load_all_items().unwrap().len(), 2);

        // Update only `a` and drop `b` in a single incremental sync.
        let a2 = make("a", "alpha-updated", 3000);
        db.sync_changes(&[&a2], &["b"]).unwrap();
        let loaded = db.load_all_items().unwrap();
        assert_eq!(loaded.len(), 1);
        assert_eq!(loaded[0].id, "a");
        assert_eq!(loaded[0].content, "alpha-updated");

        // Delete-only sync (the startup retention purge) must drop rows without
        // touching the rest of the table.
        let c = make("c", "charlie", 4000);
        db.sync_changes(&[&c], &[]).unwrap();
        assert_eq!(db.load_all_items().unwrap().len(), 2);
        db.sync_changes(&[], &["a"]).unwrap();
        let remaining = db.load_all_items().unwrap();
        assert_eq!(remaining.len(), 1);
        assert_eq!(remaining[0].id, "c");

        drop(db);
        let _ = std::fs::remove_dir_all(&dir);
    }

    // Exercises the graceful (non-panicking) delete paths: a delete of ids that do
    // not exist must be a logged no-op that leaves real rows untouched, both for
    // the explicit `delete_items_by_ids` path and the incremental `sync_changes`
    // hot path.
    #[test]
    fn delete_and_sync_of_missing_ids_are_graceful() {
        let dir = std::env::temp_dir().join(format!("cm-graceful-test-{}", uuid::Uuid::new_v4()));
        std::fs::create_dir_all(&dir).unwrap();
        let db_path = dir.join("clipmaster.db");
        let cipher = AppCipher::from_raw_key([0x77u8; 32]);
        let mut db = Database::open(&db_path, cipher).unwrap();

        let make = |id: &str, ts: i64| ClipboardItem {
            id: id.to_string(),
            title: None,
            content: format!("content-{id}"),
            html: None,
            rtf: None,
            has_html: false,
            has_rtf: false,
            item_type: "text".to_string(),
            timestamp: ts,
            pinned: false,
            favorited: false,
            copy_count: 1,
            first_timestamp: ts,
            copy_timestamps: vec![ts],
            workspace: None,
            workspace_manual: false,
            source_application: None,
            image_path: None,
            files: None,
            tags: Vec::new(),
            ocr_text: None,
            content_truncated: false,
            content_length: 0,
            ocr_truncated: false,
            has_template: false,
            has_interactive_template: false,
        };

        db.upsert_item(&make("keep", 1000)).unwrap();

        db.delete_items_by_ids(&["missing".to_string()]).unwrap();
        assert_eq!(db.load_all_items().unwrap().len(), 1);

        let added = make("added", 2000);
        db.sync_changes(&[&added], &["missing"]).unwrap();
        assert_eq!(db.load_all_items().unwrap().len(), 2);

        drop(db);
        let _ = std::fs::remove_dir_all(&dir);
    }
}
