use crate::core::image_pipeline::ImagePipeline;
use crate::core::redactor::redact_text_localized;
use crate::core::state::{summarize_history, AppState};
use crate::core::template::render_template_with_inputs;
use crate::core::transforms::{detect_smart_actions, execute_smart_action};
use crate::core::updater::{self, DownloadResult, UpdateInfo};
use crate::models::{
    is_english_language, BatchUpdateItemPatch, ClipboardItem, ClipboardItemDraft, CopyOptions,
    CreateItemResult, DataSecurityStatus, DeleteItemsResult, FolderSyncStatus, HotkeyStatus,
    ImageCacheCleanupResult, ImageInfoPayload, ImageMaskRegion, ImageRedactionResult,
    ImportHistoryResult, LegacyImportOptions, LegacyImportResult, LegacyInspectResult,
    OcrSensitiveRegion, OcrStatus, PasteQueueState, PrivacyState, RedactionResult, RedactorRules,
    Settings, SmartActionExecResult, SmartActionPreview, StorageHealth, TemplateRenderResult,
    UpdateItemPatch,
};
use crate::win32::foreground::ForegroundTarget;
use crate::win32::ocr::query_ocr_status;
use crate::win32::quick_paste::send_targeted_paste;
use crate::{
    apply_window_mode_at, apply_window_vibrancy, compute_quick_position_for_window, refresh_tray,
    register_app_hotkeys,
};
use std::sync::Arc;
use tauri::{AppHandle, Emitter, Manager, State};
use tauri_plugin_autostart::ManagerExt as AutostartExt;

#[tauri::command]
pub fn get_history(state: State<'_, Arc<AppState>>) -> Vec<ClipboardItem> {
    state.get_history_summaries()
}

#[tauri::command]
pub fn get_item_detail(state: State<'_, Arc<AppState>>, id: String) -> Option<ClipboardItem> {
    state.get_item_detail(&id)
}

#[tauri::command]
pub fn get_settings(state: State<'_, Arc<AppState>>) -> Settings {
    state.get_settings()
}

#[tauri::command]
pub fn get_privacy_state(state: State<'_, Arc<AppState>>) -> PrivacyState {
    state.get_privacy_state()
}

#[tauri::command]
pub fn get_app_version(app: AppHandle) -> String {
    app.package_info().version.to_string()
}

/// Query GitHub for the latest release and compare it with the running version.
/// Runs on a worker thread so the UI never blocks on the network.
#[tauri::command]
pub async fn check_update(
    app: AppHandle,
    state: State<'_, Arc<AppState>>,
) -> Result<UpdateInfo, String> {
    let current = app.package_info().version.to_string();
    let is_portable = state.portable_mode;
    tauri::async_runtime::spawn_blocking(move || updater::fetch_latest(&current, is_portable))
        .await
        .map_err(|e| format!("update task failed: {e}"))?
}

/// Download the installer for the given update, streaming progress via the
/// `update-download-progress` event, then verify it against `checksums.sha256`.
#[tauri::command]
pub async fn download_update(
    app: AppHandle,
    state: State<'_, Arc<AppState>>,
    info: UpdateInfo,
) -> Result<DownloadResult, String> {
    let dir = state.data_dir.join("updates");
    let emit_handle = app.clone();
    tauri::async_runtime::spawn_blocking(move || {
        updater::run_download(&info, &dir, |progress| {
            let _ = emit_handle.emit("update-download-progress", progress.clone());
        })
    })
    .await
    .map_err(|e| format!("update download task failed: {e}"))?
}

/// Launch a downloaded installer interactively. Never silent — the user runs
/// the setup wizard themselves after confirming.
#[tauri::command]
pub fn launch_installer(state: State<'_, Arc<AppState>>, path: String) -> Result<(), String> {
    let canonical = std::path::Path::new(&path)
        .canonicalize()
        .map_err(|_| "installer file not found".to_string())?;
    // Only launch installers that we downloaded into our own updates directory.
    let updates_dir = state.data_dir.join("updates");
    let base = updates_dir.canonicalize().unwrap_or(updates_dir);
    if !canonical.starts_with(&base) {
        return Err("refusing to launch a file outside the updates directory".to_string());
    }
    let name = canonical.file_name().and_then(|n| n.to_str()).unwrap_or("");
    if !name.to_lowercase().ends_with(".exe") {
        return Err("refusing to launch a non-executable file".to_string());
    }
    std::process::Command::new(&canonical)
        .spawn()
        .map_err(|e| format!("failed to launch installer: {e}"))?;
    Ok(())
}

#[tauri::command]
pub fn get_data_security_status(state: State<'_, Arc<AppState>>) -> DataSecurityStatus {
    state.get_data_security_status()
}

#[tauri::command]
pub fn get_storage_health(state: State<'_, Arc<AppState>>) -> StorageHealth {
    state.get_storage_health()
}

#[tauri::command]
pub fn get_hotkey_status(state: State<'_, Arc<AppState>>) -> HotkeyStatus {
    state.hotkey_status.read().clone()
}

#[tauri::command]
pub fn update_settings(
    app: AppHandle,
    state: State<'_, Arc<AppState>>,
    patch: serde_json::Value,
) -> Result<Settings, String> {
    let old = state.get_settings();
    let (next, retention_changed) = state.update_settings(patch)?;

    if old.hotkey != next.hotkey
        || old.search_hotkey != next.search_hotkey
        || old.clear_hotkey != next.clear_hotkey
        || old.redact_hotkey != next.redact_hotkey
        || old.plain_paste_hotkey != next.plain_paste_hotkey
        || old.pause_toggle_hotkey != next.pause_toggle_hotkey
    {
        let status = register_app_hotkeys(&app, &next);
        *state.hotkey_status.write() = status.clone();
        let _ = app.emit("hotkey-status-changed", &status);
    }

    if old.auto_start != next.auto_start {
        let autolaunch = app.autolaunch();
        if next.auto_start {
            let _ = autolaunch.enable();
        } else {
            let _ = autolaunch.disable();
        }
    }

    if old.vibrancy_enabled != next.vibrancy_enabled || old.theme != next.theme {
        if let Some(win) = app.get_webview_window("main") {
            apply_window_vibrancy(&win, next.vibrancy_enabled, &next.theme);
        }
    }

    if (old.window_width != next.window_width || old.window_height != next.window_height)
        && *state.view_mode.read() == "quick"
    {
        let pos = app
            .get_webview_window("main")
            .and_then(|win| compute_quick_position_for_window(&win, &state));
        apply_window_mode_at(&app, &state, "quick", pos);
    }

    if old.language != next.language {
        refresh_tray(&app, &next.language);
    }

    let _ = app.emit("settings-updated", &next);
    if retention_changed {
        let _ = app.emit("history-updated", state.get_history_summaries());
    }
    Ok(next)
}

#[tauri::command]
pub fn apply_hotkey_preset(
    app: AppHandle,
    state: State<'_, Arc<AppState>>,
    preset: String,
) -> Result<(Settings, HotkeyStatus), String> {
    let patch = if preset == "standard" {
        serde_json::json!({
            "hotkey": "CommandOrControl+Shift+V",
            "searchHotkey": "CommandOrControl+Shift+F",
            "clearHotkey": "CommandOrControl+Shift+Delete"
        })
    } else {
        serde_json::json!({
            "hotkey": "Alt+Shift+V",
            "searchHotkey": "Alt+Shift+F",
            "clearHotkey": "Alt+Shift+Delete"
        })
    };
    let (next, _) = state.update_settings(patch)?;
    let status = register_app_hotkeys(&app, &next);
    *state.hotkey_status.write() = status.clone();
    let _ = app.emit("settings-updated", &next);
    let _ = app.emit("hotkey-status-changed", &status);
    Ok((next, status))
}

#[tauri::command]
pub fn copy_to_clipboard(
    app: AppHandle,
    state: State<'_, Arc<AppState>>,
    item_id: Option<String>,
    raw_text: Option<String>,
    options: Option<CopyOptions>,
) -> Result<Vec<ClipboardItem>, String> {
    let opts = options.unwrap_or_default();
    let settings = state.get_settings();
    let (history, context_notice) =
        state.copy_item_to_clipboard(item_id.as_deref(), raw_text.as_deref(), &opts)?;
    let summaries = summarize_history(&history);
    let _ = app.emit("history-updated", &summaries);
    if let Some(notice) = context_notice {
        let _ = app.emit("context-paste-applied", &notice);
    }

    let do_quick_paste = opts.paste_after_copy && settings.quick_paste;
    if do_quick_paste {
        let target = state.foreground.take_quick_paste_target();
        if let Some(win) = app.get_webview_window("main") {
            let _ = win.hide();
        }
        if let Some(target) = target {
            std::thread::spawn(move || {
                std::thread::sleep(std::time::Duration::from_millis(55));
                send_targeted_paste(&target);
            });
        }
    } else if settings.hide_after_copy {
        state.foreground.clear_quick_paste_target();
        if let Some(win) = app.get_webview_window("main") {
            let _ = win.hide();
        }
    }

    Ok(summaries)
}

#[tauri::command]
pub fn create_item(
    app: AppHandle,
    state: State<'_, Arc<AppState>>,
    draft: ClipboardItemDraft,
) -> Result<CreateItemResult, String> {
    let mut res = state.create_item(draft)?;
    res.history = summarize_history(&res.history);
    let _ = app.emit("history-updated", &res.history);
    Ok(res)
}

#[tauri::command]
pub fn update_item(
    app: AppHandle,
    state: State<'_, Arc<AppState>>,
    id: String,
    patch: UpdateItemPatch,
) -> Result<Vec<ClipboardItem>, String> {
    let history = summarize_history(&state.update_item(&id, patch)?);
    let _ = app.emit("history-updated", &history);
    Ok(history)
}

#[tauri::command]
pub fn update_item_tags(
    app: AppHandle,
    state: State<'_, Arc<AppState>>,
    id: String,
    tags: Vec<String>,
) -> Result<Vec<ClipboardItem>, String> {
    let history = summarize_history(&state.update_item(
        &id,
        UpdateItemPatch {
            title: None,
            content: None,
            tags: Some(tags),
            workspace: None,
        },
    )?);
    let _ = app.emit("history-updated", &history);
    Ok(history)
}

#[tauri::command]
pub fn toggle_pin(
    app: AppHandle,
    state: State<'_, Arc<AppState>>,
    id: String,
) -> Vec<ClipboardItem> {
    let history = summarize_history(&state.toggle_pin(&id));
    let _ = app.emit("history-updated", &history);
    history
}

#[tauri::command]
pub fn toggle_favorite(
    app: AppHandle,
    state: State<'_, Arc<AppState>>,
    id: String,
) -> Vec<ClipboardItem> {
    let history = summarize_history(&state.toggle_favorite(&id));
    let _ = app.emit("history-updated", &history);
    history
}

#[tauri::command]
pub fn batch_update_items(
    app: AppHandle,
    state: State<'_, Arc<AppState>>,
    ids: Vec<String>,
    patch: BatchUpdateItemPatch,
) -> Vec<ClipboardItem> {
    let history = summarize_history(&state.batch_update_items(&ids, patch));
    let _ = app.emit("history-updated", &history);
    history
}

#[tauri::command]
pub fn delete_item(
    app: AppHandle,
    state: State<'_, Arc<AppState>>,
    id: String,
) -> Vec<ClipboardItem> {
    let res = state.delete_items(&[id], 8000);
    let summaries = summarize_history(&res.history);
    let _ = app.emit("history-updated", &summaries);
    summaries
}

#[tauri::command]
pub fn delete_items(
    app: AppHandle,
    state: State<'_, Arc<AppState>>,
    ids: Vec<String>,
) -> DeleteItemsResult {
    let mut res = state.delete_items(&ids, 8000);
    res.history = summarize_history(&res.history);
    let _ = app.emit("history-updated", &res.history);
    res
}

#[tauri::command]
pub fn restore_items(
    app: AppHandle,
    state: State<'_, Arc<AppState>>,
    items: Vec<ClipboardItem>,
) -> Vec<ClipboardItem> {
    let history = summarize_history(&state.restore_items(items));
    let _ = app.emit("history-updated", &history);
    history
}

#[tauri::command]
pub fn clear_history(app: AppHandle, state: State<'_, Arc<AppState>>) -> Vec<ClipboardItem> {
    let history = summarize_history(&state.clear_history(false));
    let _ = app.emit("history-updated", &history);
    history
}

#[tauri::command]
pub fn clear_all_history(app: AppHandle, state: State<'_, Arc<AppState>>) -> Vec<ClipboardItem> {
    let history = summarize_history(&state.clear_history(true));
    let _ = app.emit("history-updated", &history);
    history
}

#[tauri::command]
pub fn export_backup_json(state: State<'_, Arc<AppState>>) -> Result<String, String> {
    state.export_backup_json()
}

#[tauri::command]
pub fn import_history(
    app: AppHandle,
    state: State<'_, Arc<AppState>>,
    payload: serde_json::Value,
    mode: Option<String>,
) -> Result<ImportHistoryResult, String> {
    let mut res = state.import_history_json(payload, mode.as_deref().unwrap_or("merge"))?;
    res.history = summarize_history(&res.history);
    let settings = state.get_settings();
    apply_restored_settings_effects(&app, &settings);
    let _ = app.emit("history-updated", &res.history);
    let _ = app.emit("settings-updated", &settings);
    Ok(res)
}

#[tauri::command]
pub fn pause_monitoring(
    app: AppHandle,
    state: State<'_, Arc<AppState>>,
    mode: String,
    minutes: Option<i64>,
) -> PrivacyState {
    let ps = state.pause_monitoring(&mode, minutes);
    let _ = app.emit("privacy-updated", &ps);
    ps
}

#[tauri::command]
pub fn resume_monitoring(app: AppHandle, state: State<'_, Arc<AppState>>) -> PrivacyState {
    let ps = state.resume_monitoring();
    let _ = app.emit("privacy-updated", &ps);
    ps
}

#[tauri::command]
pub fn get_image_data_url(
    state: State<'_, Arc<AppState>>,
    image_path: String,
    size: Option<String>,
) -> Option<String> {
    state
        .images
        .get_data_url(&image_path, size.as_deref().unwrap_or("thumb"))
}

#[tauri::command]
pub fn get_image_info(
    state: State<'_, Arc<AppState>>,
    image_path: String,
) -> Option<ImageInfoPayload> {
    state.images.get_image_info(&image_path)
}

#[tauri::command]
pub fn save_image_as(
    state: State<'_, Arc<AppState>>,
    image_path: String,
    dest_path: String,
) -> Result<bool, String> {
    let bytes = state
        .images
        .read_image_bytes(&image_path)
        .ok_or_else(|| "Image file not found or unreadable".to_string())?;
    std::fs::write(&dest_path, bytes).map_err(|e| format!("Failed to save image: {e}"))?;
    Ok(true)
}

#[tauri::command]
pub fn cleanup_image_cache(state: State<'_, Arc<AppState>>) -> ImageCacheCleanupResult {
    state.cleanup_image_cache()
}

#[tauri::command]
pub fn inspect_legacy_electron_data(state: State<'_, Arc<AppState>>) -> LegacyInspectResult {
    state.inspect_legacy_electron()
}

#[tauri::command]
pub fn import_legacy_electron_data(
    app: AppHandle,
    state: State<'_, Arc<AppState>>,
    options: Option<LegacyImportOptions>,
) -> Result<LegacyImportResult, String> {
    let mut res = state.import_legacy_electron(options.unwrap_or_default())?;
    res.history = summarize_history(&res.history);
    apply_restored_settings_effects(&app, &res.settings);
    let _ = app.emit("history-updated", &res.history);
    let _ = app.emit("settings-updated", &res.settings);
    let _ = app.emit("storage-health-changed", state.get_storage_health());
    Ok(res)
}

#[tauri::command]
pub fn open_external_url(url: String) -> bool {
    let trimmed = url.trim();
    if !(trimmed.starts_with("http://")
        || trimmed.starts_with("https://")
        || trimmed.starts_with("mailto:"))
    {
        return false;
    }
    #[cfg(windows)]
    {
        std::process::Command::new("cmd")
            .args(["/C", "start", "", trimmed])
            .spawn()
            .is_ok()
    }
    #[cfg(not(windows))]
    {
        false
    }
}

/// Pure allowlist check for `show_file_in_folder`. Permits paths recorded in
/// clipboard history, files inside `images_dir`, or existing files inside the
/// app's `updates_dir` (canonicalized to block `..` traversal).
pub fn is_allowed_reveal_path(
    file_path: &str,
    history: &[ClipboardItem],
    images: &ImagePipeline,
    updates_dir: &std::path::Path,
) -> bool {
    let trimmed = file_path.trim();
    if trimmed.is_empty() {
        return false;
    }
    let candidate = trimmed.to_lowercase();
    if history.iter().any(|item| {
        item.files
            .as_deref()
            .unwrap_or(&[])
            .iter()
            .any(|f| f.trim().to_lowercase() == candidate)
            || item.content.trim().to_lowercase() == candidate
    }) {
        return true;
    }
    if std::path::Path::new(trimmed).exists() && images.resolve_safe_path(trimmed).is_some() {
        return true;
    }
    if let (Ok(canon_candidate), Ok(canon_updates)) = (
        std::fs::canonicalize(trimmed),
        std::fs::canonicalize(updates_dir),
    ) {
        if canon_candidate.starts_with(&canon_updates) {
            return true;
        }
    }
    false
}

#[tauri::command]
pub fn show_file_in_folder(state: State<'_, Arc<AppState>>, file_path: String) -> bool {
    let trimmed = file_path.trim();
    let updates_dir = state.data_dir.join("updates");
    let allowed =
        is_allowed_reveal_path(trimmed, &state.history.read(), &state.images, &updates_dir);
    if !allowed {
        return false;
    }

    #[cfg(windows)]
    {
        std::process::Command::new("explorer")
            .arg(format!("/select,{}", trimmed))
            .spawn()
            .is_ok()
    }
    #[cfg(not(windows))]
    {
        false
    }
}

fn resolve_log_dir(app: &AppHandle, state: &AppState) -> Result<std::path::PathBuf, String> {
    if state.portable_mode {
        Ok(state.data_dir.join("logs"))
    } else {
        app.path()
            .app_log_dir()
            .map_err(|e| format!("无法定位日志目录 / cannot resolve log directory: {e}"))
    }
}

fn apply_restored_settings_effects(app: &AppHandle, settings: &Settings) {
    if let Some(win) = app.get_webview_window("main") {
        apply_window_vibrancy(&win, settings.vibrancy_enabled, &settings.theme);
    }
    refresh_tray(app, &settings.language);
}

/// Validate a Rust `regex` pattern from the settings UI so unsupported JS-only
/// syntax (e.g. lookaround, backreferences) or over-length patterns (>240 chars)
/// fail immediately instead of being truncated or dropped silently on save.
#[tauri::command]
pub fn validate_regex(pattern: String) -> Result<bool, String> {
    let trimmed = pattern.trim();
    if trimmed.is_empty() {
        return Err("Pattern cannot be empty".to_string());
    }
    if trimmed.chars().count() > 240 {
        return Err("Pattern exceeds 240 character limit".to_string());
    }
    regex::Regex::new(trimmed)
        .map(|_| true)
        .map_err(|e| e.to_string())
}

/// Absolute path of the directory where ClipMaster writes its log files. This is
/// the same directory tauri-plugin-log resolves for its `LogDir` / portable `Folder` target.
#[tauri::command]
pub fn get_log_dir(app: AppHandle, state: State<'_, Arc<AppState>>) -> Result<String, String> {
    resolve_log_dir(&app, &state).map(|p| p.to_string_lossy().into_owned())
}

/// Reveal the log directory in Windows Explorer. The directory is created on
/// demand so the button works even before the first log line is written.
/// (`show_file_in_folder` is intentionally not reused: it is allowlist-scoped to
/// history/image paths and uses `/select,`, whereas here we open a folder.)
#[tauri::command]
pub fn open_log_dir(app: AppHandle, state: State<'_, Arc<AppState>>) -> Result<bool, String> {
    let dir = resolve_log_dir(&app, &state)?;
    std::fs::create_dir_all(&dir)
        .map_err(|e| format!("无法创建日志目录 / cannot create log directory: {e}"))?;
    #[cfg(windows)]
    {
        std::process::Command::new("explorer")
            .arg(&dir)
            .spawn()
            .map(|_| true)
            .map_err(|e| format!("无法打开日志目录 / failed to open log directory: {e}"))
    }
    #[cfg(not(windows))]
    {
        let _ = dir;
        Err("opening the log directory is only supported on Windows".to_string())
    }
}

/// Write a redacted diagnostics bundle (plain text) to the user's Downloads
/// folder (falling back to Desktop, then the app data dir) and return its path.
///
/// The bundle contains: app version, OS info, encryption/hotkey status, DB
/// stats, a settings snapshot with credential fields removed, and the last
/// ~200 KB of logs. Every section is finally scrubbed with the user's
/// `RedactorRules`, so secrets, emails, phone numbers and home-directory user
/// names never leave the machine verbatim.
#[tauri::command]
pub fn export_diagnostics(
    app: AppHandle,
    state: State<'_, Arc<AppState>>,
) -> Result<String, String> {
    let settings = state.get_settings();
    let rules = settings.redactor_rules.clone();
    let now = chrono::Local::now();

    let dir = app
        .path()
        .download_dir()
        .or_else(|_| app.path().desktop_dir())
        .or_else(|_| app.path().app_data_dir())
        .map_err(|e| format!("无法定位导出目录 / cannot resolve export directory: {e}"))?;
    std::fs::create_dir_all(&dir)
        .map_err(|e| format!("无法创建导出目录 / cannot create export directory: {e}"))?;
    let filename = format!("clipmaster-diagnostics-{}.txt", now.format("%Y%m%d-%H%M%S"));
    let path = dir.join(filename);

    let mut raw = String::new();
    raw.push_str("ClipMaster diagnostics / 诊断包\n");
    raw.push_str(&format!("generated / 生成时间: {}\n", now.to_rfc3339()));
    raw.push_str(&format!(
        "app version / 应用版本: {}\n",
        app.package_info().version
    ));
    raw.push_str(&format!(
        "os / 系统: {} / {} / {} ({} {})\n",
        std::env::consts::OS,
        std::env::consts::ARCH,
        std::env::consts::FAMILY,
        std::env::var("OS").unwrap_or_default(),
        std::env::var("PROCESSOR_ARCHITECTURE").unwrap_or_default(),
    ));

    let sec = state.get_data_security_status();
    raw.push_str(&format!(
        "encryption / 加密: available={} active={} migrating={}\n",
        sec.available, sec.active, sec.migrating
    ));

    let hk = state.hotkey_status.read().clone();
    raw.push_str("hotkeys / 快捷键:\n");
    raw.push_str(&format!(
        "  main={} active={} coexistence={}\n",
        hk.hotkey, hk.hotkey_active, hk.is_coexistence_mode
    ));
    raw.push_str(&format!(
        "  search={} active={}\n",
        hk.search_hotkey, hk.search_hotkey_active
    ));
    raw.push_str(&format!(
        "  clear={} active={}\n",
        hk.clear_hotkey, hk.clear_hotkey_active
    ));
    raw.push_str(&format!(
        "  redact={} active={}\n",
        hk.redact_hotkey, hk.redact_hotkey_active
    ));
    raw.push_str(&format!(
        "  plain_paste={} active={}\n",
        hk.plain_paste_hotkey, hk.plain_paste_hotkey_active
    ));
    raw.push_str(&format!(
        "  pause_toggle={} active={}\n",
        hk.pause_toggle_hotkey, hk.pause_toggle_hotkey_active
    ));
    if let Some(msg) = &hk.conflict_message {
        raw.push_str(&format!("  conflict={msg}\n"));
    }

    let health = state.get_storage_health();
    let items = state.get_history().len();
    raw.push_str("db stats / 数据库统计:\n");
    raw.push_str(&format!("  portable_mode={}\n", health.portable_mode));
    raw.push_str(&format!("  db_path={}\n", health.db_path));
    raw.push_str(&format!("  db_size_bytes={}\n", health.db_size_bytes));
    raw.push_str(&format!(
        "  items={} images={} images_size_bytes={}\n",
        items, health.images_count, health.images_size_bytes
    ));
    raw.push_str(&format!("  encryption={}\n", health.encryption));

    let mut settings_json = serde_json::to_value(&settings).unwrap_or(serde_json::Value::Null);
    crate::core::diagnostics::scrub_settings_secrets(&mut settings_json);
    raw.push_str("\n== settings (secrets removed) / 设置快照（已移除敏感项） ==\n");
    raw.push_str(&serde_json::to_string_pretty(&settings_json).unwrap_or_default());
    raw.push('\n');

    raw.push_str("\n== log tail (last ~200KB) / 日志尾部（约 200KB） ==\n");
    match resolve_log_dir(&app, &state) {
        Ok(log_dir) => raw.push_str(&crate::core::diagnostics::collect_log_tail(
            &log_dir,
            200 * 1024,
        )),
        Err(_) => raw.push_str("(log directory unavailable / 日志目录不可用)\n"),
    }

    // Defense in depth: redact the entire bundle with the user's rules so that
    // any secret/path that slipped into a scalar field is also scrubbed.
    let final_text =
        redact_text_localized(&raw, &rules, is_english_language(&settings.language)).redacted;
    // Also scrub the machine-specific home directory regardless of whether the
    // user enabled the `user_paths` rule, so paths like
    // `C:\Users\<name>\AppData\...` never appear in the bundle.
    let final_text = crate::core::diagnostics::scrub_user_profile(&final_text);
    std::fs::write(&path, final_text.as_bytes())
        .map_err(|e| format!("无法写入诊断包 / cannot write diagnostics bundle: {e}"))?;
    Ok(path.to_string_lossy().into_owned())
}

#[tauri::command]
pub fn set_window_mode(app: AppHandle, state: State<'_, Arc<AppState>>, mode: String) {
    let pos = if mode == "quick" {
        app.get_webview_window("main")
            .and_then(|win| compute_quick_position_for_window(&win, &state))
    } else {
        None
    };
    apply_window_mode_at(&app, &state, &mode, pos);
}

#[tauri::command]
pub fn minimize_window(app: AppHandle, state: State<'_, Arc<AppState>>) {
    if let Some(win) = app.get_webview_window("main") {
        if state.get_settings().minimize_to_tray {
            let _ = win.hide();
        } else {
            let _ = win.minimize();
        }
    }
}

#[tauri::command]
pub fn close_window(app: AppHandle, state: State<'_, Arc<AppState>>) {
    if let Some(win) = app.get_webview_window("main") {
        if state.get_settings().minimize_to_tray {
            let _ = win.hide();
        } else {
            app.exit(0);
        }
    }
}

#[tauri::command]
pub fn toggle_maximize(app: AppHandle) {
    if let Some(win) = app.get_webview_window("main") {
        if win.is_maximized().unwrap_or(false) {
            let _ = win.unmaximize();
        } else {
            let _ = win.maximize();
        }
    }
}

// ============================================================================
// Feature 1: Offline Windows.Media.Ocr
// ============================================================================

#[tauri::command]
pub fn get_ocr_status() -> OcrStatus {
    query_ocr_status()
}

#[tauri::command]
pub fn run_ocr_for_item(
    app: AppHandle,
    state: State<'_, Arc<AppState>>,
    item_id: String,
) -> Result<String, String> {
    let text = state.run_ocr_for_item(&item_id)?;
    let _ = app.emit("history-updated", state.get_history_summaries());
    Ok(text)
}

#[tauri::command]
pub fn backfill_image_ocr(state: State<'_, Arc<AppState>>) -> usize {
    state.backfill_image_ocr()
}

// ============================================================================
// Feature 2: Privacy Redactor
// ============================================================================

#[tauri::command]
pub fn preview_redaction(
    state: State<'_, Arc<AppState>>,
    text: String,
    rules: Option<RedactorRules>,
) -> RedactionResult {
    let settings = state.get_settings();
    let active_rules = rules.unwrap_or(settings.redactor_rules);
    redact_text_localized(
        &text,
        &active_rules,
        is_english_language(&settings.language),
    )
}

#[tauri::command]
pub fn copy_redacted(
    app: AppHandle,
    state: State<'_, Arc<AppState>>,
    item_id: Option<String>,
    raw_text: Option<String>,
    rules: Option<RedactorRules>,
    paste_after: Option<bool>,
) -> Result<RedactionResult, String> {
    let source = if let Some(raw) = raw_text {
        raw
    } else if let Some(ref id) = item_id {
        state
            .history
            .read()
            .iter()
            .find(|i| &i.id == id)
            .map(|i| {
                if i.item_type == "image" {
                    i.ocr_text.clone().unwrap_or_default()
                } else {
                    i.content.clone()
                }
            })
            .unwrap_or_default()
    } else {
        state.read_live_clipboard_text(None)
    };

    let settings = state.get_settings();
    let active_rules = rules.unwrap_or(settings.redactor_rules);
    let result = redact_text_localized(
        &source,
        &active_rules,
        is_english_language(&settings.language),
    );
    state.write_raw_text_silent(&result.redacted)?;

    let should_paste = paste_after.unwrap_or(false) && state.get_settings().quick_paste;
    if should_paste {
        let target = state.foreground.take_quick_paste_target();
        if let Some(win) = app.get_webview_window("main") {
            let _ = win.hide();
        }
        if let Some(target) = target {
            std::thread::spawn(move || {
                std::thread::sleep(std::time::Duration::from_millis(55));
                send_targeted_paste(&target);
            });
        }
    }

    Ok(result)
}

// ============================================================================
// Feature 3: Active Foreground Target
// ============================================================================

#[tauri::command]
pub fn get_active_target(state: State<'_, Arc<AppState>>) -> Option<ForegroundTarget> {
    state.foreground.peek_quick_paste_target()
}

// ============================================================================
// Feature 4: Smart Actions & Pipelines
// ============================================================================

#[tauri::command]
pub fn get_smart_actions(
    state: State<'_, Arc<AppState>>,
    item_id: Option<String>,
    raw_text: Option<String>,
) -> Vec<SmartActionPreview> {
    let settings = state.get_settings();
    let item = item_id
        .as_deref()
        .and_then(|id| state.history.read().iter().find(|i| i.id == id).cloned());
    let content =
        raw_text.unwrap_or_else(|| item.as_ref().map(|i| i.content.clone()).unwrap_or_default());
    let live_clip = state.read_live_clipboard_text(Some(&content));
    let active_app = state
        .foreground
        .peek_quick_paste_target()
        .map(|t| t.workspace);

    detect_smart_actions(
        item.as_ref(),
        &content,
        &settings.redactor_rules,
        &live_clip,
        active_app.as_deref(),
        is_english_language(&settings.language),
    )
}

#[tauri::command]
pub fn run_smart_action(
    app: AppHandle,
    state: State<'_, Arc<AppState>>,
    item_id: Option<String>,
    raw_text: Option<String>,
    action_id: String,
    paste_after: Option<bool>,
) -> Result<SmartActionExecResult, String> {
    let settings = state.get_settings();
    let item = item_id
        .as_deref()
        .and_then(|id| state.history.read().iter().find(|i| i.id == id).cloned());
    let content =
        raw_text.unwrap_or_else(|| item.as_ref().map(|i| i.content.clone()).unwrap_or_default());
    let live_clip = state.read_live_clipboard_text(Some(&content));
    let active_app = state
        .foreground
        .peek_quick_paste_target()
        .map(|t| t.workspace);

    let (title, output) = execute_smart_action(
        item.as_ref(),
        &content,
        &action_id,
        &settings.redactor_rules,
        &live_clip,
        active_app.as_deref(),
        is_english_language(&settings.language),
    )?;

    state.write_raw_text_silent(&output)?;

    let do_paste = paste_after.unwrap_or(false) && settings.quick_paste;
    if do_paste {
        let target = state.foreground.take_quick_paste_target();
        if let Some(win) = app.get_webview_window("main") {
            let _ = win.hide();
        }
        if let Some(target) = target {
            std::thread::spawn(move || {
                std::thread::sleep(std::time::Duration::from_millis(55));
                send_targeted_paste(&target);
            });
        }
    }

    Ok(SmartActionExecResult {
        action_id,
        title,
        output,
        pasted: do_paste,
    })
}

// ============================================================================
// Feature 5: Dynamic Prompt Templates & Auto-Advance Paste Queue
// ============================================================================

#[tauri::command]
pub fn render_template_preview(
    state: State<'_, Arc<AppState>>,
    template: String,
    template_inputs: Option<std::collections::HashMap<String, String>>,
) -> TemplateRenderResult {
    let settings = state.get_settings();
    let live = state.read_live_clipboard_text(Some(&template));
    let active_app = state
        .foreground
        .peek_quick_paste_target()
        .map(|t| t.workspace);
    render_template_with_inputs(
        &template,
        &live,
        &settings.redactor_rules,
        active_app.as_deref(),
        template_inputs.as_ref(),
    )
}

#[tauri::command]
pub fn get_paste_queue_state(state: State<'_, Arc<AppState>>) -> PasteQueueState {
    state.paste_queue.snapshot()
}

#[tauri::command]
pub fn start_paste_queue(
    app: AppHandle,
    state: State<'_, Arc<AppState>>,
    ids: Vec<String>,
    auto_advance: Option<bool>,
    hide_window: Option<bool>,
) -> Result<PasteQueueState, String> {
    let history = state.history.read().clone();
    // Preserve exact user selection order!
    let mut items = Vec::with_capacity(ids.len());
    for id in ids {
        if let Some(item) = history.iter().find(|i| i.id == id) {
            items.push(item.clone());
        }
    }
    if items.is_empty() {
        return Err("请至少选择一条记录开启连填队列".to_string());
    }

    let auto = auto_advance.unwrap_or(true);
    let app_cb = app.clone();
    let state_cb = state.inner().clone();
    let on_ctrl_v = Arc::new(move || {
        let (next_state, next_entry, finished) = state_cb.paste_queue.advance();
        if let Some(entry) = next_entry {
            let _ = state_cb.write_paste_queue_entry(&entry);
        }
        let _ = app_cb.emit("paste-queue-updated", &next_state);
        if finished {
            let _ = app_cb.emit("paste-queue-finished", ());
        }
    });

    let (queue_state, first_entry) = state.paste_queue.start(items, auto, on_ctrl_v);
    if let Some(entry) = first_entry {
        state.write_paste_queue_entry(&entry)?;
    }
    let _ = app.emit("paste-queue-updated", &queue_state);

    if hide_window.unwrap_or(false) {
        if let Some(win) = app.get_webview_window("main") {
            let _ = win.hide();
        }
    }

    Ok(queue_state)
}

#[tauri::command]
pub fn advance_paste_queue(
    app: AppHandle,
    state: State<'_, Arc<AppState>>,
) -> Result<PasteQueueState, String> {
    let (next_state, next_entry, finished) = state.paste_queue.advance();
    if let Some(entry) = next_entry {
        state.write_paste_queue_entry(&entry)?;
    }
    let _ = app.emit("paste-queue-updated", &next_state);
    if finished {
        let _ = app.emit("paste-queue-finished", ());
    }
    Ok(next_state)
}

#[tauri::command]
pub fn step_back_paste_queue(
    app: AppHandle,
    state: State<'_, Arc<AppState>>,
) -> Result<PasteQueueState, String> {
    let (next_state, entry) = state.paste_queue.step_back();
    if let Some(entry) = entry {
        state.write_paste_queue_entry(&entry)?;
    }
    let _ = app.emit("paste-queue-updated", &next_state);
    Ok(next_state)
}

#[tauri::command]
pub fn stop_paste_queue(app: AppHandle, state: State<'_, Arc<AppState>>) -> PasteQueueState {
    let next_state = state.paste_queue.stop();
    let _ = app.emit("paste-queue-updated", &next_state);
    next_state
}

// ============================================================================
// Feature 6: Screenshot OCR Auto-Masking & Encrypted Archive (.cmbackup)
// ============================================================================

#[tauri::command]
pub async fn detect_image_sensitive_regions(
    state: State<'_, Arc<AppState>>,
    item_id: String,
    rules: Option<RedactorRules>,
) -> Result<Vec<OcrSensitiveRegion>, String> {
    let (image_path, active_rules, is_en) = {
        let settings = state.get_settings();
        let path = state
            .history
            .read()
            .iter()
            .find(|i| i.id == item_id && i.item_type == "image")
            .and_then(|i| i.image_path.clone())
            .ok_or_else(|| "Image item not found".to_string())?;
        (
            path,
            rules.unwrap_or(settings.redactor_rules),
            is_english_language(&settings.language),
        )
    };
    let png_bytes = state
        .images
        .read_image_bytes(&image_path)
        .ok_or_else(|| "Failed to read cached image".to_string())?;

    tauri::async_runtime::spawn_blocking(move || {
        crate::win32::ocr::detect_sensitive_boxes_in_image(&png_bytes, &active_rules, is_en)
    })
    .await
    .map_err(|e| format!("OCR box task failed: {e}"))?
}

#[tauri::command]
pub async fn apply_image_redaction(
    app: AppHandle,
    state: State<'_, Arc<AppState>>,
    item_id: String,
    regions: Vec<ImageMaskRegion>,
    save_as_new: Option<bool>,
    paste_after: Option<bool>,
) -> Result<ImageRedactionResult, String> {
    let st = state.inner().clone();
    let save_new = save_as_new.unwrap_or(false);
    let (new_item_id, history) = tauri::async_runtime::spawn_blocking(move || {
        st.apply_redacted_image(&item_id, &regions, save_new)
    })
    .await
    .map_err(|e| format!("Image redaction task failed: {e}"))??;
    let history = summarize_history(&history);
    if new_item_id.is_some() {
        let _ = app.emit("history-updated", &history);
    }
    let pasted = paste_after.unwrap_or(false) && state.get_settings().quick_paste;
    if pasted {
        let target = state.foreground.take_quick_paste_target();
        if let Some(win) = app.get_webview_window("main") {
            let _ = win.hide();
        }
        if let Some(target) = target {
            std::thread::spawn(move || {
                std::thread::sleep(std::time::Duration::from_millis(55));
                send_targeted_paste(&target);
            });
        }
    }
    Ok(ImageRedactionResult {
        copied: true,
        pasted,
        new_item_id,
        history,
    })
}

#[tauri::command]
pub async fn export_encrypted_backup(
    state: State<'_, Arc<AppState>>,
    dest_path: String,
    passphrase: String,
    include_images: Option<bool>,
) -> Result<usize, String> {
    let st = state.inner().clone();
    let inc = include_images.unwrap_or(true);
    tauri::async_runtime::spawn_blocking(move || st.export_cmbackup(&dest_path, &passphrase, inc))
        .await
        .map_err(|e| format!("Encrypted backup export task failed: {e}"))?
}

#[tauri::command]
pub async fn import_encrypted_backup(
    app: AppHandle,
    state: State<'_, Arc<AppState>>,
    src_path: String,
    passphrase: String,
    mode: Option<String>,
) -> Result<ImportHistoryResult, String> {
    let st = state.inner().clone();
    let m = mode.unwrap_or_else(|| "merge".to_string());
    let mut res = tauri::async_runtime::spawn_blocking(move || {
        st.import_cmbackup(&src_path, &passphrase, &m)
    })
    .await
    .map_err(|e| format!("Encrypted backup import task failed: {e}"))??;
    res.history = summarize_history(&res.history);
    let settings = state.get_settings();
    apply_restored_settings_effects(&app, &settings);
    let _ = app.emit("history-updated", &res.history);
    let _ = app.emit("settings-updated", &settings);
    let _ = app.emit("storage-health-changed", state.get_storage_health());
    Ok(res)
}

// ============================================================================
// Zero-Cloud Encrypted Folder Sync
// ============================================================================

#[tauri::command]
pub fn get_sync_status(state: State<'_, Arc<AppState>>) -> FolderSyncStatus {
    state.get_sync_status()
}

#[tauri::command]
pub async fn configure_folder_sync(
    app: AppHandle,
    state: State<'_, Arc<AppState>>,
    sync_dir: String,
    passphrase: Option<String>,
    scope: Option<String>,
    interval_minutes: Option<u32>,
) -> Result<FolderSyncStatus, String> {
    let st = state.inner().clone();
    let sc = scope.unwrap_or_else(|| "favorites-and-templates".to_string());
    let iv = interval_minutes.unwrap_or(5);
    let (status, changed) = tauri::async_runtime::spawn_blocking(move || {
        st.configure_and_sync_folder(sync_dir, passphrase, sc, iv)
    })
    .await
    .map_err(|e| format!("Configure folder sync task failed: {e}"))??;
    let _ = app.emit("settings-updated", state.get_settings());
    if changed {
        let _ = app.emit("history-updated", state.get_history_summaries());
    }
    Ok(status)
}

#[tauri::command]
pub async fn run_folder_sync(
    app: AppHandle,
    state: State<'_, Arc<AppState>>,
) -> Result<FolderSyncStatus, String> {
    let st = state.inner().clone();
    let (status, changed) = tauri::async_runtime::spawn_blocking(move || st.run_folder_sync())
        .await
        .map_err(|e| format!("Folder sync task failed: {e}"))??;
    if changed {
        let _ = app.emit("history-updated", state.get_history_summaries());
    }
    Ok(status)
}

#[tauri::command]
pub fn disable_folder_sync(
    app: AppHandle,
    state: State<'_, Arc<AppState>>,
    clear_passphrase: Option<bool>,
) -> Result<FolderSyncStatus, String> {
    let status = state.disable_folder_sync(clear_passphrase.unwrap_or(false))?;
    let _ = app.emit("settings-updated", state.get_settings());
    Ok(status)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::storage::crypto::AppCipher;

    #[test]
    fn reveal_allowlist_permits_updates_dir_and_blocks_traversal() {
        let base = std::env::temp_dir().join(format!("cm-reveal-test-{}", uuid::Uuid::new_v4()));
        let images_dir = base.join("images");
        let updates_dir = base.join("updates");
        std::fs::create_dir_all(&images_dir).unwrap();
        std::fs::create_dir_all(&updates_dir).unwrap();

        let installer = updates_dir.join("ClipMaster_2.1.3_x64-setup.exe");
        let outside = base.join("secret.txt");
        std::fs::write(&installer, b"exe").unwrap();
        std::fs::write(&outside, b"secret").unwrap();

        let images = ImagePipeline::new(images_dir, AppCipher::from_raw_key([9u8; 32])).unwrap();
        let history = vec![ClipboardItem {
            id: "1".to_string(),
            title: None,
            content: r"C:\Temp\recorded.txt".to_string(),
            html: None,
            rtf: None,
            has_html: false,
            has_rtf: false,
            item_type: "file-path".to_string(),
            timestamp: 1,
            pinned: false,
            favorited: false,
            copy_count: 1,
            first_timestamp: 1,
            copy_timestamps: vec![1],
            workspace: None,
            workspace_manual: false,
            source_application: None,
            image_path: None,
            files: Some(vec![r"C:\Temp\recorded.txt".to_string()]),
            tags: Vec::new(),
            ocr_text: None,
        }];

        assert!(is_allowed_reveal_path(
            &installer.to_string_lossy(),
            &history,
            &images,
            &updates_dir
        ));
        let traversal = updates_dir.join("..").join("secret.txt");
        assert!(!is_allowed_reveal_path(
            &traversal.to_string_lossy(),
            &history,
            &images,
            &updates_dir
        ));
        assert!(!is_allowed_reveal_path(
            &outside.to_string_lossy(),
            &history,
            &images,
            &updates_dir
        ));
        assert!(!is_allowed_reveal_path(
            r"C:\Windows\nonexistent-clipmaster-99999.txt",
            &history,
            &images,
            &updates_dir
        ));
        assert!(is_allowed_reveal_path(
            r"C:\Temp\recorded.txt",
            &history,
            &images,
            &updates_dir
        ));

        let _ = std::fs::remove_dir_all(&base);
    }
}
