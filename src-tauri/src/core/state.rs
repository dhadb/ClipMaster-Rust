use crate::core::classifier::{classify_content, retain_history_items};
use crate::core::context_paste::transform_for_target;
use crate::core::image_pipeline::{apply_image_masks, ImagePipeline};
use crate::core::paste_queue::{PasteQueueEntry, PasteQueueManager};
use crate::core::privacy::{
    compile_ignored_regexes, is_sensitive_content, local_date_key, matches_blocked_application,
};
use crate::core::template::{has_template_variables, render_template, render_template_with_inputs};
use crate::core::transforms::clean_tracking_url;
use crate::models::{
    is_english_language, normalize_tags, normalize_title, normalize_workspace,
    BatchUpdateItemPatch, ClipboardItem, ClipboardItemDraft, ContextPasteNotice, CopyOptions,
    CreateItemResult, DataSecurityStatus, DeleteItemsResult, FolderSyncStatus, HotkeyStatus,
    ImageCacheCleanupResult, ImageMaskRegion, ImportHistoryResult, LegacyImportOptions,
    LegacyImportResult, LegacyInspectResult, PrivacyState, Settings, StorageHealth,
    UpdateItemPatch, MAX_COPY_TIMESTAMPS, MAX_TEXT_BYTES,
};
use crate::storage::backup::{create_text_metadata_backup, parse_import_payload};
use crate::storage::crypto::AppCipher;
use crate::storage::db::{compute_dedupe_hash, Database};
use crate::storage::encrypted_backup::{
    export_encrypted_backup_to_bytes, import_encrypted_backup_from_bytes,
    DEFAULT_PBKDF2_ITERATIONS, MIN_PASSPHRASE_CHARS,
};
use crate::storage::folder_sync::{
    latest_remote_mtime, prune_flag_updates, prune_tombstones, run_folder_sync_cycle,
    write_local_device_snapshot, SyncCycleConfig, SyncFlagState,
};
use crate::storage::legacy_migrator::{default_legacy_dir, inspect_legacy_dir, migrate_legacy_dir};
use crate::win32::clipboard_monitor::{
    current_sequence_number, read_clipboard_snapshot, write_clipboard_files, write_clipboard_image,
    write_clipboard_text,
};
use crate::win32::dpapi::{dpapi_protect, dpapi_unprotect};
use crate::win32::foreground::{ForegroundTarget, ForegroundTracker};
use crate::win32::ocr::{recognize_image_bytes, OcrWorker};
use parking_lot::{Mutex, RwLock};
use regex::Regex;
use sha2::{Digest, Sha256};
use std::collections::{HashMap, HashSet};
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicBool, AtomicU32, Ordering};
use std::sync::Arc;
use zeroize::Zeroizing;

#[derive(Debug, Default)]
pub struct FolderSyncRuntime {
    pub last_sync_at: Option<i64>,
    pub last_error: Option<String>,
    pub remote_devices: usize,
    pub synced_items: usize,
    pub last_remote_mtime: Option<std::time::SystemTime>,
    pub last_check_at: Option<std::time::Instant>,
    pub last_written_fingerprint: Option<String>,
}

const MAX_CMBACKUP_FILE_BYTES: u64 = 160 * 1024 * 1024;

/// Ensure Undo-restored or backup-imported items defeat existing tombstones
/// without scrambling timestamps on never-deleted backup entries.
pub fn bump_items_past_tombstones(
    items: &mut [ClipboardItem],
    tombstones: &HashMap<String, i64>,
    now_ms: i64,
    force_bump_all: bool,
) {
    for item in items {
        let h = compute_dedupe_hash(item);
        let deleted_at = tombstones.get(&h).copied();
        if force_bump_all || deleted_at.is_some_and(|d| d >= item.timestamp) {
            item.timestamp = item
                .timestamp
                .max(now_ms)
                .max(deleted_at.map_or(now_ms, |d| d.saturating_add(1)));
        }
    }
}

/// Merge incoming sync tombstones into the latest DB tombstones without
/// resurrecting any item hashes explicitly restored (Undo) while sync was in flight.
pub fn merge_post_sync_tombstones(
    mut current_db: HashMap<String, i64>,
    incoming: HashMap<String, i64>,
    restored_during_cycle: &HashSet<String>,
    now_ms: i64,
) -> (HashMap<String, i64>, bool) {
    let mut skipped_any = false;
    for (hash, ts) in incoming {
        if restored_during_cycle.contains(&hash) {
            skipped_any = true;
            continue;
        }
        let entry = current_db.entry(hash).or_insert(0);
        if ts > *entry {
            *entry = ts;
        }
    }
    prune_tombstones(&mut current_db, now_ms);
    (current_db, skipped_any)
}

struct SyncInProgressGuard<'a>(&'a AtomicBool);

impl Drop for SyncInProgressGuard<'_> {
    fn drop(&mut self) {
        self.0.store(false, Ordering::SeqCst);
    }
}

pub fn summarize_history(items: &[ClipboardItem]) -> Vec<ClipboardItem> {
    items.iter().map(ClipboardItem::to_summary).collect()
}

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
    pub last_quick_pos: Mutex<Option<(i32, i32)>>,
    pub last_error: RwLock<Option<String>>,
    pub sync_runtime: Mutex<FolderSyncRuntime>,
    restored_during_sync: Mutex<HashSet<String>>,
    sync_in_progress: AtomicBool,
    pub suppress_move_record: AtomicBool,
    /// Set when a persistence attempt failed even after the full-rewrite
    /// fallback, meaning the DB may diverge from the in-memory history. The
    /// next write is forced through `replace_all_items` so the table reconverges.
    persist_dirty: AtomicBool,
    pub dpapi_active: bool,
    pub portable_mode: bool,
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

/// Pure helper determining whether ClipMaster should run in true portable mode
/// (storing DB, keys, images, and logs beside the executable in `portable-data/`).
pub fn resolve_data_dir_from(
    exe_dir: Option<&std::path::Path>,
    has_portable_arg: bool,
    default_dir: PathBuf,
) -> (PathBuf, bool) {
    if let Some(dir) = exe_dir {
        let portable_data = dir.join("portable-data");
        let flagged = has_portable_arg
            || dir.join("portable.flag").exists()
            || dir.join("clipmaster-portable.flag").exists()
            || portable_data.is_dir();
        if flagged {
            return (portable_data, true);
        }
    }
    (default_dir, false)
}

pub fn resolve_data_dir() -> (PathBuf, bool) {
    let exe_dir = std::env::current_exe()
        .ok()
        .and_then(|p| p.parent().map(|d| d.to_path_buf()));
    let has_portable_arg = std::env::args().any(|a| a == "--portable");
    resolve_data_dir_from(
        exe_dir.as_deref(),
        has_portable_arg,
        isolated_rust_data_dir(),
    )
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
            if existing.title.is_none() && item.title.is_some() {
                existing.title = item.title;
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
        let (data_dir, portable_mode) = resolve_data_dir();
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
            plain_paste_hotkey: settings.plain_paste_hotkey.clone(),
            plain_paste_hotkey_active: false,
            pause_toggle_hotkey: settings.pause_toggle_hotkey.clone(),
            pause_toggle_hotkey_active: false,
            is_coexistence_mode: settings.hotkey.to_lowercase().starts_with("alt+"),
            conflict_message: None,
        };

        let foreground = ForegroundTracker::start(on_foreground_change);

        // Baseline current clipboard sequence so startup doesn't duplicate already-copied item
        let init_seq = current_sequence_number();

        let initial_quick_pos = settings.last_quick_x.zip(settings.last_quick_y);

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
            last_quick_pos: Mutex::new(initial_quick_pos),
            last_error: RwLock::new(None),
            sync_runtime: Mutex::new(FolderSyncRuntime::default()),
            restored_during_sync: Mutex::new(HashSet::new()),
            sync_in_progress: AtomicBool::new(false),
            suppress_move_record: AtomicBool::new(false),
            persist_dirty: AtomicBool::new(startup_persist_dirty),
            dpapi_active,
            portable_mode,
            last_self_seq: AtomicU32::new(0),
            last_clipboard_seq: AtomicU32::new(init_seq),
            last_format_hash: Mutex::new(String::new()),
            last_image_hash: Mutex::new(String::new()),
        })
    }

    pub fn flush_quick_window_position(&self) {
        let Some((x, y)) = *self.last_quick_pos.lock() else {
            return;
        };
        let mut s = self.settings.write();
        if s.last_quick_x == Some(x) && s.last_quick_y == Some(y) {
            return;
        }
        s.last_quick_x = Some(x);
        s.last_quick_y = Some(y);
        let snapshot = s.clone();
        drop(s);
        let _ = self.db.lock().save_settings(&snapshot);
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

        if entry.item_type == "file-list" {
            if let Some(ref files) = entry.files {
                if let Ok(seq) = write_clipboard_files(files) {
                    self.last_self_seq.store(seq, Ordering::SeqCst);
                    let joined = files.join("\n");
                    *self.last_format_hash.lock() = format_hash(&joined, None, None);
                    return Ok(());
                }
            }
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

    pub fn get_history_summaries(&self) -> Vec<ClipboardItem> {
        self.history
            .read()
            .iter()
            .map(ClipboardItem::to_summary)
            .collect()
    }

    pub fn get_item_detail(&self, id: &str) -> Option<ClipboardItem> {
        self.history.read().iter().find(|i| i.id == id).cloned()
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

        if snapshot.excluded_from_history {
            self.record_protected_item();
            return (false, true);
        }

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
                let has_html = html.as_ref().is_some_and(|h| !h.is_empty());
                let has_rtf = rtf.as_ref().is_some_and(|r| !r.is_empty());
                list.insert(
                    0,
                    ClipboardItem {
                        id: new_id.clone(),
                        title: None,
                        content: text,
                        html,
                        rtf,
                        has_html,
                        has_rtf,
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
                                title: None,
                                content: content_label,
                                html: None,
                                rtf: None,
                                has_html: false,
                                has_rtf: false,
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
                render_template_with_inputs(
                    text,
                    &live,
                    &settings.redactor_rules,
                    active_app.as_deref(),
                    opts.template_inputs.as_ref(),
                )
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
            let rendered = render_template_with_inputs(
                &base_text,
                &live,
                &settings.redactor_rules,
                target.as_ref().map(|t| t.workspace.as_str()),
                opts.template_inputs.as_ref(),
            );
            base_text = rendered.rendered;
            template_applied = true;
        }

        let should_apply_context = opts
            .apply_context_transform
            .unwrap_or(opts.paste_after_copy && settings.context_paste.enabled);

        let is_en = is_english_language(&settings.language);
        let transformed = if should_apply_context && !opts.plain_text_only {
            transform_for_target(
                &item,
                base_text,
                opts.plain_text_only,
                target.as_ref(),
                &settings.context_paste,
                &self.images,
                is_en,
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
            let wrote_files = if item.item_type == "file-list"
                && !opts.plain_text_only
                && transformed.applied_rule.is_none()
            {
                if let Some(ref files) = item.files {
                    match write_clipboard_files(files) {
                        Ok(seq) => {
                            self.last_self_seq.store(seq, Ordering::SeqCst);
                            let joined = files.join("\n");
                            *self.last_format_hash.lock() = format_hash(&joined, None, None);
                            true
                        }
                        Err(_) => false,
                    }
                } else {
                    false
                }
            } else {
                false
            };
            if !wrote_files {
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
        let title = normalize_title(draft.title.as_deref());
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
            if title.is_some() {
                item.title = title;
            }
            item.pinned = item.pinned || draft.pinned;
            item.favorited = item.favorited || draft.favorited;
            let id = item.id.clone();
            list.insert(0, item);
            (id, false)
        } else {
            let id = uuid::Uuid::new_v4().to_string();
            let item = ClipboardItem {
                id: id.clone(),
                title,
                item_type: classify_content(&draft.content).to_string(),
                content: draft.content,
                html: None,
                rtf: None,
                has_html: false,
                has_rtf: false,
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
            if let Some(raw_title) = patch.title {
                item.title = normalize_title(Some(&raw_title));
            }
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
                    item.has_html = false;
                    item.has_rtf = false;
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
        let mut changed_item = None;
        if let Some(item) = list.iter_mut().find(|i| i.id == id) {
            item.pinned = !item.pinned;
            changed_item = Some(item.clone());
        }
        if let Some(ref updated) = changed_item {
            self.record_flag_updates_for_items(std::slice::from_ref(updated));
        }
        self.apply_retention_and_sync(list)
    }

    pub fn toggle_favorite(&self, id: &str) -> Vec<ClipboardItem> {
        let mut list = self.history.read().clone();
        let mut changed_item = None;
        if let Some(item) = list.iter_mut().find(|i| i.id == id) {
            item.favorited = !item.favorited;
            changed_item = Some(item.clone());
        }
        if let Some(ref updated) = changed_item {
            self.record_flag_updates_for_items(std::slice::from_ref(updated));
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
        let mut flag_changed = Vec::new();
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
            if patch.pinned.is_some() || patch.favorited.is_some() {
                flag_changed.push(item.clone());
            }
            if !extra_tags.is_empty() {
                let mut merged = item.tags.clone();
                merged.extend(extra_tags.clone());
                item.tags = normalize_tags(&merged);
            }
        }
        if !flag_changed.is_empty() {
            self.record_flag_updates_for_items(&flag_changed);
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
        self.record_tombstones_for_items(&deleted);
        DeleteItemsResult { history, deleted }
    }

    pub fn restore_items(&self, mut items: Vec<ClipboardItem>) -> Vec<ClipboardItem> {
        for item in &items {
            self.images.cancel_delete(item.image_path.as_deref());
        }
        let now_ms = chrono::Utc::now().timestamp_millis();
        let tombstones = self.load_sync_tombstones();
        // Force-bump timestamps so Undo defeats both local and any peer-held tombstones.
        bump_items_past_tombstones(&mut items, &tombstones, now_ms, true);
        self.clear_tombstones_for_items(&items);
        let mut merged = items;
        merged.extend(self.history.read().clone());
        let deduped = dedupe_history(merged);
        self.apply_retention_and_sync(deduped)
    }

    pub fn clear_history(&self, include_protected: bool) -> Vec<ClipboardItem> {
        let current = self.history.read().clone();
        let mut remaining = Vec::new();
        let mut cleared = Vec::new();
        for item in current {
            if include_protected || (!item.pinned && !item.favorited) {
                self.images.schedule_delete(item.image_path.as_deref(), 0);
                cleared.push(item);
            } else {
                remaining.push(item);
            }
        }
        self.record_tombstones_for_items(&cleared);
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
        let (mut imported, settings_patch) = parse_import_payload(&payload, &current_settings)?;
        let count = imported.len();
        if count == 0 {
            return Ok(ImportHistoryResult {
                history: self.get_history(),
                imported: 0,
            });
        }
        let now_ms = chrono::Utc::now().timestamp_millis();
        let tombstones = self.load_sync_tombstones();
        bump_items_past_tombstones(&mut imported, &tombstones, now_ms, false);
        self.clear_tombstones_for_items(&imported);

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
        let mut payload =
            migrate_legacy_dir(&legacy_dir, &options, &current_settings, &self.images)?;

        let imported_items = payload.items.len();
        let now_ms = chrono::Utc::now().timestamp_millis();
        let tombstones = self.load_sync_tombstones();
        bump_items_past_tombstones(&mut payload.items, &tombstones, now_ms, false);
        self.clear_tombstones_for_items(&payload.items);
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
            portable_mode: self.portable_mode,
        }
    }

    pub fn apply_redacted_image(
        &self,
        item_id: &str,
        regions: &[ImageMaskRegion],
        save_as_new: bool,
    ) -> Result<(Option<String>, Vec<ClipboardItem>), String> {
        let (image_path, orig_title, is_en) = {
            let guard = self.history.read();
            let item = guard
                .iter()
                .find(|i| i.id == item_id && i.item_type == "image")
                .ok_or_else(|| "Image record not found".to_string())?;
            let path = item
                .image_path
                .clone()
                .ok_or_else(|| "Image file path missing".to_string())?;
            let en = is_english_language(&self.settings.read().language);
            (path, item.title.clone(), en)
        };

        let raw_png = self
            .images
            .read_image_bytes(&image_path)
            .ok_or_else(|| "Failed to read cached image".to_string())?;
        let masked_png = apply_image_masks(&raw_png, regions)?;

        let seq = write_clipboard_image(&masked_png)?;
        self.last_self_seq.store(seq, Ordering::SeqCst);

        let mut new_item_id = None;
        if save_as_new {
            let saved = self.images.import_raw_image_bytes(&masked_png)?;
            *self.last_image_hash.lock() = saved.hash.clone();
            let now = chrono::Utc::now().timestamp_millis();
            let id = uuid::Uuid::new_v4().to_string();
            let suffix = if is_en {
                " (Redacted)"
            } else {
                "（已打码）"
            };
            let title = Some(match orig_title {
                Some(t) => normalize_title(Some(&format!("{t}{suffix}")))
                    .unwrap_or_else(|| suffix.trim().to_string()),
                None => {
                    if is_en {
                        "Redacted Screenshot".to_string()
                    } else {
                        "已打码截图".to_string()
                    }
                }
            });
            let mut list = self.history.read().clone();
            list.insert(
                0,
                ClipboardItem {
                    id: id.clone(),
                    title,
                    content: format!("[图片] {}", saved.hash),
                    html: None,
                    rtf: None,
                    has_html: false,
                    has_rtf: false,
                    item_type: "image".to_string(),
                    timestamp: now,
                    pinned: false,
                    favorited: false,
                    copy_count: 1,
                    first_timestamp: now,
                    copy_timestamps: vec![now],
                    workspace: None,
                    workspace_manual: false,
                    source_application: Some("ClipMaster".to_string()),
                    image_path: Some(saved.path),
                    files: None,
                    tags: Vec::new(),
                    ocr_text: None,
                },
            );
            let updated = self.apply_retention_impl(list, Some(std::slice::from_ref(&id)));
            new_item_id = Some(id);
            return Ok((new_item_id, updated));
        } else {
            // Update last_image_hash to avoid re-capturing our own masked output if clipboard listener echoes.
            let mut hasher = Sha256::new();
            hasher.update(&masked_png);
            let hash = format!("{:x}", hasher.finalize())[..24].to_string();
            *self.last_image_hash.lock() = hash;
        }

        Ok((new_item_id, self.get_history()))
    }

    pub fn export_cmbackup(
        &self,
        dest_path: &str,
        passphrase: &str,
        include_images: bool,
    ) -> Result<usize, String> {
        let items = self.get_history();
        let settings = self.get_settings();
        let blob = export_encrypted_backup_to_bytes(
            &items,
            &settings,
            &self.images,
            passphrase,
            include_images,
            DEFAULT_PBKDF2_ITERATIONS,
        )?;
        let path = std::path::Path::new(dest_path);
        if let Some(parent) = path.parent() {
            if !parent.as_os_str().is_empty() {
                std::fs::create_dir_all(parent)
                    .map_err(|e| format!("Failed to create backup directory: {e}"))?;
            }
        }
        std::fs::write(path, &blob).map_err(|e| format!("Failed to write backup file: {e}"))?;
        Ok(blob.len())
    }

    pub fn import_cmbackup(
        &self,
        src_path: &str,
        passphrase: &str,
        mode: &str,
    ) -> Result<ImportHistoryResult, String> {
        let size = std::fs::metadata(src_path)
            .map_err(|e| format!("Failed to stat backup file: {e}"))?
            .len();
        if size > MAX_CMBACKUP_FILE_BYTES {
            return Err(format!(
                "Backup file is too large ({size} bytes; max {MAX_CMBACKUP_FILE_BYTES})"
            ));
        }
        let blob =
            std::fs::read(src_path).map_err(|e| format!("Failed to read backup file: {e}"))?;
        let current_settings = self.get_settings();
        let mut decoded =
            import_encrypted_backup_from_bytes(&blob, passphrase, &current_settings, &self.images)?;
        let imported = decoded.items.len();
        let now_ms = chrono::Utc::now().timestamp_millis();
        let tombstones = self.load_sync_tombstones();
        bump_items_past_tombstones(&mut decoded.items, &tombstones, now_ms, false);
        self.clear_tombstones_for_items(&decoded.items);

        let merged = if mode == "replace" {
            dedupe_history(decoded.items)
        } else {
            let mut all = decoded.items;
            all.extend(self.history.read().clone());
            dedupe_history(all)
        };

        let _ = self.db.lock().save_settings(&decoded.settings);
        *self.ignored_regexes.write() = compile_ignored_regexes(&decoded.settings.ignored_patterns);
        *self.settings.write() = decoded.settings;

        let history = self.apply_retention_and_sync(merged);
        Ok(ImportHistoryResult { history, imported })
    }

    pub fn get_data_security_status(&self) -> DataSecurityStatus {
        DataSecurityStatus {
            available: cfg!(windows),
            active: self.dpapi_active,
            migrating: false,
        }
    }

    fn sync_key_path(&self) -> PathBuf {
        self.data_dir.join("sync.key")
    }

    fn has_sync_passphrase(&self) -> bool {
        self.sync_key_path().exists()
    }

    fn save_sync_passphrase(&self, passphrase: &str) -> Result<(), String> {
        let protected = dpapi_protect(passphrase.as_bytes())?;
        let key_path = self.sync_key_path();
        if let Some(parent) = key_path.parent() {
            std::fs::create_dir_all(parent)
                .map_err(|e| format!("Failed to create sync key dir: {e}"))?;
        }
        let tmp = key_path.with_extension("key.tmp");
        std::fs::write(&tmp, &protected)
            .map_err(|e| format!("Failed to write sync.key.tmp: {e}"))?;
        std::fs::rename(&tmp, &key_path).map_err(|e| format!("Failed to commit sync.key: {e}"))?;
        Ok(())
    }

    fn load_sync_passphrase(&self) -> Result<Option<Zeroizing<String>>, String> {
        let key_path = self.sync_key_path();
        if !key_path.exists() {
            return Ok(None);
        }
        let raw = std::fs::read(&key_path).map_err(|e| format!("Failed to read sync.key: {e}"))?;
        let plain = dpapi_unprotect(&raw)?;
        let text = String::from_utf8(plain.to_vec())
            .map_err(|e| format!("Invalid UTF-8 in sync.key: {e}"))?;
        Ok(Some(Zeroizing::new(text)))
    }

    fn delete_sync_passphrase(&self) {
        let _ = std::fs::remove_file(self.sync_key_path());
    }

    fn load_sync_flag_updates(&self) -> HashMap<String, SyncFlagState> {
        self.db
            .lock()
            .get_meta("sync_flag_updates")
            .and_then(|s| serde_json::from_str::<HashMap<String, SyncFlagState>>(&s).ok())
            .unwrap_or_default()
    }

    fn save_sync_flag_updates(&self, map: &HashMap<String, SyncFlagState>) {
        if let Ok(json) = serde_json::to_string(map) {
            let _ = self.db.lock().set_meta("sync_flag_updates", &json);
        }
    }

    fn record_flag_updates_for_items(&self, items: &[ClipboardItem]) {
        if items.is_empty() {
            return;
        }
        let now_ms = chrono::Utc::now().timestamp_millis();
        let mut map = self.load_sync_flag_updates();
        for item in items {
            map.insert(
                compute_dedupe_hash(item),
                SyncFlagState {
                    pinned: item.pinned,
                    favorited: item.favorited,
                    updated_at: now_ms,
                },
            );
        }
        prune_flag_updates(&mut map, now_ms);
        self.save_sync_flag_updates(&map);
    }

    fn load_sync_tombstones(&self) -> HashMap<String, i64> {
        self.db
            .lock()
            .get_meta("sync_tombstones")
            .and_then(|s| serde_json::from_str::<HashMap<String, i64>>(&s).ok())
            .unwrap_or_default()
    }

    fn save_sync_tombstones(&self, map: &HashMap<String, i64>) {
        if let Ok(json) = serde_json::to_string(map) {
            let _ = self.db.lock().set_meta("sync_tombstones", &json);
        }
    }

    fn record_tombstones_for_items(&self, items: &[ClipboardItem]) {
        if items.is_empty() {
            return;
        }
        let now_ms = chrono::Utc::now().timestamp_millis();
        let mut map = self.load_sync_tombstones();
        let mut restored = self.restored_during_sync.lock();
        for item in items {
            let h = compute_dedupe_hash(item);
            restored.remove(&h);
            map.insert(h, now_ms);
        }
        drop(restored);
        prune_tombstones(&mut map, now_ms);
        self.save_sync_tombstones(&map);
    }

    fn clear_tombstones_for_items(&self, items: &[ClipboardItem]) {
        if items.is_empty() {
            return;
        }
        let mut map = self.load_sync_tombstones();
        let mut restored = self.restored_during_sync.lock();
        let mut changed = false;
        for item in items {
            let h = compute_dedupe_hash(item);
            restored.insert(h.clone());
            if map.remove(&h).is_some() {
                changed = true;
            }
        }
        drop(restored);
        if changed {
            self.save_sync_tombstones(&map);
        }
    }

    pub fn get_sync_status(&self) -> FolderSyncStatus {
        let cfg = self.get_settings().folder_sync;
        let has_passphrase = self.has_sync_passphrase();
        let rt = self.sync_runtime.lock();
        FolderSyncStatus {
            enabled: cfg.enabled,
            sync_dir: cfg.sync_dir,
            device_id: cfg.device_id,
            scope: cfg.scope,
            interval_minutes: cfg.interval_minutes,
            has_passphrase,
            last_sync_at: rt.last_sync_at,
            last_error: rt.last_error.clone(),
            remote_devices: rt.remote_devices,
            synced_items: rt.synced_items,
        }
    }

    /// Validate the sync directory and passphrase by completing an initial sync
    /// cycle BEFORE persisting `sync.key` or `settings.folder_sync.enabled = true`.
    pub fn configure_and_sync_folder(
        &self,
        sync_dir: String,
        passphrase: Option<String>,
        scope: String,
        interval_minutes: u32,
    ) -> Result<(FolderSyncStatus, bool), String> {
        let trimmed = sync_dir.trim();
        if trimmed.is_empty() {
            return Err("Sync directory is required".to_string());
        }
        std::fs::create_dir_all(trimmed)
            .map_err(|e| format!("Failed to access sync directory: {e}"))?;

        let new_passphrase = match passphrase.filter(|s| !s.trim().is_empty()) {
            Some(p) => {
                if p.chars().count() < MIN_PASSPHRASE_CHARS {
                    return Err(format!(
                        "Sync passphrase must be at least {MIN_PASSPHRASE_CHARS} characters"
                    ));
                }
                Some(Zeroizing::new(p))
            }
            None => None,
        };
        let active_pass = match new_passphrase.as_ref() {
            Some(p) => p.clone(),
            None => self
                .load_sync_passphrase()?
                .ok_or_else(|| "Sync passphrase is required".to_string())?,
        };

        let mut candidate = self.settings.read().clone();
        candidate.folder_sync.enabled = true;
        candidate.folder_sync.sync_dir = trimmed.to_string();
        if candidate.folder_sync.device_id.is_empty() {
            candidate.folder_sync.device_id =
                uuid::Uuid::new_v4().simple().to_string()[..12].to_string();
        }
        candidate.folder_sync.scope = if scope == "all-text" {
            "all-text".to_string()
        } else {
            "favorites-and-templates".to_string()
        };
        candidate.folder_sync.interval_minutes = interval_minutes.clamp(1, 1440);
        let candidate = candidate.sanitize();

        if self
            .sync_in_progress
            .compare_exchange(false, true, Ordering::SeqCst, Ordering::SeqCst)
            .is_err()
        {
            return Err("Another sync cycle is currently running; please retry".to_string());
        }
        let _guard = SyncInProgressGuard(&self.sync_in_progress);
        self.restored_during_sync.lock().clear();

        let local_history = self.history.read().clone();
        let local_tombstones = self.load_sync_tombstones();
        let local_flags = self.load_sync_flag_updates();
        let now_ms = chrono::Utc::now().timestamp_millis();
        let sync_path = Path::new(&candidate.folder_sync.sync_dir);
        let cycle_cfg = SyncCycleConfig {
            sync_dir: sync_path,
            device_id: &candidate.folder_sync.device_id,
            scope: &candidate.folder_sync.scope,
            passphrase: &active_pass,
            iterations: DEFAULT_PBKDF2_ITERATIONS,
            now_ms,
            last_written_fingerprint: None,
        };
        let outcome =
            run_folder_sync_cycle(&cycle_cfg, &local_history, &local_tombstones, &local_flags)?;

        // Initial sync succeeded — now commit sync.key and settings atomically.
        if let Some(p) = new_passphrase.as_ref() {
            self.save_sync_passphrase(p)?;
        }
        self.db.lock().save_settings(&candidate)?;
        *self.settings.write() = candidate.clone();

        let restored_set = std::mem::take(&mut *self.restored_during_sync.lock());
        let (final_tombstones, had_concurrent_restore) = merge_post_sync_tombstones(
            self.load_sync_tombstones(),
            outcome.merged_tombstones,
            &restored_set,
            now_ms,
        );
        self.save_sync_tombstones(&final_tombstones);

        let mut final_flags = self.load_sync_flag_updates();
        for (hash, f) in outcome.merged_flag_updates {
            let replace = match final_flags.get(&hash) {
                Some(cur) => f.updated_at > cur.updated_at,
                None => true,
            };
            if replace {
                final_flags.insert(hash, f);
            }
        }
        prune_flag_updates(&mut final_flags, now_ms);
        self.save_sync_flag_updates(&final_flags);

        if outcome.changed {
            let mut combined = outcome.merged_history;
            combined.extend(self.history.read().clone());
            let mut final_list: Vec<ClipboardItem> = dedupe_history(combined)
                .into_iter()
                .filter(|item| {
                    let h = compute_dedupe_hash(item);
                    match final_tombstones.get(&h) {
                        Some(&deleted_at) => item.timestamp > deleted_at,
                        None => true,
                    }
                })
                .map(|mut item| {
                    let h = compute_dedupe_hash(&item);
                    if let Some(flag) = final_flags.get(&h) {
                        item.pinned = flag.pinned;
                        item.favorited = flag.favorited;
                    }
                    item
                })
                .collect();
            final_list.sort_by(|a, b| {
                b.pinned
                    .cmp(&a.pinned)
                    .then_with(|| b.favorited.cmp(&a.favorited))
                    .then_with(|| b.timestamp.cmp(&a.timestamp))
            });
            self.apply_retention_and_sync(final_list);
        }

        let (synced_items, final_fp) = if had_concurrent_restore {
            let latest_history = self.history.read().clone();
            let count = write_local_device_snapshot(
                &cycle_cfg,
                &latest_history,
                &final_tombstones,
                &final_flags,
            )?;
            let filtered = crate::storage::folder_sync::filter_items_for_sync(
                &latest_history,
                cycle_cfg.scope,
            );
            let fp = crate::storage::folder_sync::compute_snapshot_fingerprint(
                &filtered,
                &final_tombstones,
                &final_flags,
            );
            (count, fp)
        } else {
            (outcome.synced_items, outcome.outbound_fingerprint)
        };

        let remote_mtime = latest_remote_mtime(sync_path, &candidate.folder_sync.device_id);
        {
            let mut rt = self.sync_runtime.lock();
            rt.last_sync_at = Some(now_ms);
            rt.last_error = None;
            rt.remote_devices = outcome.remote_devices;
            rt.synced_items = synced_items;
            rt.last_remote_mtime = remote_mtime;
            rt.last_check_at = Some(std::time::Instant::now());
            rt.last_written_fingerprint = Some(final_fp);
        }
        Ok((self.get_sync_status(), outcome.changed))
    }

    pub fn disable_folder_sync(&self, clear_passphrase: bool) -> Result<FolderSyncStatus, String> {
        let mut next = self.settings.read().clone();
        next.folder_sync.enabled = false;
        self.db.lock().save_settings(&next)?;
        *self.settings.write() = next;
        if clear_passphrase {
            self.delete_sync_passphrase();
        }
        {
            let mut rt = self.sync_runtime.lock();
            rt.last_error = None;
            rt.last_remote_mtime = None;
            rt.last_written_fingerprint = None;
        }
        Ok(self.get_sync_status())
    }

    pub fn run_folder_sync(&self) -> Result<(FolderSyncStatus, bool), String> {
        if self
            .sync_in_progress
            .compare_exchange(false, true, Ordering::SeqCst, Ordering::SeqCst)
            .is_err()
        {
            return Ok((self.get_sync_status(), false));
        }
        let _guard = SyncInProgressGuard(&self.sync_in_progress);
        self.restored_during_sync.lock().clear();

        let cfg = self.get_settings().folder_sync;
        if !cfg.enabled || cfg.sync_dir.is_empty() || cfg.device_id.is_empty() {
            return Err("Folder sync is not enabled".to_string());
        }
        let pass = self
            .load_sync_passphrase()?
            .ok_or_else(|| "Sync passphrase not configured".to_string())?;
        let prev_fp = self.sync_runtime.lock().last_written_fingerprint.clone();

        // Snapshot state before doing filesystem I/O or PBKDF2 so no locks are held across I/O.
        let local_history = self.history.read().clone();
        let local_tombstones = self.load_sync_tombstones();
        let local_flags = self.load_sync_flag_updates();
        let now_ms = chrono::Utc::now().timestamp_millis();
        let sync_path = Path::new(&cfg.sync_dir);

        let cycle_cfg = SyncCycleConfig {
            sync_dir: sync_path,
            device_id: &cfg.device_id,
            scope: &cfg.scope,
            passphrase: &pass,
            iterations: DEFAULT_PBKDF2_ITERATIONS,
            now_ms,
            last_written_fingerprint: prev_fp.as_deref(),
        };
        let outcome = match run_folder_sync_cycle(
            &cycle_cfg,
            &local_history,
            &local_tombstones,
            &local_flags,
        ) {
            Ok(out) => out,
            Err(e) => {
                let mut rt = self.sync_runtime.lock();
                rt.last_error = Some(e.clone());
                rt.last_check_at = Some(std::time::Instant::now());
                return Err(e);
            }
        };

        // Re-merge tombstones while honoring any Undo (`restore_items`) performed in flight.
        let restored_set = std::mem::take(&mut *self.restored_during_sync.lock());
        let (final_tombstones, had_concurrent_restore) = merge_post_sync_tombstones(
            self.load_sync_tombstones(),
            outcome.merged_tombstones,
            &restored_set,
            now_ms,
        );
        self.save_sync_tombstones(&final_tombstones);

        let mut final_flags = self.load_sync_flag_updates();
        for (hash, f) in outcome.merged_flag_updates {
            let replace = match final_flags.get(&hash) {
                Some(cur) => f.updated_at > cur.updated_at,
                None => true,
            };
            if replace {
                final_flags.insert(hash, f);
            }
        }
        prune_flag_updates(&mut final_flags, now_ms);
        self.save_sync_flag_updates(&final_flags);

        if outcome.changed {
            let mut combined = outcome.merged_history;
            combined.extend(self.history.read().clone());
            let mut final_list: Vec<ClipboardItem> = dedupe_history(combined)
                .into_iter()
                .filter(|item| {
                    let h = compute_dedupe_hash(item);
                    match final_tombstones.get(&h) {
                        Some(&deleted_at) => item.timestamp > deleted_at,
                        None => true,
                    }
                })
                .map(|mut item| {
                    let h = compute_dedupe_hash(&item);
                    if let Some(flag) = final_flags.get(&h) {
                        item.pinned = flag.pinned;
                        item.favorited = flag.favorited;
                    }
                    item
                })
                .collect();
            final_list.sort_by(|a, b| {
                b.pinned
                    .cmp(&a.pinned)
                    .then_with(|| b.favorited.cmp(&a.favorited))
                    .then_with(|| b.timestamp.cmp(&a.timestamp))
            });
            self.apply_retention_and_sync(final_list);
        }

        // Immediately rewrite own snapshot when a concurrent Undo happened so peers
        // never ingest the stale tombstone written before Undo finished.
        let (synced_items, final_fp) = if had_concurrent_restore {
            let latest_history = self.history.read().clone();
            let count = write_local_device_snapshot(
                &cycle_cfg,
                &latest_history,
                &final_tombstones,
                &final_flags,
            )?;
            let filtered = crate::storage::folder_sync::filter_items_for_sync(
                &latest_history,
                cycle_cfg.scope,
            );
            let fp = crate::storage::folder_sync::compute_snapshot_fingerprint(
                &filtered,
                &final_tombstones,
                &final_flags,
            );
            (count, fp)
        } else {
            (outcome.synced_items, outcome.outbound_fingerprint)
        };

        let remote_mtime = latest_remote_mtime(sync_path, &cfg.device_id);
        {
            let mut rt = self.sync_runtime.lock();
            rt.last_sync_at = Some(now_ms);
            rt.last_error = None;
            rt.remote_devices = outcome.remote_devices;
            rt.synced_items = synced_items;
            rt.last_remote_mtime = remote_mtime;
            rt.last_check_at = Some(std::time::Instant::now());
            rt.last_written_fingerprint = Some(final_fp);
        }

        Ok((self.get_sync_status(), outcome.changed))
    }

    pub fn run_folder_sync_if_due(&self) -> Option<Vec<ClipboardItem>> {
        let cfg = self.get_settings().folder_sync;
        if !cfg.enabled
            || cfg.sync_dir.is_empty()
            || cfg.device_id.is_empty()
            || !self.has_sync_passphrase()
        {
            return None;
        }
        let remote_mtime = latest_remote_mtime(Path::new(&cfg.sync_dir), &cfg.device_id);
        let due = {
            let rt = self.sync_runtime.lock();
            match rt.last_check_at {
                None => true,
                Some(last) => {
                    remote_mtime != rt.last_remote_mtime
                        || last.elapsed()
                            >= std::time::Duration::from_secs(
                                (cfg.interval_minutes.max(1) as u64) * 60,
                            )
                }
            }
        };
        if !due {
            return None;
        }
        match self.run_folder_sync() {
            Ok((_, true)) => Some(self.get_history_summaries()),
            _ => None,
        }
    }
}

#[cfg(test)]
mod tests {
    use super::{dedupe_history, resolve_data_dir_from};
    use crate::models::ClipboardItem;

    fn item(id: &str, content: &str, ts: i64) -> ClipboardItem {
        ClipboardItem {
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

    #[test]
    fn resolve_data_dir_detects_portable_triggers() {
        let base = std::env::temp_dir().join(format!("cm-port-test-{}", uuid::Uuid::new_v4()));
        let exe_dir = base.join("app");
        let default_dir = base.join("appdata");
        std::fs::create_dir_all(&exe_dir).unwrap();

        let (d0, p0) = resolve_data_dir_from(Some(&exe_dir), false, default_dir.clone());
        assert!(!p0);
        assert_eq!(d0, default_dir);

        let (d1, p1) = resolve_data_dir_from(Some(&exe_dir), true, default_dir.clone());
        assert!(p1);
        assert_eq!(d1, exe_dir.join("portable-data"));

        std::fs::write(exe_dir.join("portable.flag"), b"").unwrap();
        let (d2, p2) = resolve_data_dir_from(Some(&exe_dir), false, default_dir.clone());
        assert!(p2);
        assert_eq!(d2, exe_dir.join("portable-data"));

        std::fs::remove_file(exe_dir.join("portable.flag")).unwrap();
        std::fs::create_dir_all(exe_dir.join("portable-data")).unwrap();
        let (d3, p3) = resolve_data_dir_from(Some(&exe_dir), false, default_dir);
        assert!(p3);
        assert_eq!(d3, exe_dir.join("portable-data"));

        let _ = std::fs::remove_dir_all(&base);
    }

    #[test]
    fn clipboard_item_to_summary_strips_large_rich_text_and_keeps_flags() {
        use crate::models::MAX_SUMMARY_RICH_BYTES;

        let mut large = item("large", "plain preview", 100);
        large.html = Some("x".repeat(MAX_SUMMARY_RICH_BYTES + 10));
        large.rtf = Some("y".repeat(MAX_SUMMARY_RICH_BYTES + 10));
        let large_summary = large.to_summary();
        assert!(large_summary.has_html);
        assert!(large_summary.has_rtf);
        assert!(large_summary.html.is_none());
        assert!(large_summary.rtf.is_none());

        let mut small = item("small", "plain preview", 200);
        small.html = Some("<b>hi</b>".to_string());
        small.rtf = Some(r"{\rtf1 hi}".to_string());
        let small_summary = small.to_summary();
        assert!(small_summary.has_html);
        assert!(small_summary.has_rtf);
        assert_eq!(small_summary.html.as_deref(), Some("<b>hi</b>"));
        assert_eq!(small_summary.rtf.as_deref(), Some(r"{\rtf1 hi}"));
    }

    #[test]
    fn post_sync_tombstone_merge_respects_concurrent_undo() {
        use super::merge_post_sync_tombstones;
        use std::collections::{HashMap, HashSet};

        let mut current_db = HashMap::new();
        current_db.insert("kept_deleted".to_string(), 5000);

        let mut incoming = HashMap::new();
        incoming.insert("undone_hash".to_string(), 4000);
        incoming.insert("remote_deleted".to_string(), 4500);

        let mut restored = HashSet::new();
        restored.insert("undone_hash".to_string());

        let (merged, skipped) = merge_post_sync_tombstones(current_db, incoming, &restored, 6000);
        assert!(skipped);
        assert!(!merged.contains_key("undone_hash"));
        assert_eq!(merged.get("kept_deleted"), Some(&5000));
        assert_eq!(merged.get("remote_deleted"), Some(&4500));
    }

    #[test]
    fn bump_items_past_tombstones_defeats_peer_tombstones_for_undo_and_backup_import() {
        use super::bump_items_past_tombstones;
        use crate::storage::db::compute_dedupe_hash;
        use std::collections::HashMap;

        let mut undo_item = item("u1", "restored by undo", 1000);
        let import_victim = item("b1", "previously deleted backup item", 1000);
        let import_untouched = item("b2", "never deleted backup item", 1000);

        let mut tombs = HashMap::new();
        tombs.insert(compute_dedupe_hash(&import_victim), 5000);

        // Undo force-bumps even when local tombstone map doesn't contain a peer's tombstone yet.
        bump_items_past_tombstones(std::slice::from_mut(&mut undo_item), &tombs, 6000, true);
        assert_eq!(undo_item.timestamp, 6000);

        // Backup import bumps only entries defeated by an existing tombstone.
        let mut imported = vec![import_victim, import_untouched];
        bump_items_past_tombstones(&mut imported, &tombs, 4000, false);
        assert_eq!(imported[0].timestamp, 5001);
        assert_eq!(imported[1].timestamp, 1000);
    }
}
