use crate::core::classifier::{classify_content, retain_history_items};
use crate::core::context_paste::transform_for_target;
use crate::core::image_pipeline::ImagePipeline;
use crate::core::paste_queue::{PasteQueueEntry, PasteQueueManager};
use crate::core::privacy::{
    compile_ignored_regexes, is_sensitive_content, local_date_key, matches_blocked_application,
};
use crate::core::template::{has_template_variables, render_template};
use crate::core::transforms::clean_tracking_url;
use crate::models::{
    normalize_tags, normalize_workspace, BatchUpdateItemPatch, ClipboardItem, ClipboardItemDraft,
    ContextPasteNotice, CopyOptions, CreateItemResult, DataSecurityStatus, DeleteItemsResult,
    HotkeyStatus, ImageCacheCleanupResult, ImportHistoryResult, LegacyImportOptions,
    LegacyImportResult, LegacyInspectResult, PrivacyState, Settings, StorageHealth,
    UpdateItemPatch, MAX_COPY_TIMESTAMPS, MAX_TEXT_BYTES,
};
use crate::storage::backup::{create_text_metadata_backup, parse_import_payload};
use crate::storage::crypto::AppCipher;
use crate::storage::db::{compute_dedupe_hash, Database};
use crate::storage::legacy_migrator::{default_legacy_dir, inspect_legacy_dir, migrate_legacy_dir};
use crate::win32::clipboard_monitor::{
    current_sequence_number, read_clipboard_snapshot, write_clipboard_image, write_clipboard_text,
};
use crate::win32::foreground::{ForegroundTarget, ForegroundTracker};
use crate::win32::ocr::{recognize_image_bytes, OcrWorker};
use parking_lot::{Mutex, RwLock};
use regex::Regex;
use sha2::{Digest, Sha256};
use std::collections::{HashMap, HashSet};
use std::path::PathBuf;
use std::sync::atomic::{AtomicBool, AtomicU32, Ordering};
use std::sync::Arc;

#[derive(Debug, Clone)]
pub struct PrivacyRuntime {
    pub pause_mode: Option<String>,
    pub pause_until: i64,
    pub paused_workspace: Option<String>,
    pub paused_application_key: Option<String>,
    pub protected_date: String,
    pub protected_today: u64,
}

impl Default for PrivacyRuntime {
    fn default() -> Self {
        Self {
            pause_mode: None,
            pause_until: 0,
            paused_workspace: None,
            paused_application_key: None,
            protected_date: local_date_key(),
            protected_today: 0,
        }
    }
}

pub struct AppState {
    pub data_dir: PathBuf,
    pub db: Mutex<Database>,
    pub images: ImagePipeline,
    pub foreground: ForegroundTracker,
    pub paste_queue: PasteQueueManager,
    pub ocr_worker: RwLock<Option<OcrWorker>>,
    pub history: RwLock<Vec<ClipboardItem>>,
    pub settings: RwLock<Settings>,
    pub ignored_regexes: RwLock<Vec<Regex>>,
    pub privacy: RwLock<PrivacyRuntime>,
    pub hotkey_status: RwLock<HotkeyStatus>,
    pub view_mode: RwLock<String>,
    pub last_error: RwLock<Option<String>>,
    /// Set when a persistence attempt failed even after the full-rewrite
    /// fallback, meaning the DB may diverge from the in-memory history. The
    /// next write is forced through `replace_all_items` so the table reconverges.
    persist_dirty: AtomicBool,
    pub dpapi_active: bool,
    last_self_seq: AtomicU32,
    last_clipboard_seq: AtomicU32,
    last_format_hash: Mutex<String>,
    last_image_hash: Mutex<String>,
}

pub fn isolated_rust_data_dir() -> PathBuf {
    dirs::config_dir()
        .unwrap_or_else(|| PathBuf::from("."))
        .join("ClipMaster-Rust")
}

fn format_hash(content: &str, html: Option<&str>, rtf: Option<&str>) -> String {
    let mut h = Sha256::new();
    h.update(content.as_bytes());
    h.update(b"\0");
    if let Some(s) = html {
        h.update(s.as_bytes());
    }
    h.update(b"\0");
    if let Some(s) = rtf {
        h.update(s.as_bytes());
    }
    format!("{:x}", h.finalize())
}

fn record_item_copy(item: &mut ClipboardItem, now: i64) {
    item.timestamp = now;
    item.copy_count = item.copy_count.max(1) + 1;
    let mut ts = item.copy_timestamps.clone();
    ts.push(now);
    ts.sort_by(|a, b| b.cmp(a));
    ts.dedup();
    ts.truncate(MAX_COPY_TIMESTAMPS);
    item.copy_timestamps = ts;
}

pub fn dedupe_history(items: Vec<ClipboardItem>) -> Vec<ClipboardItem> {
    let mut sorted = items;
    sorted.sort_by_key(|b| std::cmp::Reverse(b.timestamp));

    let mut map: HashMap<String, ClipboardItem> = HashMap::new();
    for item in sorted {
        let key = compute_dedupe_hash(&item);
        if let Some(existing) = map.get_mut(&key) {
            existing.pinned = existing.pinned || item.pinned;
            existing.favorited = existing.favorited || item.favorited;
            existing.copy_count = existing.copy_count.max(item.copy_count).max(1);
            existing.first_timestamp = existing.first_timestamp.min(item.first_timestamp);
            if existing.image_path.is_none() && item.image_path.is_some() {
                existing.image_path = item.image_path;
            }
            if existing.ocr_text.is_none() && item.ocr_text.is_some() {
                existing.ocr_text = item.ocr_text;
            }
            let mut merged_tags = existing.tags.clone();
            merged_tags.extend(item.tags);
            existing.tags = normalize_tags(&merged_tags);

            let mut merged_ts = existing.copy_timestamps.clone();
            merged_ts.extend(item.copy_timestamps);
            merged_ts.sort_by(|a, b| b.cmp(a));
            merged_ts.dedup();
            merged_ts.truncate(MAX_COPY_TIMESTAMPS);
            existing.copy_timestamps = merged_ts;

            if existing.workspace.is_none() || (!existing.workspace_manual && item.workspace_manual)
            {
                existing.workspace = item.workspace;
                existing.workspace_manual = item.workspace_manual;
            }
            if existing.source_application.is_none() && item.source_application.is_some() {
                existing.source_application = item.source_application;
            }
        } else {
            map.insert(key, item);
        }
    }

    let mut out: Vec<ClipboardItem> = map.into_values().collect();
    out.sort_by(|a, b| {
        b.pinned
            .cmp(&a.pinned)
            .then_with(|| b.favorited.cmp(&a.favorited))
            .then_with(|| b.timestamp.cmp(&a.timestamp))
    });
    out
}

pub type ForegroundChangeCallback = Arc<dyn Fn(&ForegroundTarget) + Send + Sync>;

impl AppState {
    pub fn initialize(
        on_foreground_change: Option<ForegroundChangeCallback>,
    ) -> Result<Self, String> {
        let data_dir = isolated_rust_data_dir();
        std::fs::create_dir_all(&data_dir)
            .map_err(|e| format!("Failed to create ClipMaster-Rust data dir: {e}"))?;

        let cipher = AppCipher::load_or_create(&data_dir.join("master.key"))?;
        let dpapi_active = cipher.dpapi_protected;
        let mut db = Database::open(&data_dir.join("clipmaster.db"), cipher.clone())?;
        let images = ImagePipeline::new(data_dir.join("images"), cipher)?;

        let settings = db.load_settings();
        let ignored_regexes = compile_ignored_regexes(&settings.ignored_patterns);
        let raw_history = db.load_all_items().unwrap_or_default();
        let now = chrono::Utc::now().timestamp_millis();
        let (history, startup_removed) = retain_history_items(
            dedupe_history(raw_history),
            settings.max_history,
            settings.auto_delete_days,
            settings.verification_code_ttl_minutes,
            now,
        );
        // Retention may drop rows at startup (expired / over-limit). Incremental
        // hot-path persistence only deletes rows that retention drops *during* a
        // run, so without this purge those rows would linger encrypted in the DB
        // until the next full rewrite. Delete them now (and their unreferenced
        // images) to keep the "auto-delete by age" guarantee and stop unbounded
        // DB growth.
        let mut startup_persist_dirty = false;
        if !startup_removed.is_empty() {
            let active_images: HashSet<String> = history
                .iter()
                .filter_map(|i| i.image_path.clone())
                .collect();
            let mut startup_removed_ids: Vec<String> = Vec::with_capacity(startup_removed.len());
            for item in &startup_removed {
                if let Some(p) = item.image_path.as_deref() {
                    if !active_images.contains(p) {
                        images.schedule_delete(Some(p), 0);
                    }
                }
                startup_removed_ids.push(item.id.clone());
            }
            let id_refs: Vec<&str> = startup_removed_ids.iter().map(String::as_str).collect();
            // If the purge fails, remember it so the first persistence forces a
            // full rewrite, which drops the stale rows instead of leaving them to
            // linger until an unrelated full-rewrite operation.
            if db.sync_changes(&[], &id_refs).is_err() {
                startup_persist_dirty = true;
            }
        }

        let today = local_date_key();
        let saved_date = db
            .get_meta("protected_date")
            .unwrap_or_else(|| today.clone());
        let saved_count: u64 = if saved_date == today {
            db.get_meta("protected_today")
                .and_then(|s| s.parse().ok())
                .unwrap_or(0)
        } else {
            0
        };

        let hotkey_status = HotkeyStatus {
            hotkey: settings.hotkey.clone(),
            hotkey_active: false,
            search_hotkey: settings.search_hotkey.clone(),
            search_hotkey_active: false,
            clear_hotkey: settings.clear_hotkey.clone(),
            clear_hotkey_active: false,
            redact_hotkey: settings.redact_hotkey.clone(),
            redact_hotkey_active: false,
            is_coexistence_mode: settings.hotkey.to_lowercase().starts_with("alt+"),
            conflict_message: None,
        };

        let foreground = ForegroundTracker::start(on_foreground_change);

        // Baseline current clipboard sequence so startup doesn't duplicate already-copied item
        let init_seq = current_sequence_number();

        Ok(Self {
            data_dir,
            db: Mutex::new(db),
            images,
            foreground,
            paste_queue: PasteQueueManager::new(),
            ocr_worker: RwLock::new(None),
            history: RwLock::new(history),
            settings: RwLock::new(settings),
            ignored_regexes: RwLock::new(ignored_regexes),
            privacy: RwLock::new(PrivacyRuntime {
                protected_date: today,
                protected_today: saved_count,
                ..Default::default()
            }),
            hotkey_status: RwLock::new(hotkey_status),
            view_mode: RwLock::new("library".to_string()),
            last_error: RwLock::new(None),
            persist_dirty: AtomicBool::new(startup_persist_dirty),
            dpapi_active,
            last_self_seq: AtomicU32::new(0),
            last_clipboard_seq: AtomicU32::new(init_seq),
            last_format_hash: Mutex::new(String::new()),
            last_image_hash: Mutex::new(String::new()),
        })
    }

    pub fn attach_ocr_worker(&self, worker: OcrWorker) {
        *self.ocr_worker.write() = Some(worker);
    }

    pub fn set_item_ocr(&self, item_id: &str, ocr_text: String) -> bool {
        let cleaned = ocr_text.trim().to_string();
        if cleaned.is_empty() {
            return false;
        }
        let mut updated = false;
        {
            let mut guard = self.history.write();
            if let Some(item) = guard.iter_mut().find(|i| i.id == item_id) {
                if item.ocr_text.as_deref() != Some(cleaned.as_str()) {
                    item.ocr_text = Some(cleaned.clone());
                    updated = true;
                }
            }
        }
        if updated {
            let _ = self.db.lock().update_item_ocr(item_id, &cleaned);
        }
        updated
    }

    pub fn run_ocr_for_item(&self, item_id: &str) -> Result<String, String> {
        let image_path = {
            let guard = self.history.read();
            guard
                .iter()
                .find(|i| i.id == item_id && i.item_type == "image")
                .and_then(|i| i.image_path.clone())
        }
        .ok_or_else(|| "找不到该图片记录".to_string())?;

        let png_bytes = self
            .images
            .read_image_bytes(&image_path)
            .ok_or_else(|| "无法读取图片缓存文件".to_string())?;
        let text = recognize_image_bytes(&png_bytes)?;
        let cleaned = text.trim().to_string();
        if !cleaned.is_empty() {
            self.set_item_ocr(item_id, cleaned.clone());
        }
        Ok(cleaned)
    }

    pub fn backfill_image_ocr(&self) -> usize {
        let Some(worker) = self.ocr_worker.read().clone() else {
            return 0;
        };
        let targets: Vec<(String, String)> = self
            .history
            .read()
            .iter()
            .filter(|i| i.item_type == "image" && i.ocr_text.is_none())
            .filter_map(|i| i.image_path.clone().map(|p| (i.id.clone(), p)))
            .collect();
        let mut queued = 0usize;
        for (id, path) in targets {
            if let Some(bytes) = self.images.read_image_bytes(&path) {
                worker.enqueue(id, bytes);
                queued += 1;
            }
        }
        queued
    }

    pub fn read_live_clipboard_text(&self, exclude_content: Option<&str>) -> String {
        if let Ok(snap) = read_clipboard_snapshot(false) {
            let t = snap.text;
            if !t.trim().is_empty() && exclude_content.map(|e| e != t).unwrap_or(true) {
                return t;
            }
        }
        // Fallback to most recent non-image, non-template item in history
        let guard = self.history.read();
        for item in guard.iter() {
            if item.item_type == "image" {
                continue;
            }
            if exclude_content.map(|e| e == item.content).unwrap_or(false) {
                continue;
            }
            if !has_template_variables(&item.content) && !item.content.trim().is_empty() {
                return item.content.clone();
            }
        }
        String::new()
    }

    pub fn write_raw_text_silent(&self, text: &str) -> Result<(), String> {
        if text.len() > MAX_TEXT_BYTES {
            return Err("Clipboard text exceeds maximum limit".to_string());
        }
        let seq = write_clipboard_text(text, None, None)?;
        self.last_self_seq.store(seq, Ordering::SeqCst);
        *self.last_format_hash.lock() = format_hash(text, None, None);
        Ok(())
    }

    pub fn write_paste_queue_entry(&self, entry: &PasteQueueEntry) -> Result<(), String> {
        if entry.item_type == "image" {
            if let Some(ref img_path) = entry.image_path {
                if let Some(bytes) = self.images.read_image_bytes(img_path) {
                    let seq = write_clipboard_image(&bytes)?;
                    self.last_self_seq.store(seq, Ordering::SeqCst);
                    if let Some(stem) = std::path::Path::new(img_path)
                        .file_stem()
                        .and_then(|s| s.to_str())
                    {
                        *self.last_image_hash.lock() = stem.to_string();
                    }
                    return Ok(());
                }
            }
            return Err("无法读取队列中的图片".to_string());
        }

        let final_text = if has_template_variables(&entry.content) {
            let settings = self.get_settings();
            let live = self.read_live_clipboard_text(Some(&entry.content));
            let active_app = self
                .foreground
                .peek_quick_paste_target()
                .map(|t| t.workspace);
            render_template(
                &entry.content,
                &live,
                &settings.redactor_rules,
                active_app.as_deref(),
            )
            .rendered
        } else {
            entry.content.clone()
        };
        self.write_raw_text_silent(&final_text)
    }

    pub fn get_history(&self) -> Vec<ClipboardItem> {
        self.history.read().clone()
    }

    pub fn get_settings(&self) -> Settings {
        self.settings.read().clone()
    }

    pub fn get_privacy_state(&self) -> PrivacyState {
        self.refresh_daily_counter();
        let pr = self.privacy.read();
        let now = chrono::Utc::now().timestamp_millis();
        let paused = match pr.pause_mode.as_deref() {
            Some("until-resume") | Some("application") => true,
            Some("timed") => pr.pause_until > now,
            _ => false,
        };
        PrivacyState {
            paused,
            pause_until: pr.pause_until,
            pause_mode: if paused { pr.pause_mode.clone() } else { None },
            protected_today: pr.protected_today,
            paused_workspace: if paused {
                pr.paused_workspace.clone()
            } else {
                None
            },
        }
    }

    pub fn refresh_daily_counter(&self) -> bool {
        let today = local_date_key();
        let mut pr = self.privacy.write();
        if pr.protected_date != today {
            pr.protected_date = today.clone();
            pr.protected_today = 0;
            let db = self.db.lock();
            let _ = db.set_meta("protected_date", &today);
            let _ = db.set_meta("protected_today", "0");
            return true;
        }
        false
    }

    pub fn record_protected_item(&self) -> PrivacyState {
        self.refresh_daily_counter();
        {
            let mut pr = self.privacy.write();
            pr.protected_today += 1;
            let db = self.db.lock();
            let _ = db.set_meta("protected_date", &pr.protected_date);
            let _ = db.set_meta("protected_today", &pr.protected_today.to_string());
        }
        self.get_privacy_state()
    }

    pub fn pause_monitoring(&self, mode: &str, minutes: Option<i64>) -> PrivacyState {
        let now = chrono::Utc::now().timestamp_millis();
        {
            let mut pr = self.privacy.write();
            match mode {
                "until-resume" => {
                    pr.pause_mode = Some("until-resume".to_string());
                    pr.pause_until = i64::MAX / 2;
                    pr.paused_workspace = None;
                    pr.paused_application_key = None;
                }
                "current-application" | "application" => {
                    if let Some(target) = self.foreground.get_pause_target() {
                        pr.pause_mode = Some("application".to_string());
                        pr.pause_until = i64::MAX / 2;
                        pr.paused_workspace = Some(target.workspace);
                        pr.paused_application_key = Some(target.application_key);
                    } else {
                        pr.pause_mode = Some("until-resume".to_string());
                        pr.pause_until = i64::MAX / 2;
                        pr.paused_workspace = None;
                        pr.paused_application_key = None;
                    }
                }
                _ => {
                    let mins = minutes.unwrap_or(5).clamp(1, 1440);
                    pr.pause_mode = Some("timed".to_string());
                    pr.pause_until = now + mins * 60 * 1000;
                    pr.paused_workspace = None;
                    pr.paused_application_key = None;
                }
            }
        }
        self.get_privacy_state()
    }

    pub fn resume_monitoring(&self) -> PrivacyState {
        {
            let mut pr = self.privacy.write();
            pr.pause_mode = None;
            pr.pause_until = 0;
            pr.paused_workspace = None;
            pr.paused_application_key = None;
        }
        self.get_privacy_state()
    }

    /// Check timed or application-scoped pause auto-resume. Returns true if resumed.
    pub fn check_pause_auto_resume(&self, current_target: Option<&ForegroundTarget>) -> bool {
        let now = chrono::Utc::now().timestamp_millis();
        let should_resume = {
            let pr = self.privacy.read();
            match pr.pause_mode.as_deref() {
                Some("timed") => pr.pause_until > 0 && pr.pause_until <= now,
                Some("application") => {
                    if let Some(target) = current_target {
                        if let Some(ref paused_key) = pr.paused_application_key {
                            target.application_key != *paused_key
                        } else if let Some(ref paused_ws) = pr.paused_workspace {
                            target.workspace != *paused_ws
                        } else {
                            false
                        }
                    } else {
                        false
                    }
                }
                _ => false,
            }
        };
        if should_resume {
            self.resume_monitoring();
            return true;
        }
        false
    }

    fn apply_retention_and_sync(&self, next_items: Vec<ClipboardItem>) -> Vec<ClipboardItem> {
        self.apply_retention_impl(next_items, None)
    }

    /// Shared retention + persistence. When `changed` is `Some`, only the retained
    /// items whose ids are listed (plus the rows dropped by retention) are written,
    /// so the clipboard hot path does not re-encrypt and rewrite the whole `items`
    /// table on every copy. Callers that cannot cheaply identify what changed pass
    /// `None` and keep the safe full-rewrite behaviour.
    fn apply_retention_impl(
        &self,
        next_items: Vec<ClipboardItem>,
        changed: Option<&[String]>,
    ) -> Vec<ClipboardItem> {
        let settings = self.settings.read().clone();
        let now = chrono::Utc::now().timestamp_millis();
        let (retained, removed) = retain_history_items(
            next_items,
            settings.max_history,
            settings.auto_delete_days,
            settings.verification_code_ttl_minutes,
            now,
        );

        let active_images: HashSet<String> = retained
            .iter()
            .filter_map(|i| i.image_path.clone())
            .collect();
        let mut removed_ids: Vec<String> = Vec::new();
        for item in removed {
            if let Some(p) = item.image_path {
                if !active_images.contains(&p) {
                    self.images.schedule_delete(Some(&p), 0);
                }
            }
            removed_ids.push(item.id);
        }

        // Hold the DB lock across the flag decision, the write, and the flag update
        // so a concurrent writer cannot flip `persist_dirty` between them (TOCTOU).
        let mut guard = self.db.lock();
        let force_full = self.persist_dirty.load(Ordering::Relaxed);
        let was_incremental = changed.is_some() && !force_full;
        let persist = match changed {
            Some(ids) if !force_full => {
                let upserts: Vec<&ClipboardItem> = retained
                    .iter()
                    .filter(|i| ids.iter().any(|id| id == &i.id))
                    .collect();
                let delete_refs: Vec<&str> = removed_ids.iter().map(String::as_str).collect();
                guard.sync_changes(&upserts, &delete_refs)
            }
            _ => guard.replace_all_items(&retained),
        };
        match persist {
            Ok(()) => {
                // Only a full rewrite proves the whole table is consistent. A plain
                // incremental success must NOT clear the flag: a concurrent write
                // could have just failed and set it, and clearing here would drop
                // the signal that the DB still needs a full rewrite.
                if !was_incremental {
                    self.persist_dirty.store(false, Ordering::Relaxed);
                    if self.last_error.read().is_some() {
                        *self.last_error.write() = None;
                    }
                }
            }
            Err(err) => {
                // The incremental sync failed (disk full / lock timeout). Fall back to
                // a full rewrite so the DB converges now instead of staying divergent.
                let recovered = was_incremental && guard.replace_all_items(&retained).is_ok();
                if recovered {
                    self.persist_dirty.store(false, Ordering::Relaxed);
                    if self.last_error.read().is_some() {
                        *self.last_error.write() = None;
                    }
                } else {
                    // Still divergent: mark dirty so the next write retries a full
                    // rewrite, and surface the error.
                    self.persist_dirty.store(true, Ordering::Relaxed);
                    *self.last_error.write() = Some(err);
                }
            }
        }
        drop(guard);
        *self.history.write() = retained.clone();
        retained
    }

    /// Handle a native Win32 `WM_CLIPBOARDUPDATE` event.
    /// Returns `(history_changed, privacy_changed)`.
    pub fn handle_clipboard_update(&self) -> (bool, bool) {
        let seq = current_sequence_number();
        let prev_seq = self.last_clipboard_seq.swap(seq, Ordering::SeqCst);
        if seq != 0 && seq == prev_seq {
            return (false, false);
        }
        if seq != 0 && seq == self.last_self_seq.load(Ordering::SeqCst) {
            return (false, false);
        }

        // Snapshot only the few settings fields the hot path reads, instead of
        // cloning the whole Settings struct (saved filters, context-paste strings,
        // recent searches, ...) on every clipboard update.
        let (
            record_images,
            blocked_applications,
            ignore_sensitive,
            sensitive_rules,
            auto_clean_urls,
            ocr_enabled,
        ) = {
            let s = self.settings.read();
            (
                s.record_images,
                s.blocked_applications.clone(),
                s.ignore_sensitive,
                s.sensitive_rules.clone(),
                s.auto_clean_urls,
                s.ocr_enabled,
            )
        };
        let Ok(snapshot) = read_clipboard_snapshot(record_images) else {
            return (false, false);
        };

        let fg = self.foreground.current_external();
        let privacy_resumed = self.check_pause_auto_resume(fg.as_ref());

        let is_paused = self.get_privacy_state().paused;
        let text = if snapshot.text.len() <= MAX_TEXT_BYTES {
            snapshot.text
        } else {
            String::new()
        };
        let html = snapshot.html.filter(|s| s.len() <= MAX_TEXT_BYTES);
        let rtf = snapshot.rtf.filter(|s| s.len() <= MAX_TEXT_BYTES);
        let files = snapshot.files;
        let fmt_hash = format_hash(&text, html.as_deref(), rtf.as_deref());

        if is_paused {
            *self.last_format_hash.lock() = fmt_hash;
            return (false, privacy_resumed);
        }

        // Check blocked application
        let source_app = fg.as_ref().map(|t| t.process_name.clone());
        if matches_blocked_application(&blocked_applications, source_app.as_deref()) {
            let mut protected = false;
            if (!text.is_empty() || html.is_some() || rtf.is_some() || !files.is_empty())
                && *self.last_format_hash.lock() != fmt_hash
            {
                *self.last_format_hash.lock() = fmt_hash;
                protected = true;
            }
            if snapshot.image_png.is_some() {
                protected = true;
            }
            if protected {
                self.record_protected_item();
                return (false, true);
            }
            return (false, privacy_resumed);
        }

        // Check ignored patterns & sensitive content rules. Only build the joined
        // scan string when the content actually differs from the last processed
        // snapshot, so duplicate copies skip the allocation + regex scan entirely.
        if *self.last_format_hash.lock() != fmt_hash {
            let scan_text = [
                text.as_str(),
                html.as_deref().unwrap_or(""),
                rtf.as_deref().unwrap_or(""),
            ]
            .iter()
            .filter(|s| !s.trim().is_empty())
            .copied()
            .collect::<Vec<_>>()
            .join("\n");

            if !scan_text.is_empty() {
                let ignored = self
                    .ignored_regexes
                    .read()
                    .iter()
                    .any(|re| re.is_match(&scan_text));
                if ignored
                    || (ignore_sensitive && is_sensitive_content(&scan_text, &sensitive_rules))
                {
                    *self.last_format_hash.lock() = fmt_hash;
                    self.record_protected_item();
                    return (false, true);
                }
            }
        }

        let workspace = fg.as_ref().map(|t| t.workspace.clone());
        let now = chrono::Utc::now().timestamp_millis();

        // 1. Handle text / rich / file-list
        if (!text.trim().is_empty() || !files.is_empty())
            && *self.last_format_hash.lock() != fmt_hash
        {
            // Optional Auto-Purify URL on copy: strip utm_*, spm, vd_source and write clean URL back to clipboard
            let mut text = text;
            let mut html = html;
            let mut rtf = rtf;
            let mut active_fmt_hash = fmt_hash;
            if auto_clean_urls && files.is_empty() {
                if let Some(cleaned_url) = clean_tracking_url(&text) {
                    text = cleaned_url;
                    html = None;
                    rtf = None;
                    active_fmt_hash = format_hash(&text, None, None);
                    if let Ok(new_seq) = write_clipboard_text(&text, None, None) {
                        self.last_self_seq.store(new_seq, Ordering::SeqCst);
                    }
                }
            }
            *self.last_format_hash.lock() = active_fmt_hash;

            let mut list = self.history.read().clone();
            let existing_idx = list.iter().position(|item| {
                item.content == text
                    && item.html == html
                    && item.rtf == rtf
                    && item.files.as_deref().unwrap_or(&[]) == files.as_slice()
            });

            let changed_id = if let Some(idx) = existing_idx {
                let mut existing = list.remove(idx);
                record_item_copy(&mut existing, now);
                if !existing.workspace_manual && workspace.is_some() {
                    existing.workspace = workspace;
                }
                if source_app.is_some() {
                    existing.source_application = source_app;
                }
                let id = existing.id.clone();
                list.insert(0, existing);
                id
            } else {
                let item_type = if !files.is_empty() {
                    "file-list".to_string()
                } else {
                    classify_content(&text).to_string()
                };
                let new_id = uuid::Uuid::new_v4().to_string();
                list.insert(
                    0,
                    ClipboardItem {
                        id: new_id.clone(),
                        content: text,
                        html,
                        rtf,
                        item_type,
                        timestamp: now,
                        pinned: false,
                        favorited: false,
                        copy_count: 1,
                        first_timestamp: now,
                        copy_timestamps: vec![now],
                        workspace,
                        workspace_manual: false,
                        source_application: source_app,
                        image_path: None,
                        files: if files.is_empty() { None } else { Some(files) },
                        tags: Vec::new(),
                        ocr_text: None,
                    },
                );
                new_id
            };

            self.apply_retention_impl(list, Some(&[changed_id]));
            return (true, privacy_resumed);
        }

        // 2. Handle image
        if record_images {
            if let Some(png_bytes) = snapshot.image_png {
                if let Ok(saved) = self.images.import_raw_image_bytes(&png_bytes) {
                    let mut last_img = self.last_image_hash.lock();
                    if *last_img == saved.hash {
                        return (false, privacy_resumed);
                    }
                    *last_img = saved.hash.clone();
                    drop(last_img);

                    let content_label = format!("[图片] {}", saved.hash);
                    let mut list = self.history.read().clone();
                    let existing_idx = list.iter().position(|item| {
                        item.item_type == "image" && item.content == content_label
                    });

                    let (changed_id, ocr_job_id): (String, Option<String>) =
                        if let Some(idx) = existing_idx {
                            let mut existing = list.remove(idx);
                            record_item_copy(&mut existing, now);
                            existing.image_path = Some(saved.path);
                            if !existing.workspace_manual && workspace.is_some() {
                                existing.workspace = workspace;
                            }
                            if source_app.is_some() {
                                existing.source_application = source_app;
                            }
                            let id = existing.id.clone();
                            let ocr = if existing.ocr_text.is_none() {
                                Some(id.clone())
                            } else {
                                None
                            };
                            list.insert(0, existing);
                            (id, ocr)
                        } else {
                            let new_id = uuid::Uuid::new_v4().to_string();
                            let item = ClipboardItem {
                                id: new_id.clone(),
                                content: content_label,
                                html: None,
                                rtf: None,
                                item_type: "image".to_string(),
                                timestamp: now,
                                pinned: false,
                                favorited: false,
                                copy_count: 1,
                                first_timestamp: now,
                                copy_timestamps: vec![now],
                                workspace,
                                workspace_manual: false,
                                source_application: source_app,
                                image_path: Some(saved.path),
                                files: None,
                                tags: Vec::new(),
                                ocr_text: None,
                            };
                            list.insert(0, item);
                            (new_id.clone(), Some(new_id))
                        };
                    self.apply_retention_impl(list, Some(&[changed_id]));
                    if ocr_enabled {
                        if let (Some(id), Some(worker)) =
                            (ocr_job_id, self.ocr_worker.read().clone())
                        {
                            worker.enqueue(id, png_bytes);
                        }
                    }
                    return (true, privacy_resumed);
                }
            }
        }

        (false, privacy_resumed)
    }

    pub fn copy_item_to_clipboard(
        &self,
        item_id: Option<&str>,
        raw_text: Option<&str>,
        opts: &CopyOptions,
    ) -> Result<(Vec<ClipboardItem>, Option<ContextPasteNotice>), String> {
        let settings = self.get_settings();
        if let Some(text) = raw_text {
            let final_text = if !opts.raw_template && has_template_variables(text) {
                let live = self.read_live_clipboard_text(Some(text));
                let active_app = self
                    .foreground
                    .peek_quick_paste_target()
                    .map(|t| t.workspace);
                render_template(text, &live, &settings.redactor_rules, active_app.as_deref())
                    .rendered
            } else {
                text.to_string()
            };
            self.write_raw_text_silent(&final_text)?;
            return Ok((self.get_history(), None));
        }

        let Some(id) = item_id else {
            return Ok((self.get_history(), None));
        };
        let mut list = self.history.read().clone();
        let Some(idx) = list.iter().position(|i| i.id == id) else {
            return Ok((list, None));
        };
        let mut item = list.remove(idx);

        let target = self.foreground.peek_quick_paste_target();
        let mut base_text = item.content.clone();
        let mut template_applied = false;
        if item.item_type != "image" && !opts.raw_template && has_template_variables(&base_text) {
            let live = self.read_live_clipboard_text(Some(&base_text));
            let rendered = render_template(
                &base_text,
                &live,
                &settings.redactor_rules,
                target.as_ref().map(|t| t.workspace.as_str()),
            );
            base_text = rendered.rendered;
            template_applied = true;
        }

        let should_apply_context = opts
            .apply_context_transform
            .unwrap_or(opts.paste_after_copy && settings.context_paste.enabled);

        let transformed = if should_apply_context && !opts.plain_text_only {
            transform_for_target(
                &item,
                base_text,
                opts.plain_text_only,
                target.as_ref(),
                &settings.context_paste,
                &self.images,
            )
        } else {
            crate::core::context_paste::TransformedPaste {
                text: base_text,
                html: if opts.plain_text_only || template_applied {
                    None
                } else {
                    item.html.clone()
                },
                rtf: if opts.plain_text_only || template_applied {
                    None
                } else {
                    item.rtf.clone()
                },
                paste_as_image: item.item_type == "image" && !opts.plain_text_only,
                applied_rule: None,
            }
        };

        if transformed.paste_as_image {
            if let Some(ref img_path) = item.image_path {
                if let Some(bytes) = self.images.read_image_bytes(img_path) {
                    let seq = write_clipboard_image(&bytes)?;
                    self.last_self_seq.store(seq, Ordering::SeqCst);
                    if let Some(stem) = std::path::Path::new(img_path)
                        .file_stem()
                        .and_then(|s| s.to_str())
                    {
                        *self.last_image_hash.lock() = stem.to_string();
                    }
                }
            }
        } else {
            let html = if template_applied {
                None
            } else {
                transformed.html.as_deref()
            };
            let rtf = if template_applied {
                None
            } else {
                transformed.rtf.as_deref()
            };
            let seq = write_clipboard_text(&transformed.text, html, rtf)?;
            self.last_self_seq.store(seq, Ordering::SeqCst);
            *self.last_format_hash.lock() = format_hash(&transformed.text, html, rtf);
        }

        let notice = transformed
            .applied_rule
            .map(|rule_label| ContextPasteNotice {
                target_app: target
                    .as_ref()
                    .map(|t| t.workspace.clone())
                    .unwrap_or_default(),
                rule_label,
            });

        let now = chrono::Utc::now().timestamp_millis();
        record_item_copy(&mut item, now);
        list.insert(0, item);
        Ok((self.apply_retention_and_sync(list), notice))
    }

    pub fn create_item(&self, draft: ClipboardItemDraft) -> Result<CreateItemResult, String> {
        if draft.content.trim().is_empty() {
            return Ok(CreateItemResult {
                history: self.get_history(),
                item_id: None,
                created: false,
            });
        }
        if draft.content.len() > MAX_TEXT_BYTES {
            return Err("Clipboard item is too large".to_string());
        }
        let tags = normalize_tags(&draft.tags);
        let now = chrono::Utc::now().timestamp_millis();
        let mut list = self.history.read().clone();
        let existing_idx = list
            .iter()
            .position(|i| i.item_type != "image" && i.content == draft.content);

        let (item_id, created) = if let Some(idx) = existing_idx {
            let mut item = list.remove(idx);
            record_item_copy(&mut item, now);
            let mut merged_tags = item.tags.clone();
            merged_tags.extend(tags);
            item.tags = normalize_tags(&merged_tags);
            item.pinned = item.pinned || draft.pinned;
            item.favorited = item.favorited || draft.favorited;
            let id = item.id.clone();
            list.insert(0, item);
            (id, false)
        } else {
            let id = uuid::Uuid::new_v4().to_string();
            let item = ClipboardItem {
                id: id.clone(),
                item_type: classify_content(&draft.content).to_string(),
                content: draft.content,
                html: None,
                rtf: None,
                timestamp: now,
                pinned: draft.pinned,
                favorited: draft.favorited,
                copy_count: 1,
                first_timestamp: now,
                copy_timestamps: vec![now],
                workspace: None,
                workspace_manual: false,
                source_application: Some("ClipMaster".to_string()),
                image_path: None,
                files: None,
                tags,
                ocr_text: None,
            };
            list.insert(0, item);
            (id, true)
        };

        let history = self.apply_retention_and_sync(list);
        Ok(CreateItemResult {
            history,
            item_id: Some(item_id),
            created,
        })
    }

    pub fn update_item(
        &self,
        id: &str,
        patch: UpdateItemPatch,
    ) -> Result<Vec<ClipboardItem>, String> {
        let mut list = self.history.read().clone();
        if let Some(item) = list.iter_mut().find(|i| i.id == id) {
            if let Some(content) = patch.content {
                if item.item_type != "image" {
                    if content.trim().is_empty() {
                        return Err("Clipboard item cannot be empty".to_string());
                    }
                    if content.len() > MAX_TEXT_BYTES {
                        return Err("Clipboard item is too large".to_string());
                    }
                    item.item_type = classify_content(&content).to_string();
                    item.content = content;
                    item.html = None;
                    item.rtf = None;
                    item.timestamp = chrono::Utc::now().timestamp_millis();
                }
            }
            if let Some(tags) = patch.tags {
                item.tags = normalize_tags(&tags);
            }
            if let Some(ws) = patch.workspace {
                item.workspace = normalize_workspace(Some(&ws));
                item.workspace_manual = item.workspace.is_some();
            }
        }
        let deduped = dedupe_history(list);
        Ok(self.apply_retention_and_sync(deduped))
    }

    pub fn toggle_pin(&self, id: &str) -> Vec<ClipboardItem> {
        let mut list = self.history.read().clone();
        if let Some(item) = list.iter_mut().find(|i| i.id == id) {
            item.pinned = !item.pinned;
        }
        self.apply_retention_and_sync(list)
    }

    pub fn toggle_favorite(&self, id: &str) -> Vec<ClipboardItem> {
        let mut list = self.history.read().clone();
        if let Some(item) = list.iter_mut().find(|i| i.id == id) {
            item.favorited = !item.favorited;
        }
        self.apply_retention_and_sync(list)
    }

    pub fn batch_update_items(
        &self,
        ids: &[String],
        patch: BatchUpdateItemPatch,
    ) -> Vec<ClipboardItem> {
        let id_set: HashSet<&str> = ids.iter().take(500).map(String::as_str).collect();
        let extra_tags = patch
            .add_tags
            .as_deref()
            .map(normalize_tags)
            .unwrap_or_default();
        let mut list = self.history.read().clone();
        for item in &mut list {
            if !id_set.contains(item.id.as_str()) {
                continue;
            }
            if let Some(p) = patch.pinned {
                item.pinned = p;
            }
            if let Some(f) = patch.favorited {
                item.favorited = f;
            }
            if !extra_tags.is_empty() {
                let mut merged = item.tags.clone();
                merged.extend(extra_tags.clone());
                item.tags = normalize_tags(&merged);
            }
        }
        self.apply_retention_and_sync(list)
    }

    pub fn delete_items(&self, ids: &[String], delay_image_ms: u64) -> DeleteItemsResult {
        let id_set: HashSet<&str> = ids.iter().take(500).map(String::as_str).collect();
        let current = self.history.read().clone();
        let mut remaining = Vec::with_capacity(current.len());
        let mut deleted = Vec::new();
        for item in current {
            if id_set.contains(item.id.as_str()) {
                self.images
                    .schedule_delete(item.image_path.as_deref(), delay_image_ms);
                deleted.push(item);
            } else {
                remaining.push(item);
            }
        }
        let history = self.apply_retention_and_sync(remaining);
        DeleteItemsResult { history, deleted }
    }

    pub fn restore_items(&self, items: Vec<ClipboardItem>) -> Vec<ClipboardItem> {
        for item in &items {
            self.images.cancel_delete(item.image_path.as_deref());
        }
        let mut merged = items;
        merged.extend(self.history.read().clone());
        let deduped = dedupe_history(merged);
        self.apply_retention_and_sync(deduped)
    }

    pub fn clear_history(&self, include_protected: bool) -> Vec<ClipboardItem> {
        let current = self.history.read().clone();
        let mut remaining = Vec::new();
        for item in current {
            if include_protected || (!item.pinned && !item.favorited) {
                self.images.schedule_delete(item.image_path.as_deref(), 0);
            } else {
                remaining.push(item);
            }
        }
        self.apply_retention_and_sync(remaining)
    }

    pub fn update_settings(&self, patch: serde_json::Value) -> Result<(Settings, bool), String> {
        let old = self.settings.read().clone();
        let mut merged_val = serde_json::to_value(&old).map_err(|e| e.to_string())?;
        if let (Some(dst), Some(src)) = (merged_val.as_object_mut(), patch.as_object()) {
            for (k, v) in src {
                dst.insert(k.clone(), v.clone());
            }
        }
        let next = serde_json::from_value::<Settings>(merged_val)
            .map_err(|e| format!("Invalid settings payload: {e}"))?
            .sanitize();

        let retention_changed = old.max_history != next.max_history
            || old.auto_delete_days != next.auto_delete_days
            || old.verification_code_ttl_minutes != next.verification_code_ttl_minutes;

        self.db.lock().save_settings(&next)?;
        *self.ignored_regexes.write() = compile_ignored_regexes(&next.ignored_patterns);
        *self.settings.write() = next.clone();

        if retention_changed {
            let cur = self.history.read().clone();
            self.apply_retention_and_sync(cur);
        }

        Ok((next, retention_changed))
    }

    pub fn export_backup_json(&self) -> Result<String, String> {
        let history = self.get_history();
        let settings = self.get_settings();
        let backup = create_text_metadata_backup(&history, &settings);
        serde_json::to_string_pretty(&backup).map_err(|e| format!("Backup serialize error: {e}"))
    }

    pub fn import_history_json(
        &self,
        payload: serde_json::Value,
        mode: &str,
    ) -> Result<ImportHistoryResult, String> {
        let current_settings = self.get_settings();
        let (imported, settings_patch) = parse_import_payload(&payload, &current_settings)?;
        let count = imported.len();
        if count == 0 {
            return Ok(ImportHistoryResult {
                history: self.get_history(),
                imported: 0,
            });
        }

        let merged = if mode == "replace" {
            dedupe_history(imported)
        } else {
            let mut all = imported;
            all.extend(self.history.read().clone());
            dedupe_history(all)
        };

        if let Some(next_settings) = settings_patch {
            let _ = self.db.lock().save_settings(&next_settings);
            *self.ignored_regexes.write() =
                compile_ignored_regexes(&next_settings.ignored_patterns);
            *self.settings.write() = next_settings;
        }

        let history = self.apply_retention_and_sync(merged);
        Ok(ImportHistoryResult {
            history,
            imported: count,
        })
    }

    pub fn inspect_legacy_electron(&self) -> LegacyInspectResult {
        let migrated_at = self
            .db
            .lock()
            .get_meta("legacy_migrated_at")
            .and_then(|s| s.parse::<i64>().ok());
        let Some(legacy_dir) = default_legacy_dir() else {
            return LegacyInspectResult {
                found: false,
                legacy_dir: String::new(),
                data_file_exists: false,
                encrypted: false,
                total_items: 0,
                favorite_items: 0,
                pinned_items: 0,
                image_items: 0,
                image_files_count: 0,
                already_migrated_at: migrated_at,
                error: None,
            };
        };
        inspect_legacy_dir(&legacy_dir, migrated_at)
    }

    pub fn import_legacy_electron(
        &self,
        options: LegacyImportOptions,
    ) -> Result<LegacyImportResult, String> {
        let legacy_dir = default_legacy_dir()
            .ok_or_else(|| "Could not resolve %AppData% directory".to_string())?;
        let current_settings = self.get_settings();
        let payload = migrate_legacy_dir(&legacy_dir, &options, &current_settings, &self.images)?;

        let imported_items = payload.items.len();
        let mut all = payload.items;
        all.extend(self.history.read().clone());
        let deduped = dedupe_history(all);

        let final_settings = if let Some(patched) = payload.settings_patch {
            let _ = self.db.lock().save_settings(&patched);
            *self.ignored_regexes.write() = compile_ignored_regexes(&patched.ignored_patterns);
            *self.settings.write() = patched.clone();
            patched
        } else {
            current_settings
        };

        let history = self.apply_retention_and_sync(deduped);
        let migrated_at = chrono::Utc::now().timestamp_millis();
        let _ = self
            .db
            .lock()
            .set_meta("legacy_migrated_at", &migrated_at.to_string());

        Ok(LegacyImportResult {
            history,
            settings: final_settings,
            imported_items,
            imported_images: payload.imported_images,
            skipped_images: payload.skipped_images,
            migrated_at,
        })
    }

    pub fn cleanup_image_cache(&self) -> ImageCacheCleanupResult {
        let active: HashSet<String> = self
            .history
            .read()
            .iter()
            .filter_map(|i| i.image_path.clone())
            .collect();
        self.images.cleanup_unused(&active)
    }

    pub fn flush_expired_image_deletes(&self) {
        // Skip rebuilding the active-image set when nothing is queued.
        if !self.images.has_pending_deletes() {
            return;
        }
        let active: HashSet<String> = self
            .history
            .read()
            .iter()
            .filter_map(|i| i.image_path.clone())
            .collect();
        self.images.flush_expired_deletes(&active);
    }

    pub fn get_storage_health(&self) -> StorageHealth {
        let (db_path, db_size) = {
            let db = self.db.lock();
            (
                db.db_path().to_string_lossy().into_owned(),
                db.db_size_bytes(),
            )
        };
        let (images_count, images_size_bytes) = self.images.stats();
        StorageHealth {
            encryption: if self.dpapi_active {
                "encrypted".to_string()
            } else {
                "plain".to_string()
            },
            db_path,
            db_size_bytes: db_size,
            images_count,
            images_size_bytes,
            recovered_from_backup: false,
            load_failed: false,
            trimmed_on_save: 0,
            last_error: self.last_error.read().clone(),
        }
    }

    pub fn get_data_security_status(&self) -> DataSecurityStatus {
        DataSecurityStatus {
            available: cfg!(windows),
            active: self.dpapi_active,
            migrating: false,
        }
    }
}

#[cfg(test)]
mod tests {
    use super::dedupe_history;
    use crate::models::ClipboardItem;

    fn item(id: &str, content: &str, ts: i64) -> ClipboardItem {
        ClipboardItem {
            id: id.to_string(),
            content: content.to_string(),
            html: None,
            rtf: None,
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
        }
    }

    #[test]
    fn dedupe_collapses_identical_content_and_merges_metadata() {
        let mut older = item("old", "same content", 100);
        older.copy_count = 3;
        older.first_timestamp = 50;
        let mut newer = item("new", "same content", 200);
        newer.pinned = true;

        let out = dedupe_history(vec![newer, older]);
        assert_eq!(out.len(), 1);
        assert_eq!(out[0].timestamp, 200);
        assert!(out[0].pinned);
        assert_eq!(out[0].copy_count, 3);
        assert_eq!(out[0].first_timestamp, 50);
    }

    #[test]
    fn dedupe_preserves_distinct_entries() {
        let mut link = item("l1", "https://example.com", 250);
        link.item_type = "link".to_string();
        let all = vec![
            item("t1", "https://example.com", 300),
            item("t2", "https://example.com", 200),
            item("t3", "another string", 100),
            link,
        ];

        let out = dedupe_history(all);
        // t1/t2 collapse (identical type+content); t3 is distinct content; the
        // link shares content with t1 but has a different item_type -> distinct.
        assert_eq!(out.len(), 3);
        let ids: Vec<&str> = out.iter().map(|i| i.id.as_str()).collect();
        assert!(ids.contains(&"t3"));
        assert!(ids.contains(&"l1"));
    }

    #[test]
    fn dedupe_orders_pinned_then_favorited_then_newest() {
        let mut pinned = item("p", "pinned item", 10);
        pinned.pinned = true;
        let mut fav = item("f", "favorited item", 20);
        fav.favorited = true;
        let fresh = item("n", "plain item", 999);

        let out = dedupe_history(vec![fresh, fav, pinned]);
        let ids: Vec<&str> = out.iter().map(|i| i.id.as_str()).collect();
        assert_eq!(ids, vec!["p", "f", "n"]);
    }
}
