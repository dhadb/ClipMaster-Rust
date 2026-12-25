use crate::models::{ClipboardItem, Settings};
use crate::storage::crypto::AppCipher;
use crate::storage::vault_crypto::{VaultCipher, VAULT_MAGIC};
use rusqlite::{params, Connection, OptionalExtension};
use sha2::{Digest, Sha256};
use std::path::{Path, PathBuf};

const LAZY_RICH_BLOB_THRESHOLD: usize = 4096;

enum ItemCipher<'a> {
    App(&'a AppCipher),
    Vault(&'a VaultCipher),
}

impl<'a> ItemCipher<'a> {
    fn encrypt_string(&self, s: &str) -> Result<Vec<u8>, String> {
        match self {
            ItemCipher::App(c) => c.encrypt_string(s),
            ItemCipher::Vault(c) => c.encrypt_string(s),
        }
    }

    fn decrypt_bytes_auto(
        blob: &[u8],
        app_cipher: &AppCipher,
        vault_cipher: Option<&VaultCipher>,
    ) -> Result<String, String> {
        if blob.len() >= VAULT_MAGIC.len() && &blob[..VAULT_MAGIC.len()] == VAULT_MAGIC {
            let vc = vault_cipher.ok_or_else(|| "Vault cipher is locked".to_string())?;
            vc.decrypt_string(blob)
        } else {
            app_cipher.decrypt_string(blob)
        }
    }
}

pub struct Database {
    conn: Connection,
    db_path: PathBuf,
    cipher: AppCipher,
}

pub fn compute_dedupe_hash(item: &ClipboardItem) -> String {
    if item.rich_lazy {
        if let Some(ref cached) = item.cached_dedupe_hash {
            if !cached.is_empty() {
                return cached.clone();
            }
        }
    }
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
fn has_vault_wrap_conn(conn: &Connection) -> bool {
    conn.query_row(
        "SELECT value FROM meta WHERE key = 'vault_dek_pin_wrap'",
        [],
        |r| r.get::<_, String>(0),
    )
    .optional()
    .ok()
    .flatten()
    .is_some_and(|s| !s.is_empty())
}

fn upsert_conn(
    conn: &Connection,
    app_cipher: &AppCipher,
    vault_cipher: Option<&VaultCipher>,
    item: &ClipboardItem,
) -> Result<(), String> {
    upsert_conn_mode(conn, app_cipher, vault_cipher, item, false)
}

fn upsert_conn_mode(
    conn: &Connection,
    app_cipher: &AppCipher,
    vault_cipher: Option<&VaultCipher>,
    item: &ClipboardItem,
    allow_app_cipher_for_vault: bool,
) -> Result<(), String> {
    let cipher = if item.vault {
        match vault_cipher {
            Some(vc) => ItemCipher::Vault(vc),
            None if allow_app_cipher_for_vault || !has_vault_wrap_conn(conn) => {
                ItemCipher::App(app_cipher)
            }
            None => return Err("Vault cipher is locked; refusing to write Vault item".to_string()),
        }
    } else {
        ItemCipher::App(app_cipher)
    };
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
    let trigger_keyword_enc = match &item.trigger_keyword {
        Some(k) if !k.trim().is_empty() => Some(cipher.encrypt_string(k)?),
        _ => None,
    };
    let source_url_enc = match &item.source_url {
        Some(u) if !u.trim().is_empty() => Some(cipher.encrypt_string(u)?),
        _ => None,
    };
    let source_window_title_enc = match &item.source_window_title {
        Some(w) if !w.trim().is_empty() => Some(cipher.encrypt_string(w)?),
        _ => None,
    };
    let tags_json = serde_json::to_string(&item.tags).unwrap_or_else(|_| "[]".to_string());
    let copy_ts_json =
        serde_json::to_string(&item.copy_timestamps).unwrap_or_else(|_| "[]".to_string());

    let sql = if item.rich_lazy {
        "INSERT INTO items (
            id, dedupe_hash, item_type, content_enc, html_enc, rtf_enc, files_enc, image_path,
            timestamp, first_timestamp, copy_count, pinned, favorited,
            tags_json, copy_timestamps_json, workspace, workspace_manual, source_application,
            ocr_text_enc, title_enc, trigger_keyword_enc, vault, source_url_enc, source_window_title_enc
        ) VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8, ?9, ?10, ?11, ?12, ?13, ?14, ?15, ?16, ?17, ?18, ?19, ?20, ?21, ?22, ?23, ?24)
        ON CONFLICT(id) DO UPDATE SET
            dedupe_hash = excluded.dedupe_hash,
            item_type = excluded.item_type,
            content_enc = excluded.content_enc,
            html_enc = COALESCE(excluded.html_enc, items.html_enc),
            rtf_enc = COALESCE(excluded.rtf_enc, items.rtf_enc),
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
            title_enc = excluded.title_enc,
            trigger_keyword_enc = excluded.trigger_keyword_enc,
            vault = excluded.vault,
            source_url_enc = excluded.source_url_enc,
            source_window_title_enc = excluded.source_window_title_enc"
    } else {
        "INSERT INTO items (
            id, dedupe_hash, item_type, content_enc, html_enc, rtf_enc, files_enc, image_path,
            timestamp, first_timestamp, copy_count, pinned, favorited,
            tags_json, copy_timestamps_json, workspace, workspace_manual, source_application,
            ocr_text_enc, title_enc, trigger_keyword_enc, vault, source_url_enc, source_window_title_enc
        ) VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8, ?9, ?10, ?11, ?12, ?13, ?14, ?15, ?16, ?17, ?18, ?19, ?20, ?21, ?22, ?23, ?24)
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
            title_enc = excluded.title_enc,
            trigger_keyword_enc = excluded.trigger_keyword_enc,
            vault = excluded.vault,
            source_url_enc = excluded.source_url_enc,
            source_window_title_enc = excluded.source_window_title_enc"
    };

    conn.execute(
        sql,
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
            trigger_keyword_enc,
            if item.vault { 1i64 } else { 0i64 },
            source_url_enc,
            source_window_title_enc,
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
        if !existing_cols.iter().any(|c| c == "trigger_keyword_enc") {
            conn.execute("ALTER TABLE items ADD COLUMN trigger_keyword_enc BLOB", [])
                .map_err(|e| {
                    format!("Failed to migrate items table with trigger_keyword_enc: {e}")
                })?;
        }
        if !existing_cols.iter().any(|c| c == "vault") {
            conn.execute(
                "ALTER TABLE items ADD COLUMN vault INTEGER NOT NULL DEFAULT 0",
                [],
            )
            .map_err(|e| format!("Failed to migrate items table with vault: {e}"))?;
        }
        if !existing_cols.iter().any(|c| c == "source_url_enc") {
            conn.execute("ALTER TABLE items ADD COLUMN source_url_enc BLOB", [])
                .map_err(|e| format!("Failed to migrate items table with source_url_enc: {e}"))?;
        }
        if !existing_cols.iter().any(|c| c == "source_window_title_enc") {
            conn.execute(
                "ALTER TABLE items ADD COLUMN source_window_title_enc BLOB",
                [],
            )
            .map_err(|e| {
                format!("Failed to migrate items table with source_window_title_enc: {e}")
            })?;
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

    fn query_items_where(
        &self,
        where_clause: &str,
        vault_cipher: Option<&VaultCipher>,
    ) -> Result<Vec<ClipboardItem>, String> {
        let sql = format!(
            "SELECT id, dedupe_hash, item_type, content_enc,
                    CASE WHEN COALESCE(length(html_enc), 0) + COALESCE(length(rtf_enc), 0) <= {LAZY_RICH_BLOB_THRESHOLD} THEN html_enc ELSE NULL END,
                    CASE WHEN COALESCE(length(html_enc), 0) + COALESCE(length(rtf_enc), 0) <= {LAZY_RICH_BLOB_THRESHOLD} THEN rtf_enc ELSE NULL END,
                    CASE WHEN html_enc IS NOT NULL THEN 1 ELSE 0 END,
                    CASE WHEN rtf_enc IS NOT NULL THEN 1 ELSE 0 END,
                    COALESCE(length(html_enc), 0) + COALESCE(length(rtf_enc), 0),
                    files_enc, image_path, timestamp, first_timestamp, copy_count, pinned, favorited,
                    tags_json, copy_timestamps_json, workspace, workspace_manual, source_application,
                    ocr_text_enc, title_enc, trigger_keyword_enc, vault, source_url_enc, source_window_title_enc
             FROM items
             {where_clause}
             ORDER BY timestamp DESC"
        );
        let mut stmt = self
            .conn
            .prepare(&sql)
            .map_err(|e| format!("Failed to prepare load items query: {e}"))?;

        let mut rows = stmt
            .query([])
            .map_err(|e| format!("Failed to query items: {e}"))?;

        let mut items = Vec::new();
        while let Ok(Some(row)) = rows.next() {
            let Ok(id) = row.get::<_, String>(0) else {
                continue;
            };
            let dedupe_hash: String = row.get(1).unwrap_or_default();
            let item_type: String = row.get(2).unwrap_or_else(|_| "text".to_string());
            let Ok(content_enc) = row.get::<_, Vec<u8>>(3) else {
                continue;
            };
            let html_enc: Option<Vec<u8>> = row.get(4).ok().flatten();
            let rtf_enc: Option<Vec<u8>> = row.get(5).ok().flatten();
            let db_has_html = row.get::<_, i64>(6).unwrap_or(0) != 0;
            let db_has_rtf = row.get::<_, i64>(7).unwrap_or(0) != 0;
            let rich_len = row.get::<_, i64>(8).unwrap_or(0).max(0) as usize;
            let files_enc: Option<Vec<u8>> = row.get(9).ok().flatten();
            let image_path: Option<String> = row.get(10).ok().flatten();
            let timestamp: i64 = row.get(11).unwrap_or(0);
            let first_timestamp: i64 = row.get(12).unwrap_or(timestamp);
            let copy_count: i64 = row.get(13).unwrap_or(1);
            let pinned: i64 = row.get(14).unwrap_or(0);
            let favorited: i64 = row.get(15).unwrap_or(0);
            let tags_json: String = row.get(16).unwrap_or_else(|_| "[]".to_string());
            let copy_timestamps_json: String = row.get(17).unwrap_or_else(|_| "[]".to_string());
            let workspace: Option<String> = row.get(18).ok().flatten();
            let workspace_manual: i64 = row.get(19).unwrap_or(0);
            let source_application: Option<String> = row.get(20).ok().flatten();
            let ocr_text_enc: Option<Vec<u8>> = row.get(21).ok().flatten();
            let title_enc: Option<Vec<u8>> = row.get(22).ok().flatten();
            let trigger_keyword_enc: Option<Vec<u8>> = row.get(23).ok().flatten();
            let vault: i64 = row.get(24).unwrap_or(0);
            let source_url_enc: Option<Vec<u8>> = row.get(25).ok().flatten();
            let source_window_title_enc: Option<Vec<u8>> = row.get(26).ok().flatten();

            let Ok(content) =
                ItemCipher::decrypt_bytes_auto(&content_enc, &self.cipher, vault_cipher)
            else {
                continue;
            };
            let rich_lazy = rich_len > LAZY_RICH_BLOB_THRESHOLD && (db_has_html || db_has_rtf);
            let html = if rich_lazy {
                None
            } else {
                html_enc.and_then(|b| {
                    ItemCipher::decrypt_bytes_auto(&b, &self.cipher, vault_cipher).ok()
                })
            };
            let rtf = if rich_lazy {
                None
            } else {
                rtf_enc.and_then(|b| {
                    ItemCipher::decrypt_bytes_auto(&b, &self.cipher, vault_cipher).ok()
                })
            };
            let ocr_text = ocr_text_enc
                .and_then(|b| ItemCipher::decrypt_bytes_auto(&b, &self.cipher, vault_cipher).ok())
                .filter(|s| !s.trim().is_empty());
            let title = title_enc
                .and_then(|b| ItemCipher::decrypt_bytes_auto(&b, &self.cipher, vault_cipher).ok())
                .filter(|s| !s.trim().is_empty());
            let trigger_keyword = trigger_keyword_enc
                .and_then(|b| ItemCipher::decrypt_bytes_auto(&b, &self.cipher, vault_cipher).ok())
                .and_then(|s| crate::models::normalize_trigger_keyword(Some(&s)));
            let source_url = source_url_enc
                .and_then(|b| ItemCipher::decrypt_bytes_auto(&b, &self.cipher, vault_cipher).ok())
                .filter(|s| !s.trim().is_empty());
            let source_window_title = source_window_title_enc
                .and_then(|b| ItemCipher::decrypt_bytes_auto(&b, &self.cipher, vault_cipher).ok())
                .filter(|s| !s.trim().is_empty());
            let files: Option<Vec<String>> = files_enc
                .and_then(|b| ItemCipher::decrypt_bytes_auto(&b, &self.cipher, vault_cipher).ok())
                .and_then(|s| serde_json::from_str(&s).ok());
            let tags: Vec<String> = serde_json::from_str(&tags_json).unwrap_or_default();
            let copy_timestamps: Vec<i64> =
                serde_json::from_str(&copy_timestamps_json).unwrap_or_else(|_| vec![timestamp]);

            items.push(ClipboardItem {
                id,
                title,
                trigger_keyword,
                content,
                has_html: db_has_html || html.as_ref().is_some_and(|h| !h.is_empty()),
                has_rtf: db_has_rtf || rtf.as_ref().is_some_and(|r| !r.is_empty()),
                html,
                rtf,
                item_type,
                timestamp,
                pinned: pinned != 0,
                favorited: favorited != 0,
                vault: vault != 0,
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
                source_url,
                source_window_title,
                image_path,
                files,
                tags,
                ocr_text,
                content_truncated: false,
                content_length: 0,
                ocr_truncated: false,
                has_template: false,
                has_interactive_template: false,
                rich_lazy,
                cached_dedupe_hash: rich_lazy.then_some(dedupe_hash),
            });
        }

        Ok(items)
    }

    pub fn load_all_items(&self) -> Result<Vec<ClipboardItem>, String> {
        self.query_items_where("", None)
    }

    pub fn load_all_items_with_vault(
        &self,
        vault_cipher: Option<&VaultCipher>,
    ) -> Result<Vec<ClipboardItem>, String> {
        self.query_items_where("", vault_cipher)
    }

    pub fn load_public_items(&self) -> Result<Vec<ClipboardItem>, String> {
        self.query_items_where("WHERE vault = 0", None)
    }

    pub fn load_vault_items(
        &self,
        vault_cipher: Option<&VaultCipher>,
    ) -> Result<Vec<ClipboardItem>, String> {
        self.query_items_where("WHERE vault = 1", vault_cipher)
    }

    pub fn set_meta_pair_tx(
        &mut self,
        k1: &str,
        v1: &str,
        k2: &str,
        v2: &str,
    ) -> Result<(), String> {
        let tx = self
            .conn
            .transaction()
            .map_err(|e| format!("Failed to begin meta tx: {e}"))?;
        tx.execute(
            "INSERT INTO meta(key, value) VALUES (?1, ?2)
             ON CONFLICT(key) DO UPDATE SET value = excluded.value",
            params![k1, v1],
        )
        .map_err(|e| format!("Failed to write meta {k1}: {e}"))?;
        tx.execute(
            "INSERT INTO meta(key, value) VALUES (?1, ?2)
             ON CONFLICT(key) DO UPDATE SET value = excluded.value",
            params![k2, v2],
        )
        .map_err(|e| format!("Failed to write meta {k2}: {e}"))?;
        tx.commit()
            .map_err(|e| format!("Failed to commit meta tx: {e}"))?;
        Ok(())
    }

    pub fn load_item_rich_fields_strict(
        &self,
        id: &str,
        vault_cipher: Option<&VaultCipher>,
    ) -> Result<(Option<String>, Option<String>), String> {
        type RichRow = (Option<Vec<u8>>, Option<Vec<u8>>);
        let row: Option<RichRow> = self
            .conn
            .query_row(
                "SELECT html_enc, rtf_enc FROM items WHERE id = ?1",
                params![id],
                |r| Ok((r.get(0)?, r.get(1)?)),
            )
            .optional()
            .map_err(|e| format!("Failed to load rich fields: {e}"))?;
        let Some((html_enc, rtf_enc)) = row else {
            return Ok((None, None));
        };
        let html = match html_enc {
            Some(b) => Some(ItemCipher::decrypt_bytes_auto(
                &b,
                &self.cipher,
                vault_cipher,
            )?),
            None => None,
        };
        let rtf = match rtf_enc {
            Some(b) => Some(ItemCipher::decrypt_bytes_auto(
                &b,
                &self.cipher,
                vault_cipher,
            )?),
            None => None,
        };
        Ok((html, rtf))
    }

    pub fn load_item_rich_fields(
        &self,
        id: &str,
        vault_cipher: Option<&VaultCipher>,
    ) -> Result<(Option<String>, Option<String>), String> {
        self.load_item_rich_fields_strict(id, vault_cipher)
    }

    /// Re-encrypt all legacy `CMRS1` Vault rows in SQLite into `CMVT1` using `vault_cipher`.
    pub fn migrate_vault_rows_to_cmvt1(
        &mut self,
        vault_cipher: &VaultCipher,
    ) -> Result<usize, String> {
        let rows = self.load_vault_items(Some(vault_cipher))?;
        let mut hydrated = Vec::with_capacity(rows.len());
        for mut item in rows {
            if item.rich_lazy {
                let (h, r) = self.load_item_rich_fields_strict(&item.id, Some(vault_cipher))?;
                item.html = h;
                item.rtf = r;
                item.rich_lazy = false;
            }
            hydrated.push(item);
        }
        let tx = self
            .conn
            .transaction()
            .map_err(|e| format!("Failed to start vault migration tx: {e}"))?;
        let count = hydrated.len();
        for item in &hydrated {
            upsert_conn_mode(&tx, &self.cipher, Some(vault_cipher), item, false)?;
        }
        tx.commit()
            .map_err(|e| format!("Failed to commit vault migration tx: {e}"))?;
        Ok(count)
    }

    /// Re-encrypt `CMVT1` Vault rows back to `CMRS1` when disabling App Lock while unlocked.
    pub fn migrate_vault_rows_to_cmrs1(
        &mut self,
        vault_cipher: &VaultCipher,
    ) -> Result<usize, String> {
        let rows = self.load_vault_items(Some(vault_cipher))?;
        let mut hydrated = Vec::with_capacity(rows.len());
        for mut item in rows {
            if item.rich_lazy {
                let (h, r) = self.load_item_rich_fields_strict(&item.id, Some(vault_cipher))?;
                item.html = h;
                item.rtf = r;
                item.rich_lazy = false;
            }
            hydrated.push(item);
        }
        let tx = self
            .conn
            .transaction()
            .map_err(|e| format!("Failed to start vault downgrade tx: {e}"))?;
        let count = hydrated.len();
        for item in &hydrated {
            upsert_conn_mode(&tx, &self.cipher, None, item, true)?;
        }
        tx.commit()
            .map_err(|e| format!("Failed to commit vault downgrade tx: {e}"))?;
        Ok(count)
    }

    pub fn upsert_item(&self, item: &ClipboardItem) -> Result<(), String> {
        upsert_conn(&self.conn, &self.cipher, None, item)
    }

    pub fn sync_changes(
        &mut self,
        upserts: &[&ClipboardItem],
        delete_ids: &[&str],
    ) -> Result<(), String> {
        self.sync_changes_with_vault(upserts, delete_ids, None)
    }

    /// Persist only the rows that actually changed on a hot path, inside one
    /// transaction. This avoids re-encrypting and rewriting the whole `items`
    /// table (see `replace_all_items`) on every single clipboard copy.
    pub fn sync_changes_with_vault(
        &mut self,
        upserts: &[&ClipboardItem],
        delete_ids: &[&str],
        vault_cipher: Option<&VaultCipher>,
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
                if let Err(e) = stmt.execute(params![id]) {
                    log::warn!("sync_changes: failed to delete item {id}: {e}");
                }
            }
        }
        for item in upserts {
            upsert_conn(&tx, &self.cipher, vault_cipher, item)?;
        }
        tx.commit()
            .map_err(|e| format!("Failed to commit sync_changes: {e}"))?;
        Ok(())
    }

    pub fn update_item_ocr_with_vault(
        &self,
        id: &str,
        ocr_text: &str,
        is_vault: bool,
        vault_cipher: Option<&VaultCipher>,
    ) -> Result<(), String> {
        let cipher = if is_vault {
            match vault_cipher {
                Some(vc) => ItemCipher::Vault(vc),
                None if !has_vault_wrap_conn(&self.conn) => ItemCipher::App(&self.cipher),
                None => {
                    return Err("Vault cipher is locked; refusing to update Vault OCR".to_string())
                }
            }
        } else {
            ItemCipher::App(&self.cipher)
        };
        let ocr_text_enc = if ocr_text.trim().is_empty() {
            None
        } else {
            Some(cipher.encrypt_string(ocr_text)?)
        };
        self.conn
            .execute(
                "UPDATE items SET ocr_text_enc = ?1 WHERE id = ?2",
                params![ocr_text_enc, id],
            )
            .map_err(|e| format!("Failed to update item OCR text: {e}"))?;
        Ok(())
    }

    pub fn update_item_ocr(&self, id: &str, ocr_text: &str) -> Result<(), String> {
        self.update_item_ocr_with_vault(id, ocr_text, false, None)
    }

    pub fn replace_all_items(&mut self, items: &[ClipboardItem]) -> Result<(), String> {
        self.replace_all_items_with_vault(items, None, true)
    }

    /// Replace items inside one transaction. When `include_vault` is `false`
    /// (because the Vault is currently locked with its independent key), rows
    /// with `vault = 1` are left completely untouched on disk.
    pub fn replace_all_items_with_vault(
        &mut self,
        items: &[ClipboardItem],
        vault_cipher: Option<&VaultCipher>,
        include_vault: bool,
    ) -> Result<(), String> {
        let tx = self
            .conn
            .transaction()
            .map_err(|e| format!("Failed to begin transaction: {e}"))?;
        // Preserve raw encrypted rich blobs for any lazy-loaded items BEFORE deleting rows.
        type RawRich = (Option<Vec<u8>>, Option<Vec<u8>>);
        let mut preserved_rich: std::collections::HashMap<String, RawRich> =
            std::collections::HashMap::new();
        for item in items {
            if (!include_vault && item.vault) || !item.rich_lazy {
                continue;
            }
            if item.html.is_some() && item.rtf.is_some() {
                continue;
            }
            if let Ok(Some(pair)) = tx
                .query_row(
                    "SELECT html_enc, rtf_enc FROM items WHERE id = ?1",
                    params![item.id],
                    |r| Ok((r.get(0)?, r.get(1)?)),
                )
                .optional()
            {
                preserved_rich.insert(item.id.clone(), pair);
            }
        }
        if include_vault {
            tx.execute("DELETE FROM items", [])
                .map_err(|e| format!("Failed to clear items table: {e}"))?;
        } else {
            tx.execute("DELETE FROM items WHERE vault = 0", [])
                .map_err(|e| format!("Failed to clear public items: {e}"))?;
        }

        for item in items {
            if !include_vault && item.vault {
                continue;
            }
            upsert_conn(&tx, &self.cipher, vault_cipher, item)?;
            if let Some((old_html, old_rtf)) = preserved_rich.get(&item.id) {
                tx.execute(
                    "UPDATE items SET
                        html_enc = COALESCE(html_enc, ?1),
                        rtf_enc = COALESCE(rtf_enc, ?2)
                     WHERE id = ?3",
                    params![old_html, old_rtf, item.id],
                )
                .map_err(|e| format!("Failed to restore lazy rich blobs: {e}"))?;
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

    pub fn delete_meta(&self, key: &str) -> Result<(), String> {
        self.conn
            .execute("DELETE FROM meta WHERE key = ?1", params![key])
            .map_err(|e| format!("Failed to delete meta {key}: {e}"))?;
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
            trigger_keyword: None,
            vault: false,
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
            source_url: Some("https://example.com/doc".to_string()),
            source_window_title: Some("Doc - Chrome".to_string()),
            image_path: None,
            files: None,
            tags: vec!["dev".to_string()],
            ocr_text: Some("OCR secret invoice 9988".to_string()),
            content_truncated: false,
            content_length: 0,
            ocr_truncated: false,
            has_template: false,
            has_interactive_template: false,
            rich_lazy: false,
            cached_dedupe_hash: None,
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
            trigger_keyword: None,
            vault: false,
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
            source_url: None,
            source_window_title: None,
            image_path: None,
            files: None,
            tags: Vec::new(),
            ocr_text: None,
            content_truncated: false,
            content_length: 0,
            ocr_truncated: false,
            has_template: false,
            has_interactive_template: false,
            rich_lazy: false,
            cached_dedupe_hash: None,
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
            trigger_keyword: None,
            vault: false,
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
            source_url: None,
            source_window_title: None,
            image_path: None,
            files: None,
            tags: Vec::new(),
            ocr_text: None,
            content_truncated: false,
            content_length: 0,
            ocr_truncated: false,
            has_template: false,
            has_interactive_template: false,
            rich_lazy: false,
            cached_dedupe_hash: None,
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

    #[test]
    fn lazy_rich_fields_survive_metadata_update_and_vault_cmvt1_isolation() {
        let dir = std::env::temp_dir().join(format!("cm-lazy-vt-test-{}", uuid::Uuid::new_v4()));
        std::fs::create_dir_all(&dir).unwrap();
        let db_path = dir.join("clipmaster.db");
        let app_cipher = AppCipher::from_raw_key([0x21u8; 32]);
        let vault_cipher =
            VaultCipher::from_dek(crate::storage::vault_crypto::generate_vault_dek());

        let mut db = Database::open(&db_path, app_cipher.clone()).unwrap();
        let big_html = format!("<p>{}</p>", "A".repeat(8192));
        let public_item = ClipboardItem {
            id: "pub-rich".to_string(),
            content: "rich text".to_string(),
            html: Some(big_html.clone()),
            has_html: true,
            item_type: "text".to_string(),
            timestamp: 1000,
            first_timestamp: 1000,
            copy_count: 1,
            copy_timestamps: vec![1000],
            ..ClipboardItem::default()
        };
        let vault_item = ClipboardItem {
            id: "vault-1".to_string(),
            content: "vault-secret-payload".to_string(),
            item_type: "text".to_string(),
            timestamp: 2000,
            first_timestamp: 2000,
            copy_count: 1,
            copy_timestamps: vec![2000],
            vault: true,
            ..ClipboardItem::default()
        };
        db.sync_changes_with_vault(&[&public_item, &vault_item], &[], Some(&vault_cipher))
            .unwrap();

        // Public load marks large html as lazy and omits vault row.
        let mut loaded = db.load_public_items().unwrap();
        assert_eq!(loaded.len(), 1);
        assert!(loaded[0].rich_lazy);
        assert!(loaded[0].has_html);
        assert!(loaded[0].html.is_none());
        let orig_hash = compute_dedupe_hash(&loaded[0]);

        // Pinning/updating metadata while rich_lazy=true preserves large html_enc & hash.
        loaded[0].pinned = true;
        db.sync_changes_with_vault(&[&loaded[0]], &[], None)
            .unwrap();
        let (h, _) = db.load_item_rich_fields("pub-rich", None).unwrap();
        assert_eq!(h.as_deref(), Some(big_html.as_str()));
        let reloaded_pub = db.load_public_items().unwrap();
        assert!(reloaded_pub[0].pinned);
        assert_eq!(compute_dedupe_hash(&reloaded_pub[0]), orig_hash);

        // Vault row cannot be read without VaultCipher, succeeds with it.
        assert!(db.load_vault_items(None).unwrap().is_empty());
        let vault_loaded = db.load_vault_items(Some(&vault_cipher)).unwrap();
        assert_eq!(vault_loaded.len(), 1);
        assert_eq!(vault_loaded[0].content, "vault-secret-payload");

        // Full-table replace of public items must preserve lazy rich HTML/RTF blobs.
        db.replace_all_items_with_vault(&reloaded_pub, None, false)
            .unwrap();
        let (h_after_replace, _) = db.load_item_rich_fields("pub-rich", None).unwrap();
        assert_eq!(h_after_replace.as_deref(), Some(big_html.as_str()));

        // Replacing public items with include_vault=false keeps vault rows untouched.
        db.replace_all_items_with_vault(&[], None, false).unwrap();
        assert!(db.load_public_items().unwrap().is_empty());
        assert_eq!(db.load_vault_items(Some(&vault_cipher)).unwrap().len(), 1);

        // Fail-closed: writing a Vault item while vault_dek_pin_wrap exists without VaultCipher must fail.
        db.set_meta("vault_dek_pin_wrap", "wrapped-placeholder")
            .unwrap();
        assert!(db
            .sync_changes_with_vault(&[&vault_item], &[], None)
            .is_err());
        let _ = db.delete_meta("vault_dek_pin_wrap");

        // Downgrading vault rows back to CMRS1 makes them readable by AppCipher alone.
        assert_eq!(db.migrate_vault_rows_to_cmrs1(&vault_cipher).unwrap(), 1);
        assert_eq!(db.load_vault_items(None).unwrap().len(), 1);

        drop(db);
        let _ = std::fs::remove_dir_all(&dir);
    }
}
