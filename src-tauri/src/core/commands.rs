use crate::core::redactor::redact_text;
use crate::core::state::AppState;
use crate::core::template::render_template;
use crate::core::transforms::{detect_smart_actions, execute_smart_action};
use crate::core::updater::{self, DownloadResult, UpdateInfo};
use crate::models::{
    BatchUpdateItemPatch, ClipboardItem, ClipboardItemDraft, CopyOptions, CreateItemResult,
    DataSecurityStatus, DeleteItemsResult, HotkeyStatus, ImageCacheCleanupResult, ImageInfoPayload,
    ImportHistoryResult, LegacyImportOptions, LegacyImportResult, LegacyInspectResult, OcrStatus,
    PasteQueueState, PrivacyState, RedactionResult, RedactorRules, Settings, SmartActionExecResult,
    SmartActionPreview, StorageHealth, TemplateRenderResult, UpdateItemPatch,
};
use crate::win32::foreground::ForegroundTarget;
use crate::win32::ocr::query_ocr_status;
use crate::win32::quick_paste::send_targeted_paste;
use crate::{apply_window_mode, apply_window_vibrancy, register_app_hotkeys};
use std::sync::Arc;
use tauri::{AppHandle, Emitter, Manager, State};
use tauri_plugin_autostart::ManagerExt as AutostartExt;

#[tauri::command]
pub fn get_history(state: State<'_, Arc<AppState>>) -> Vec<ClipboardItem> {
    state.get_history()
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
pub async fn check_update(app: AppHandle) -> Result<UpdateInfo, String> {
    let current = app.package_info().version.to_string();
    tauri::async_runtime::spawn_blocking(move || updater::fetch_latest(&current))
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
        apply_window_mode(&app, &state, "quick");
    }

    let _ = app.emit("settings-updated", &next);
    if retention_changed {
        let _ = app.emit("history-updated", state.get_history());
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
    let _ = app.emit("history-updated", &history);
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

    Ok(history)
}

#[tauri::command]
pub fn create_item(
    app: AppHandle,
    state: State<'_, Arc<AppState>>,
    draft: ClipboardItemDraft,
) -> Result<CreateItemResult, String> {
    let res = state.create_item(draft)?;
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
    let history = state.update_item(&id, patch)?;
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
    let history = state.update_item(
        &id,
        UpdateItemPatch {
            content: None,
            tags: Some(tags),
            workspace: None,
        },
    )?;
    let _ = app.emit("history-updated", &history);
    Ok(history)
}

#[tauri::command]
pub fn toggle_pin(
    app: AppHandle,
    state: State<'_, Arc<AppState>>,
    id: String,
) -> Vec<ClipboardItem> {
    let history = state.toggle_pin(&id);
    let _ = app.emit("history-updated", &history);
    history
}

#[tauri::command]
pub fn toggle_favorite(
    app: AppHandle,
    state: State<'_, Arc<AppState>>,
    id: String,
) -> Vec<ClipboardItem> {
    let history = state.toggle_favorite(&id);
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
    let history = state.batch_update_items(&ids, patch);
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
    let _ = app.emit("history-updated", &res.history);
    res.history
}

#[tauri::command]
pub fn delete_items(
    app: AppHandle,
    state: State<'_, Arc<AppState>>,
    ids: Vec<String>,
) -> DeleteItemsResult {
    let res = state.delete_items(&ids, 8000);
    let _ = app.emit("history-updated", &res.history);
    res
}

#[tauri::command]
pub fn restore_items(
    app: AppHandle,
    state: State<'_, Arc<AppState>>,
    items: Vec<ClipboardItem>,
) -> Vec<ClipboardItem> {
    let history = state.restore_items(items);
    let _ = app.emit("history-updated", &history);
    history
}

#[tauri::command]
pub fn clear_history(app: AppHandle, state: State<'_, Arc<AppState>>) -> Vec<ClipboardItem> {
    let history = state.clear_history(false);
    let _ = app.emit("history-updated", &history);
    history
}

#[tauri::command]
pub fn clear_all_history(app: AppHandle, state: State<'_, Arc<AppState>>) -> Vec<ClipboardItem> {
    let history = state.clear_history(true);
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
    let res = state.import_history_json(payload, mode.as_deref().unwrap_or("merge"))?;
    let _ = app.emit("history-updated", &res.history);
    let _ = app.emit("settings-updated", state.get_settings());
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
    let res = state.import_legacy_electron(options.unwrap_or_default())?;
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

#[tauri::command]
pub fn show_file_in_folder(state: State<'_, Arc<AppState>>, file_path: String) -> bool {
    let trimmed = file_path.trim();
    if trimmed.is_empty() {
        return false;
    }
    // Security allowlist: only reveal paths recorded in history or inside our own imagesDir
    let candidate = trimmed.to_lowercase();
    let allowed = state.history.read().iter().any(|item| {
        item.files
            .as_deref()
            .unwrap_or(&[])
            .iter()
            .any(|f| f.trim().to_lowercase() == candidate)
            || item.content.trim().to_lowercase() == candidate
    }) || state.images.resolve_safe_path(trimmed).is_some();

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

/// Absolute path of the directory where ClipMaster writes its log files. This is
/// the same directory tauri-plugin-log resolves for its `LogDir` target.
#[tauri::command]
pub fn get_log_dir(app: AppHandle) -> Result<String, String> {
    app.path()
        .app_log_dir()
        .map(|p| p.to_string_lossy().into_owned())
        .map_err(|e| format!("无法定位日志目录 / cannot resolve log directory: {e}"))
}

/// Reveal the log directory in Windows Explorer. The directory is created on
/// demand so the button works even before the first log line is written.
/// (`show_file_in_folder` is intentionally not reused: it is allowlist-scoped to
/// history/image paths and uses `/select,`, whereas here we open a folder.)
#[tauri::command]
pub fn open_log_dir(app: AppHandle) -> Result<bool, String> {
    let dir = app
        .path()
        .app_log_dir()
        .map_err(|e| format!("无法定位日志目录 / cannot resolve log directory: {e}"))?;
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

#[tauri::command]
pub fn set_window_mode(app: AppHandle, state: State<'_, Arc<AppState>>, mode: String) {
    apply_window_mode(&app, &state, &mode);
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
    let _ = app.emit("history-updated", state.get_history());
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
    let active_rules = rules.unwrap_or_else(|| state.get_settings().redactor_rules);
    redact_text(&text, &active_rules)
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

    let active_rules = rules.unwrap_or_else(|| state.get_settings().redactor_rules);
    let result = redact_text(&source, &active_rules);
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
) -> TemplateRenderResult {
    let settings = state.get_settings();
    let live = state.read_live_clipboard_text(Some(&template));
    let active_app = state
        .foreground
        .peek_quick_paste_target()
        .map(|t| t.workspace);
    render_template(
        &template,
        &live,
        &settings.redactor_rules,
        active_app.as_deref(),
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
