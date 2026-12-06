use crate::core::state::AppState;
use crate::models::{
    BatchUpdateItemPatch, ClipboardItem, ClipboardItemDraft, CopyOptions, CreateItemResult,
    DataSecurityStatus, DeleteItemsResult, HotkeyStatus, ImageCacheCleanupResult, ImageInfoPayload,
    ImportHistoryResult, LegacyImportOptions, LegacyImportResult, LegacyInspectResult,
    PrivacyState, Settings, StorageHealth, UpdateItemPatch,
};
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

    if old.window_width != next.window_width || old.window_height != next.window_height {
        if *state.view_mode.read() == "quick" {
            apply_window_mode(&app, &state, "quick");
        }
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
    let opts = options.unwrap_or(CopyOptions {
        paste_after_copy: false,
        plain_text_only: false,
    });
    let settings = state.get_settings();
    let history = state.copy_item_to_clipboard(
        item_id.as_deref(),
        raw_text.as_deref(),
        opts.plain_text_only,
    )?;
    let _ = app.emit("history-updated", &history);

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
