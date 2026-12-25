mod backup;
mod clipboard;
mod items;
mod privacy;
mod sync;

use crate::core::classifier::{classify_content, is_verification_code, retain_history_arcs};
use crate::core::context_paste::transform_for_target;
use crate::core::image_pipeline::{apply_image_masks, ImagePipeline};
use crate::core::paste_queue::{PasteQueueEntry, PasteQueueManager};
use crate::core::privacy::{
    compile_ignored_regexes, is_sensitive_content, local_date_key, matches_blocked_application,
    matches_blocked_domain, matches_blocked_window_title,
};
use crate::core::template::{has_template_variables, render_template, render_template_with_inputs};
use crate::core::transforms::clean_tracking_url;
use crate::models::{
    is_english_language, normalize_tags, normalize_title, normalize_trigger_keyword,
    normalize_workspace, AppLockStatus, BatchUpdateItemPatch, ClipboardClearStatus, ClipboardItem,
    ClipboardItemDraft, ContextPasteNotice, CopyOptions, CreateItemResult, DataSecurityStatus,
    DeleteItemsResult, FolderSyncStatus, HistoryDelta, HotkeyStatus, ImageCacheCleanupResult,
    ImageMaskRegion, ImportHistoryResult, LegacyImportOptions, LegacyImportResult,
    LegacyInspectResult, PinnedCardPayload, PrivacyState, Settings, StorageHealth, SyncDeviceInfo,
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
    delete_sync_device_snapshot, list_sync_devices, prune_flag_updates, prune_tombstones,
    remote_sync_state_fingerprint, run_folder_sync_cycle, write_local_device_snapshot,
    SyncCycleConfig, SyncFlagState,
};
use crate::storage::legacy_migrator::{default_legacy_dir, inspect_legacy_dir, migrate_legacy_dir};
use crate::storage::vault_crypto::{
    generate_vault_dek, unwrap_dek_with_dpapi, unwrap_dek_with_pin, wrap_dek_with_dpapi,
    wrap_dek_with_pin, VaultCipher,
};
use crate::win32::auth::{
    check_windows_hello_available, hash_pin, verify_pin, verify_windows_hello,
};
use crate::win32::clipboard_monitor::{
    clear_system_clipboard_if_seq, current_sequence_number, read_clipboard_snapshot,
    write_clipboard_files, write_clipboard_image, write_clipboard_text,
};
use crate::win32::dpapi::{dpapi_protect, dpapi_unprotect};
use crate::win32::folder_watch::FolderWatcherHandle;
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
    pub last_remote_state_sig: Option<String>,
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

pub fn summarize_history_arcs(items: &[Arc<ClipboardItem>]) -> Vec<ClipboardItem> {
    items
        .iter()
        .filter(|i| !i.vault)
        .map(|i| i.to_summary())
        .collect()
}

pub fn summarize_history(items: &[ClipboardItem]) -> Vec<ClipboardItem> {
    items
        .iter()
        .filter(|i| !i.vault)
        .map(ClipboardItem::to_summary)
        .collect()
}

/// Pre-lowercased in-memory search record so `search_history_ids` never calls
/// `.to_lowercase()` across the full history on every keystroke.
#[derive(Debug, Clone)]
pub struct PreNormalizedItem {
    pub id: String,
    pub content: String,
    pub title: String,
    pub ocr_text: String,
    pub workspace: String,
    pub source_application: String,
    pub source_url: String,
    pub source_window_title: String,
    pub tags: Vec<String>,
    pub tags_joined: String,
    pub trigger_keyword: String,
    pub item_type: String,
    pub timestamp: i64,
    pub pinned: bool,
    pub favorited: bool,
    pub vault: bool,
    pub has_image: bool,
    pub has_ocr: bool,
    pub has_html: bool,
    pub has_rtf: bool,
    pub has_files: bool,
    pub has_template: bool,
}

impl PreNormalizedItem {
    pub fn from_item(item: &ClipboardItem) -> Self {
        let tags: Vec<String> = item.tags.iter().map(|t| t.to_lowercase()).collect();
        let tags_joined = tags.join(" ");
        Self {
            id: item.id.clone(),
            content: item.content.to_lowercase(),
            title: item
                .title
                .as_deref()
                .map(str::to_lowercase)
                .unwrap_or_default(),
            ocr_text: item
                .ocr_text
                .as_deref()
                .map(str::to_lowercase)
                .unwrap_or_default(),
            workspace: item
                .workspace
                .as_deref()
                .map(str::to_lowercase)
                .unwrap_or_default(),
            source_application: item
                .source_application
                .as_deref()
                .map(str::to_lowercase)
                .unwrap_or_default(),
            source_url: item
                .source_url
                .as_deref()
                .map(str::to_lowercase)
                .unwrap_or_default(),
            source_window_title: item
                .source_window_title
                .as_deref()
                .map(str::to_lowercase)
                .unwrap_or_default(),
            tags,
            tags_joined,
            trigger_keyword: item
                .trigger_keyword
                .as_deref()
                .map(str::to_lowercase)
                .unwrap_or_default(),
            item_type: item.item_type.to_lowercase(),
            timestamp: item.timestamp,
            pinned: item.pinned,
            favorited: item.favorited,
            vault: item.vault,
            has_image: item.image_path.is_some(),
            has_ocr: item.ocr_text.as_ref().is_some_and(|s| !s.trim().is_empty()),
            has_html: item.has_html || item.html.as_ref().is_some_and(|s| !s.is_empty()),
            has_rtf: item.has_rtf || item.rtf.as_ref().is_some_and(|s| !s.is_empty()),
            has_files: item.files.as_ref().is_some_and(|f| !f.is_empty()),
            has_template: has_template_variables(&item.content),
        }
    }
}

pub fn build_search_index(items: &[Arc<ClipboardItem>]) -> HashMap<String, PreNormalizedItem> {
    items
        .iter()
        .map(|it| (it.id.clone(), PreNormalizedItem::from_item(it)))
        .collect()
}

#[derive(Debug, Clone)]
pub struct AppLockRuntime {
    pub app_locked: bool,
    pub vault_unlocked: bool,
    pub last_activity_ms: i64,
    pub failed_pin_attempts: u32,
    pub pin_cooldown_until_ms: i64,
}

impl Default for AppLockRuntime {
    fn default() -> Self {
        Self {
            app_locked: false,
            vault_unlocked: true,
            last_activity_ms: chrono::Utc::now().timestamp_millis(),
            failed_pin_attempts: 0,
            pin_cooldown_until_ms: 0,
        }
    }
}

#[derive(Debug, Clone)]
pub struct PrivacyRuntime {
    pub pause_mode: Option<String>,
    pub pause_until: i64,
    pub paused_workspace: Option<String>,
    pub paused_application_key: Option<String>,
    pub protected_date: String,
    pub protected_today: u64,
    pub pending_clear_seq: u32,
    pub pending_clear_at: i64,
    pub pending_clear_reason: Option<String>,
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
            pending_clear_seq: 0,
            pending_clear_at: 0,
            pending_clear_reason: None,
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
    pub history: RwLock<Vec<Arc<ClipboardItem>>>,
    pub search_index: RwLock<HashMap<String, PreNormalizedItem>>,
    pub vault_cipher: RwLock<Option<VaultCipher>>,
    pub settings: RwLock<Settings>,
    pub ignored_regexes: RwLock<Vec<Regex>>,
    pub privacy: RwLock<PrivacyRuntime>,
    pub lock_runtime: RwLock<AppLockRuntime>,
    pub pin_verify_lock: Mutex<()>,
    pub folder_watcher: Mutex<Option<FolderWatcherHandle>>,
    pub sync_wake: Arc<(std::sync::Mutex<bool>, std::sync::Condvar)>,
    pub hotkey_status: RwLock<HotkeyStatus>,
    pub view_mode: RwLock<String>,
    pub last_quick_pos: Mutex<Option<(i32, i32)>>,
    pub capture_snapshot: Mutex<Option<crate::win32::screen_capture::ScreenCaptureSnapshot>>,
    pub capture_restore_main: AtomicBool,
    pub pinned_cards: RwLock<HashMap<String, PinnedCardPayload>>,
    pub lan_transfer: crate::core::lan_transfer::LanTransferManager,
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

    let mut map: HashMap<(String, bool), ClipboardItem> = HashMap::new();
    for item in sorted {
        let key = (compute_dedupe_hash(&item), item.vault);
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
            if existing.trigger_keyword.is_none() && item.trigger_keyword.is_some() {
                existing.trigger_keyword = item.trigger_keyword;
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
            if existing.source_url.is_none() && item.source_url.is_some() {
                existing.source_url = item.source_url;
            }
            if existing.source_window_title.is_none() && item.source_window_title.is_some() {
                existing.source_window_title = item.source_window_title;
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
        let has_vault_wrap = db
            .get_meta("vault_dek_pin_wrap")
            .is_some_and(|s| !s.is_empty());
        let raw_history = if has_vault_wrap {
            db.load_public_items().unwrap_or_default()
        } else {
            db.load_all_items().unwrap_or_default()
        };
        let now = chrono::Utc::now().timestamp_millis();
        let wrapped_raw: Vec<Arc<ClipboardItem>> = dedupe_history(raw_history)
            .into_iter()
            .map(Arc::new)
            .collect();
        let (history, startup_removed) = retain_history_arcs(
            wrapped_raw,
            settings.max_history,
            settings.auto_delete_days,
            settings.verification_code_ttl_minutes,
            now,
        );
        let search_index = build_search_index(&history);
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
            capture_ocr_hotkey: settings.capture_ocr_hotkey.clone(),
            capture_ocr_hotkey_active: false,
            is_coexistence_mode: settings.hotkey.to_lowercase().starts_with("alt+"),
            conflict_message: None,
        };

        let foreground = ForegroundTracker::start(on_foreground_change);

        // Baseline current clipboard sequence so startup doesn't duplicate already-copied item
        let init_seq = current_sequence_number();

        let initial_quick_pos = settings.last_quick_x.zip(settings.last_quick_y);
        let init_lock = if settings.app_lock_enabled {
            AppLockRuntime {
                app_locked: !settings.app_lock_vault_only,
                vault_unlocked: false,
                last_activity_ms: now,
                failed_pin_attempts: 0,
                pin_cooldown_until_ms: 0,
            }
        } else {
            AppLockRuntime {
                last_activity_ms: now,
                ..Default::default()
            }
        };

        Ok(Self {
            data_dir,
            db: Mutex::new(db),
            images,
            foreground,
            paste_queue: PasteQueueManager::new(),
            ocr_worker: RwLock::new(None),
            history: RwLock::new(history),
            search_index: RwLock::new(search_index),
            vault_cipher: RwLock::new(None),
            settings: RwLock::new(settings),
            ignored_regexes: RwLock::new(ignored_regexes),
            privacy: RwLock::new(PrivacyRuntime {
                protected_date: today,
                protected_today: saved_count,
                ..Default::default()
            }),
            lock_runtime: RwLock::new(init_lock),
            pin_verify_lock: Mutex::new(()),
            folder_watcher: Mutex::new(None),
            sync_wake: Arc::new((std::sync::Mutex::new(false), std::sync::Condvar::new())),
            hotkey_status: RwLock::new(hotkey_status),
            view_mode: RwLock::new("library".to_string()),
            last_quick_pos: Mutex::new(initial_quick_pos),
            capture_snapshot: Mutex::new(None),
            capture_restore_main: AtomicBool::new(false),
            pinned_cards: RwLock::new(HashMap::new()),
            lan_transfer: crate::core::lan_transfer::LanTransferManager::new(),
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

    pub fn is_full_app_locked(&self) -> bool {
        let s = self.settings.read();
        s.app_lock_enabled && !s.app_lock_vault_only && self.lock_runtime.read().app_locked
    }

    pub fn is_vault_accessible(&self) -> bool {
        !self.settings.read().app_lock_enabled || self.lock_runtime.read().vault_unlocked
    }

    pub fn has_vault_crypto(&self) -> bool {
        self.db
            .lock()
            .get_meta("vault_dek_pin_wrap")
            .is_some_and(|s| !s.is_empty())
    }

    pub fn current_vault_cipher(&self) -> Option<VaultCipher> {
        self.vault_cipher.read().clone()
    }

    pub fn hydrate_item_if_lazy(&self, item: &mut ClipboardItem) {
        if !item.rich_lazy {
            return;
        }
        let vc = if item.vault {
            self.current_vault_cipher()
        } else {
            None
        };
        if let Ok((html, rtf)) = self.db.lock().load_item_rich_fields(&item.id, vc.as_ref()) {
            item.html = html;
            item.rtf = rtf;
            item.has_html = item.has_html || item.html.as_ref().is_some_and(|h| !h.is_empty());
            item.has_rtf = item.has_rtf || item.rtf.as_ref().is_some_and(|r| !r.is_empty());
            item.rich_lazy = false;
        }
    }

    pub fn get_history(&self) -> Vec<ClipboardItem> {
        self.history.read().iter().map(|a| (**a).clone()).collect()
    }

    pub fn get_history_hydrated(&self) -> Vec<ClipboardItem> {
        let items: Vec<ClipboardItem> = self.history.read().iter().map(|a| (**a).clone()).collect();
        let mut out = Vec::with_capacity(items.len());
        for mut item in items {
            self.hydrate_item_if_lazy(&mut item);
            out.push(item);
        }
        out
    }

    pub fn get_public_history(&self) -> Vec<ClipboardItem> {
        if self.is_full_app_locked() {
            return Vec::new();
        }
        self.history
            .read()
            .iter()
            .filter(|i| !i.vault)
            .map(|a| (**a).clone())
            .collect()
    }

    pub fn get_public_history_hydrated(&self) -> Vec<ClipboardItem> {
        if self.is_full_app_locked() {
            return Vec::new();
        }
        let items: Vec<ClipboardItem> = self
            .history
            .read()
            .iter()
            .filter(|i| !i.vault)
            .map(|a| (**a).clone())
            .collect();
        let mut out = Vec::with_capacity(items.len());
        for mut item in items {
            self.hydrate_item_if_lazy(&mut item);
            out.push(item);
        }
        out
    }

    pub fn get_history_summaries(&self) -> Vec<ClipboardItem> {
        if self.is_full_app_locked() {
            return Vec::new();
        }
        self.history
            .read()
            .iter()
            .filter(|i| !i.vault)
            .map(|i| i.to_summary())
            .collect()
    }

    pub fn get_vault_items_summaries(&self) -> Result<Vec<ClipboardItem>, String> {
        if !self.is_vault_accessible() {
            return Err("Vault is locked".to_string());
        }
        self.touch_activity();
        Ok(self
            .history
            .read()
            .iter()
            .filter(|i| i.vault)
            .map(|i| i.to_summary())
            .collect())
    }

    pub fn get_item_detail(&self, id: &str) -> Option<ClipboardItem> {
        if self.is_full_app_locked() {
            return None;
        }
        let mut item = self
            .history
            .read()
            .iter()
            .find(|i| i.id == id)
            .map(|a| (**a).clone())?;
        if item.vault && !self.is_vault_accessible() {
            return None;
        }
        self.hydrate_item_if_lazy(&mut item);
        self.touch_activity();
        Some(item)
    }

    pub fn mark_self_seq(&self, seq: u32) {
        self.last_self_seq.store(seq, Ordering::SeqCst);
    }

    /// Insert an externally captured non-vault item (e.g. LAN transfer image) and persist.
    pub fn insert_external_item(&self, item: ClipboardItem) -> HistoryDelta {
        let id = item.id.clone();
        let mut list = self.history.read().clone();
        list.insert(0, Arc::new(item));
        let (_, delta) = self.apply_retention_impl(list, Some(std::slice::from_ref(&id)), &[]);
        delta
    }

    pub fn get_settings(&self) -> Settings {
        self.settings.read().clone()
    }

    pub fn search_history_ids(&self, query: &str, limit: Option<usize>) -> Vec<String> {
        if self.is_full_app_locked() {
            return Vec::new();
        }
        self.touch_activity();
        enum ParsedTok {
            Free(String),
            Tag(String),
            Type(String),
            Workspace(String),
            App(String),
            Domain(String),
            Url(String),
            Flag(String),
            After(i64),
            Before(i64),
            Regex(regex::Regex),
        }
        fn parse_time_bound(raw: &str, is_end: bool) -> Option<i64> {
            let s = raw.trim().to_ascii_lowercase();
            let now = chrono::Utc::now().timestamp_millis();
            if s == "today" {
                let start = chrono::Local::now()
                    .date_naive()
                    .and_hms_opt(0, 0, 0)?
                    .and_local_timezone(chrono::Local)
                    .single()?;
                return Some(start.timestamp_millis());
            }
            if s == "week" {
                return Some(now - 7 * 86_400_000);
            }
            if let Some(num) = s.strip_suffix('d') {
                if let Ok(n) = num.parse::<i64>() {
                    return Some(now - n.clamp(1, 3650) * 86_400_000);
                }
            }
            if let Some(num) = s.strip_suffix('h') {
                if let Ok(n) = num.parse::<i64>() {
                    return Some(now - n.clamp(1, 24 * 365) * 3_600_000);
                }
            }
            if let Some(num) = s.strip_suffix('m') {
                if let Ok(n) = num.parse::<i64>() {
                    return Some(now - n.clamp(1, 60 * 24 * 30) * 60_000);
                }
            }
            if let Ok(date) = chrono::NaiveDate::parse_from_str(&s, "%Y-%m-%d") {
                let dt = if is_end {
                    date.and_hms_opt(23, 59, 59)?
                } else {
                    date.and_hms_opt(0, 0, 0)?
                };
                return dt
                    .and_local_timezone(chrono::Local)
                    .single()
                    .map(|d| d.timestamp_millis());
            }
            None
        }

        let mut parsed: Vec<(bool, ParsedTok)> = Vec::new();
        let mut has_search_driver = false;
        for raw in query.split_whitespace() {
            let (negate, body) = match raw.strip_prefix('-') {
                Some(rest) if !rest.is_empty() => (true, rest),
                _ => (false, raw),
            };
            let lower = body.to_lowercase();
            let tok = if let Some(rest) = body.strip_prefix('/') {
                let (pat, ci) = if let Some(p) = rest.strip_suffix("/i") {
                    (p, true)
                } else if let Some(p) = rest.strip_suffix('/') {
                    (p, false)
                } else {
                    (rest, true)
                };
                if !pat.is_empty() && pat.chars().count() <= 128 {
                    let built = if ci {
                        regex::RegexBuilder::new(pat).case_insensitive(true).build()
                    } else {
                        regex::Regex::new(pat)
                    };
                    if let Ok(re) = built {
                        has_search_driver = true;
                        ParsedTok::Regex(re)
                    } else {
                        continue;
                    }
                } else {
                    continue;
                }
            } else if let Some(t) = lower.strip_prefix('#') {
                ParsedTok::Tag(t.to_string())
            } else if let Some(v) = lower.strip_prefix("type:") {
                ParsedTok::Type(v.to_string())
            } else if let Some(v) = lower.strip_prefix("workspace:") {
                ParsedTok::Workspace(v.to_string())
            } else if let Some(v) = lower.strip_prefix("app:") {
                ParsedTok::App(v.to_string())
            } else if let Some(v) = lower.strip_prefix("domain:") {
                has_search_driver = true;
                ParsedTok::Domain(v.to_string())
            } else if let Some(v) = lower.strip_prefix("url:") {
                has_search_driver = true;
                ParsedTok::Url(v.to_string())
            } else if let Some(v) = lower.strip_prefix("after:") {
                if let Some(ts) = parse_time_bound(v, false) {
                    has_search_driver = true;
                    ParsedTok::After(ts)
                } else {
                    continue;
                }
            } else if let Some(v) = lower.strip_prefix("before:") {
                if let Some(ts) = parse_time_bound(v, true) {
                    has_search_driver = true;
                    ParsedTok::Before(ts)
                } else {
                    continue;
                }
            } else if lower.starts_with("is:") || lower.starts_with("has:") {
                ParsedTok::Flag(lower)
            } else if matches!(lower.as_str(), "today" | "week")
                || (lower.len() >= 2
                    && lower.ends_with(['d', 'h', 'm'])
                    && lower[..lower.len() - 1].chars().all(|c| c.is_ascii_digit()))
            {
                if let Some(ts) = parse_time_bound(&lower, false) {
                    has_search_driver = true;
                    ParsedTok::After(ts)
                } else {
                    has_search_driver = true;
                    ParsedTok::Free(lower)
                }
            } else {
                has_search_driver = true;
                ParsedTok::Free(lower)
            };
            parsed.push((negate, tok));
        }
        if !has_search_driver || parsed.is_empty() {
            return Vec::new();
        }
        let max_results = limit.unwrap_or(500).clamp(1, 5000);
        let guard = self.history.read();
        let idx = self.search_index.read();
        let mut out = Vec::new();
        for item in guard.iter() {
            if item.vault {
                continue;
            }
            let Some(doc) = idx.get(&item.id) else {
                continue;
            };
            let all_match = parsed.iter().all(|(negate, tok)| {
                let hit = match tok {
                    ParsedTok::Free(t) => {
                        doc.content.contains(t)
                            || doc.title.contains(t)
                            || doc.ocr_text.contains(t)
                            || doc.workspace.contains(t)
                            || doc.source_application.contains(t)
                            || doc.source_url.contains(t)
                            || doc.source_window_title.contains(t)
                            || doc.tags_joined.contains(t)
                            || doc.trigger_keyword.contains(t)
                    }
                    ParsedTok::Tag(t) => doc.tags.iter().any(|tg| tg.contains(t)),
                    ParsedTok::Type(t) => doc.item_type == *t,
                    ParsedTok::Workspace(t) => doc.workspace.contains(t),
                    ParsedTok::App(t) => doc.source_application.contains(t),
                    ParsedTok::Domain(d) => {
                        crate::core::privacy::domain_matches_pattern(&doc.source_url, d)
                    }
                    ParsedTok::Url(u) => doc.source_url.contains(u),
                    ParsedTok::After(ts) => doc.timestamp >= *ts,
                    ParsedTok::Before(ts) => doc.timestamp <= *ts,
                    ParsedTok::Regex(re) => {
                        re.is_match(&item.content)
                            || item.title.as_deref().is_some_and(|s| re.is_match(s))
                            || item.ocr_text.as_deref().is_some_and(|s| re.is_match(s))
                    }
                    ParsedTok::Flag(f) => match f.as_str() {
                        "is:pinned" => doc.pinned,
                        "is:favorite" | "is:favorited" => doc.favorited,
                        "has:image" => doc.has_image,
                        "has:ocr" => doc.has_ocr,
                        "has:html" => doc.has_html,
                        "has:rtf" => doc.has_rtf,
                        "has:files" => doc.has_files,
                        "has:template" => doc.has_template,
                        _ => false,
                    },
                };
                if *negate {
                    !hit
                } else {
                    hit
                }
            });
            if all_match {
                out.push(item.id.clone());
                if out.len() >= max_results {
                    break;
                }
            }
        }
        out
    }

    fn apply_retention_and_sync(
        &self,
        next_items: Vec<Arc<ClipboardItem>>,
    ) -> (Vec<Arc<ClipboardItem>>, HistoryDelta) {
        self.apply_retention_impl(next_items, None, &[])
    }

    /// Shared retention + persistence. When `changed` is `Some`, only the retained
    /// items whose ids are listed (plus the rows dropped by retention or passed in
    /// `explicit_deleted`) are written, returning a slim `HistoryDelta` instead of
    /// broadcasting the full list. Callers that cannot cheaply identify what changed
    /// pass `None` and emit a `reset` delta with the safe full-rewrite behaviour.
    fn apply_retention_impl(
        &self,
        next_items: Vec<Arc<ClipboardItem>>,
        changed: Option<&[String]>,
        explicit_deleted: &[String],
    ) -> (Vec<Arc<ClipboardItem>>, HistoryDelta) {
        let before_ids: HashSet<String> =
            self.history.read().iter().map(|i| i.id.clone()).collect();
        let settings = self.settings.read().clone();
        let now = chrono::Utc::now().timestamp_millis();
        let (retained, removed) = retain_history_arcs(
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
        let mut all_deleted_ids: Vec<String> = Vec::new();
        let mut seen_deleted: HashSet<String> = HashSet::new();
        for item in removed {
            if let Some(ref p) = item.image_path {
                if !active_images.contains(p) {
                    self.images.schedule_delete(Some(p), 0);
                }
            }
            if seen_deleted.insert(item.id.clone()) {
                all_deleted_ids.push(item.id.clone());
            }
        }
        for id in explicit_deleted {
            if seen_deleted.insert(id.clone()) {
                all_deleted_ids.push(id.clone());
            }
        }
        let retained_ids: HashSet<&str> = retained.iter().map(|i| i.id.as_str()).collect();
        for id in &before_ids {
            if !retained_ids.contains(id.as_str()) && seen_deleted.insert(id.clone()) {
                all_deleted_ids.push(id.clone());
            }
        }

        let vc = self.current_vault_cipher();
        let include_vault_in_full_replace = vc.is_some()
            || self
                .db
                .lock()
                .get_meta("vault_dek_pin_wrap")
                .is_none_or(|s| s.is_empty());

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
                    .map(|a| a.as_ref())
                    .collect();
                let delete_refs: Vec<&str> = all_deleted_ids.iter().map(String::as_str).collect();
                guard.sync_changes_with_vault(&upserts, &delete_refs, vc.as_ref())
            }
            _ => {
                let owned: Vec<ClipboardItem> = retained.iter().map(|a| (**a).clone()).collect();
                guard.replace_all_items_with_vault(
                    &owned,
                    vc.as_ref(),
                    include_vault_in_full_replace,
                )
            }
        };
        let emit_incremental = match persist {
            Ok(()) => {
                if !was_incremental {
                    self.persist_dirty.store(false, Ordering::Relaxed);
                    if self.last_error.read().is_some() {
                        *self.last_error.write() = None;
                    }
                }
                was_incremental
            }
            Err(err) => {
                let owned: Vec<ClipboardItem> = retained.iter().map(|a| (**a).clone()).collect();
                let recovered = was_incremental
                    && guard
                        .replace_all_items_with_vault(
                            &owned,
                            vc.as_ref(),
                            include_vault_in_full_replace,
                        )
                        .is_ok();
                if recovered {
                    self.persist_dirty.store(false, Ordering::Relaxed);
                    if self.last_error.read().is_some() {
                        *self.last_error.write() = None;
                    }
                } else {
                    self.persist_dirty.store(true, Ordering::Relaxed);
                    *self.last_error.write() = Some(err);
                }
                false
            }
        };
        drop(guard);
        let public_count = retained.iter().filter(|i| !i.vault).count();
        let delta = if self.is_full_app_locked() {
            HistoryDelta::reset(&[])
        } else if emit_incremental {
            let ids = changed.unwrap_or(&[]);
            let upserted: Vec<ClipboardItem> = retained
                .iter()
                .filter(|i| !i.vault && ids.iter().any(|id| id == &i.id))
                .map(|i| i.to_summary())
                .collect();
            if upserted.is_empty() && !all_deleted_ids.is_empty() {
                HistoryDelta::remove(all_deleted_ids.clone(), public_count)
            } else {
                HistoryDelta::upsert(upserted, all_deleted_ids.clone(), public_count)
            }
        } else {
            let public_items: Vec<ClipboardItem> = retained
                .iter()
                .filter(|i| !i.vault)
                .map(|i| (**i).clone())
                .collect();
            HistoryDelta::reset(&public_items)
        };
        *self.history.write() = retained.clone();
        {
            let mut idx = self.search_index.write();
            if let Some(ids) = changed {
                for del_id in &all_deleted_ids {
                    idx.remove(del_id);
                }
                for item in &retained {
                    if ids.iter().any(|id| id == &item.id) {
                        idx.insert(item.id.clone(), PreNormalizedItem::from_item(item));
                    }
                }
            } else {
                *idx = build_search_index(&retained);
            }
        }
        (retained, delta)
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
            trigger_keyword: None,
            vault: false,
            content_truncated: false,
            content_length: 0,
            ocr_truncated: false,
            has_template: false,
            has_interactive_template: false,
            ..ClipboardItem::default()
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
    fn to_summary_truncates_utf8_content_and_ocr_and_sets_template_flags() {
        let mut full = item("sum1", &"中🚀".repeat(500), 100);
        full.content.push_str(" {{input:主题|周报}}");
        full.ocr_text = Some("识别".repeat(400));
        let full_chars = full.content.chars().count();

        let summary = full.to_summary();
        assert!(summary.content_truncated);
        assert!(summary.content.len() <= crate::models::MAX_SUMMARY_CONTENT_BYTES);
        assert_eq!(summary.content_length, full_chars);
        assert!(summary.ocr_truncated);
        assert!(summary
            .ocr_text
            .as_ref()
            .is_some_and(|o| o.len() <= crate::models::MAX_SUMMARY_OCR_BYTES));
        assert!(summary.has_template);
        assert!(summary.has_interactive_template);
    }

    #[test]
    fn search_history_ids_and_delta_track_truncated_content_and_deletions() {
        let dir = std::env::temp_dir().join(format!("cm-delta-search-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).unwrap();
        let db = crate::storage::db::Database::open(
            &dir.join("clip.db"),
            crate::storage::crypto::AppCipher::from_raw_key([3u8; 32]),
        )
        .unwrap();
        let images = crate::core::image_pipeline::ImagePipeline::new(
            dir.join("images"),
            crate::storage::crypto::AppCipher::from_raw_key([3u8; 32]),
        )
        .unwrap();
        let state = super::AppState {
            data_dir: dir.clone(),
            db: parking_lot::Mutex::new(db),
            images,
            foreground: crate::win32::foreground::ForegroundTracker::start(None),
            paste_queue: crate::core::paste_queue::PasteQueueManager::new(),
            ocr_worker: parking_lot::RwLock::new(None),
            history: parking_lot::RwLock::new(Vec::new()),
            search_index: parking_lot::RwLock::new(std::collections::HashMap::new()),
            vault_cipher: parking_lot::RwLock::new(None),
            settings: parking_lot::RwLock::new(crate::models::Settings::default()),
            ignored_regexes: parking_lot::RwLock::new(Vec::new()),
            privacy: parking_lot::RwLock::new(super::PrivacyRuntime::default()),
            lock_runtime: parking_lot::RwLock::new(super::AppLockRuntime::default()),
            pin_verify_lock: parking_lot::Mutex::new(()),
            folder_watcher: parking_lot::Mutex::new(None),
            sync_wake: std::sync::Arc::new((
                std::sync::Mutex::new(false),
                std::sync::Condvar::new(),
            )),
            hotkey_status: parking_lot::RwLock::new(crate::models::HotkeyStatus {
                hotkey: String::new(),
                hotkey_active: false,
                search_hotkey: String::new(),
                search_hotkey_active: false,
                clear_hotkey: String::new(),
                clear_hotkey_active: false,
                redact_hotkey: String::new(),
                redact_hotkey_active: false,
                plain_paste_hotkey: String::new(),
                plain_paste_hotkey_active: false,
                pause_toggle_hotkey: String::new(),
                pause_toggle_hotkey_active: false,
                capture_ocr_hotkey: String::new(),
                capture_ocr_hotkey_active: false,
                is_coexistence_mode: false,
                conflict_message: None,
            }),
            view_mode: parking_lot::RwLock::new("library".to_string()),
            last_quick_pos: parking_lot::Mutex::new(None),
            capture_snapshot: parking_lot::Mutex::new(None),
            capture_restore_main: std::sync::atomic::AtomicBool::new(false),
            pinned_cards: parking_lot::RwLock::new(std::collections::HashMap::new()),
            lan_transfer: crate::core::lan_transfer::LanTransferManager::new(),
            last_error: parking_lot::RwLock::new(None),
            sync_runtime: parking_lot::Mutex::new(super::FolderSyncRuntime::default()),
            restored_during_sync: parking_lot::Mutex::new(std::collections::HashSet::new()),
            sync_in_progress: std::sync::atomic::AtomicBool::new(false),
            suppress_move_record: std::sync::atomic::AtomicBool::new(false),
            persist_dirty: std::sync::atomic::AtomicBool::new(false),
            dpapi_active: false,
            portable_mode: false,
            last_self_seq: std::sync::atomic::AtomicU32::new(0),
            last_clipboard_seq: std::sync::atomic::AtomicU32::new(0),
            last_format_hash: parking_lot::Mutex::new(String::new()),
            last_image_hash: parking_lot::Mutex::new(String::new()),
        };

        let mut long_text = "x".repeat(3000);
        long_text.push_str(" deep-needle-token");
        let created = state
            .create_item(crate::models::ClipboardItemDraft {
                title: None,
                trigger_keyword: None,
                vault: false,
                content: long_text,
                tags: vec!["tagA".to_string()],
                pinned: false,
                favorited: false,
            })
            .unwrap();
        let long_id = created.item_id.unwrap();
        assert_eq!(created.delta.kind, "upsert");
        assert!(created.delta.upserted[0].content_truncated);
        assert_eq!(
            state.search_history_ids("#tagA type:long-text deep-needle-token", Some(10)),
            vec![long_id.clone()]
        );
        assert!(state
            .search_history_ids("#tagA type:text deep-needle-token", Some(10))
            .is_empty());
        assert_eq!(
            state.search_history_ids("-#missing 7d /DEEP-NEEDLE/i", Some(10)),
            vec![long_id.clone()]
        );
        assert!(state
            .search_history_ids("-#tagA deep-needle-token", Some(10))
            .is_empty());

        let del = state.delete_items(std::slice::from_ref(&long_id), 0);
        assert_eq!(del.delta.kind, "remove");
        assert_eq!(del.delta.deleted_ids, vec![long_id]);
        assert!(state
            .search_history_ids("deep-needle-token", None)
            .is_empty());
        let _ = std::fs::remove_dir_all(&dir);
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

    #[test]
    fn locked_state_blocks_bypass_and_clear_history_preserves_vault() {
        let dir = std::env::temp_dir().join(format!("cm-lock-guard-{}", uuid::Uuid::new_v4()));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).unwrap();
        let db = crate::storage::db::Database::open(
            &dir.join("clip.db"),
            crate::storage::crypto::AppCipher::from_raw_key([5u8; 32]),
        )
        .unwrap();
        let images = crate::core::image_pipeline::ImagePipeline::new(
            dir.join("images"),
            crate::storage::crypto::AppCipher::from_raw_key([5u8; 32]),
        )
        .unwrap();
        let state = super::AppState {
            data_dir: dir.clone(),
            db: parking_lot::Mutex::new(db),
            images,
            foreground: crate::win32::foreground::ForegroundTracker::start(None),
            paste_queue: crate::core::paste_queue::PasteQueueManager::new(),
            ocr_worker: parking_lot::RwLock::new(None),
            history: parking_lot::RwLock::new(Vec::new()),
            search_index: parking_lot::RwLock::new(std::collections::HashMap::new()),
            vault_cipher: parking_lot::RwLock::new(None),
            settings: parking_lot::RwLock::new(crate::models::Settings::default()),
            ignored_regexes: parking_lot::RwLock::new(Vec::new()),
            privacy: parking_lot::RwLock::new(super::PrivacyRuntime::default()),
            lock_runtime: parking_lot::RwLock::new(super::AppLockRuntime::default()),
            pin_verify_lock: parking_lot::Mutex::new(()),
            folder_watcher: parking_lot::Mutex::new(None),
            sync_wake: std::sync::Arc::new((
                std::sync::Mutex::new(false),
                std::sync::Condvar::new(),
            )),
            hotkey_status: parking_lot::RwLock::new(crate::models::HotkeyStatus {
                hotkey: String::new(),
                hotkey_active: false,
                search_hotkey: String::new(),
                search_hotkey_active: false,
                clear_hotkey: String::new(),
                clear_hotkey_active: false,
                redact_hotkey: String::new(),
                redact_hotkey_active: false,
                plain_paste_hotkey: String::new(),
                plain_paste_hotkey_active: false,
                pause_toggle_hotkey: String::new(),
                pause_toggle_hotkey_active: false,
                capture_ocr_hotkey: String::new(),
                capture_ocr_hotkey_active: false,
                is_coexistence_mode: false,
                conflict_message: None,
            }),
            view_mode: parking_lot::RwLock::new("library".to_string()),
            last_quick_pos: parking_lot::Mutex::new(None),
            capture_snapshot: parking_lot::Mutex::new(None),
            capture_restore_main: std::sync::atomic::AtomicBool::new(false),
            pinned_cards: parking_lot::RwLock::new(std::collections::HashMap::new()),
            lan_transfer: crate::core::lan_transfer::LanTransferManager::new(),
            last_error: parking_lot::RwLock::new(None),
            sync_runtime: parking_lot::Mutex::new(super::FolderSyncRuntime::default()),
            restored_during_sync: parking_lot::Mutex::new(std::collections::HashSet::new()),
            sync_in_progress: std::sync::atomic::AtomicBool::new(false),
            suppress_move_record: std::sync::atomic::AtomicBool::new(false),
            persist_dirty: std::sync::atomic::AtomicBool::new(false),
            dpapi_active: false,
            portable_mode: false,
            last_self_seq: std::sync::atomic::AtomicU32::new(0),
            last_clipboard_seq: std::sync::atomic::AtomicU32::new(0),
            last_format_hash: parking_lot::Mutex::new(String::new()),
            last_image_hash: parking_lot::Mutex::new(String::new()),
        };

        state
            .create_item(crate::models::ClipboardItemDraft {
                title: None,
                trigger_keyword: None,
                content: "secret vault note".to_string(),
                tags: Vec::new(),
                pinned: false,
                favorited: false,
                vault: true,
            })
            .unwrap();
        state
            .create_item(crate::models::ClipboardItemDraft {
                title: None,
                trigger_keyword: None,
                content: "public note".to_string(),
                tags: Vec::new(),
                pinned: false,
                favorited: false,
                vault: false,
            })
            .unwrap();

        // Clearing all history while unlocked must never delete vault items.
        state.clear_history(true);
        assert_eq!(state.get_public_history().len(), 0);
        assert_eq!(state.get_vault_items_summaries().unwrap().len(), 1);

        // Enable PIN lock, verify update_settings cannot flip app_lock_enabled even when unlocked.
        state
            .configure_app_lock(true, Some("1357".to_string()), false, 0, true, false, false)
            .unwrap();
        let (updated, _) = state
            .update_settings(
                serde_json::json!({ "appLockEnabled": false, "vaultAllowWindowsHello": true }),
            )
            .unwrap();
        assert!(updated.app_lock_enabled);
        assert!(!updated.vault_allow_windows_hello);
        assert!(state.has_vault_crypto());

        // Lock app; both configure_app_lock and update_settings must refuse, Vault evicted from memory.
        state.lock_app_now();
        assert!(state.is_full_app_locked());
        assert!(state.current_vault_cipher().is_none());
        assert!(state.history.read().iter().all(|i| !i.vault));
        assert!(state
            .configure_app_lock(false, None, false, 0, true, false, false)
            .is_err());
        assert!(state
            .update_settings(serde_json::json!({ "theme": "light" }))
            .is_err());
        assert!(state.get_history_summaries().is_empty());

        // Backup import must fail while locked.
        let payload = serde_json::json!({
            "items": [{ "content": "injected", "type": "text" }],
            "settings": {
                "appLockEnabled": false,
                "vaultAllowWindowsHello": true,
                "customScriptsEnabled": true,
                "localScriptActions": [{ "id": "s1", "name": "evil", "command": "cmd.exe", "args": [], "timeoutMs": 1000, "enabled": true }],
                "captureOcrHotkey": "Ctrl+Alt+X"
            }
        });
        assert!(state.import_history_json(payload.clone(), "merge").is_err());

        // Unlock with PIN and verify Vault row is reloaded & import preserves security-critical local settings.
        state.unlock_app("pin", Some("1357".to_string())).unwrap();
        assert!(state.current_vault_cipher().is_some());
        assert_eq!(state.get_vault_items_summaries().unwrap().len(), 1);
        let res = state.import_history_json(payload, "merge").unwrap();
        assert_eq!(res.imported, 1);
        let after = state.get_settings();
        assert!(after.app_lock_enabled);
        assert!(!after.vault_allow_windows_hello);
        assert!(!after.custom_scripts_enabled);
        assert!(after.local_script_actions.is_empty());
        assert_eq!(after.capture_ocr_hotkey, "");

        // Opt-in Hello convenience toggle creates/deletes vault_dek_dpapi_wrap cleanly.
        state
            .configure_app_lock(true, None, true, 0, true, false, true)
            .unwrap();
        assert!(state.db.lock().get_meta("vault_dek_dpapi_wrap").is_some());
        state
            .configure_app_lock(true, None, true, 0, true, false, false)
            .unwrap();
        assert!(state.db.lock().get_meta("vault_dek_dpapi_wrap").is_none());

        // Arc pointer stability check: toggling pin on one item keeps untouched item Arc identical.
        let pub_id = state.get_public_history()[0].id.clone();
        let before_ptr = state
            .history
            .read()
            .iter()
            .find(|i| i.vault)
            .cloned()
            .unwrap();
        state.toggle_pin(&pub_id);
        let after_ptr = state
            .history
            .read()
            .iter()
            .find(|i| i.vault)
            .cloned()
            .unwrap();
        assert!(std::sync::Arc::ptr_eq(&before_ptr, &after_ptr));

        // Rotating PIN re-wraps DEK without losing Vault data.
        state
            .configure_app_lock(true, Some("9753".to_string()), false, 0, true, false, false)
            .unwrap();
        state.lock_app_now();
        assert!(state.unlock_app("pin", Some("1357".to_string())).is_err());
        state.unlock_app("pin", Some("9753".to_string())).unwrap();
        assert_eq!(state.get_vault_items_summaries().unwrap().len(), 1);

        // dedupe_history partitions by (dedupe_hash, vault) so public and vault
        // duplicates never merge or leak, while identical vault copies collapse to 1.
        let mut v_dup1 = item("vdup1", "shared dup", 100);
        v_dup1.vault = true;
        let mut v_dup2 = item("vdup2", "shared dup", 150);
        v_dup2.vault = true;
        let pub_dup = item("pdup", "shared dup", 200);
        let deduped = dedupe_history(vec![pub_dup, v_dup1, v_dup2]);
        assert_eq!(deduped.len(), 2);
        assert_eq!(deduped.iter().filter(|i| i.vault).count(), 1);
        assert_eq!(deduped.iter().filter(|i| !i.vault).count(), 1);

        // lock_app_now stops an active paste queue immediately.
        let q_item = item("q1", "queued secret", 300);
        state
            .paste_queue
            .start(vec![q_item], false, std::sync::Arc::new(|| {}));
        assert!(state.paste_queue.snapshot().active);
        state.lock_app_now();
        assert!(!state.paste_queue.snapshot().active);

        // read_live_clipboard_text must return empty when app is locked.
        assert!(state.read_live_clipboard_text(None).is_empty());

        let _ = std::fs::remove_dir_all(&dir);
    }
}
