use super::settings_window::apply_restored_settings_effects;
use crate::core::state::AppState;
use crate::models::{
    FolderSyncStatus, HistoryDelta, ImportHistoryResult, LegacyImportOptions, LegacyImportResult,
    LegacyInspectResult, SyncDeviceInfo,
};
use std::sync::Arc;
use tauri::{AppHandle, Emitter, State};

#[tauri::command]
pub fn export_backup_json(state: State<'_, Arc<AppState>>) -> Result<String, String> {
    if state.is_full_app_locked() {
        return Err("App is locked".to_string());
    }
    state.export_backup_json()
}

#[tauri::command]
pub fn import_history(
    app: AppHandle,
    state: State<'_, Arc<AppState>>,
    payload: serde_json::Value,
    mode: Option<String>,
) -> Result<ImportHistoryResult, String> {
    if state.is_full_app_locked() {
        return Err("App is locked".to_string());
    }
    let res = state.import_history_json(payload, mode.as_deref().unwrap_or("merge"))?;
    let settings = state.get_settings();
    apply_restored_settings_effects(&app, &settings);
    let _ = app.emit("history-delta", &res.delta);
    let _ = app.emit("settings-updated", &settings);
    Ok(res)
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
    if state.is_full_app_locked() {
        return Err("App is locked".to_string());
    }
    let res = state.import_legacy_electron(options.unwrap_or_default())?;
    apply_restored_settings_effects(&app, &res.settings);
    let _ = app.emit("history-delta", &res.delta);
    let _ = app.emit("settings-updated", &res.settings);
    let _ = app.emit("storage-health-changed", state.get_storage_health());
    Ok(res)
}

#[tauri::command]
pub async fn export_encrypted_backup(
    state: State<'_, Arc<AppState>>,
    dest_path: String,
    passphrase: String,
    include_images: Option<bool>,
) -> Result<usize, String> {
    if state.is_full_app_locked() {
        return Err("App is locked".to_string());
    }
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
    if state.is_full_app_locked() {
        return Err("App is locked".to_string());
    }
    let st = state.inner().clone();
    let m = mode.unwrap_or_else(|| "merge".to_string());
    let res = tauri::async_runtime::spawn_blocking(move || {
        st.import_cmbackup(&src_path, &passphrase, &m)
    })
    .await
    .map_err(|e| format!("Encrypted backup import task failed: {e}"))??;
    let settings = state.get_settings();
    apply_restored_settings_effects(&app, &settings);
    let _ = app.emit("history-delta", &res.delta);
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
#[allow(clippy::too_many_arguments)]
pub async fn configure_folder_sync(
    app: AppHandle,
    state: State<'_, Arc<AppState>>,
    sync_dir: String,
    passphrase: Option<String>,
    scope: Option<String>,
    interval_minutes: Option<u32>,
    sync_favorite_images: Option<bool>,
    max_sync_image_kb: Option<u32>,
    sync_config: Option<bool>,
) -> Result<FolderSyncStatus, String> {
    if state.is_full_app_locked() {
        return Err("App is locked".to_string());
    }
    let st = state.inner().clone();
    let sc = scope.unwrap_or_else(|| "favorites-and-templates".to_string());
    let iv = interval_minutes.unwrap_or(5);
    let inc_imgs = sync_favorite_images.unwrap_or(false);
    let max_kb = max_sync_image_kb.unwrap_or(1024);
    let inc_cfg = sync_config.unwrap_or(false);
    let (status, changed, _cfg_changed) = tauri::async_runtime::spawn_blocking(move || {
        st.configure_and_sync_folder(sync_dir, passphrase, sc, iv, inc_imgs, max_kb, inc_cfg)
    })
    .await
    .map_err(|e| format!("Configure folder sync task failed: {e}"))??;
    // Always emit settings-updated so remote config bundle changes reflect immediately.
    let _ = app.emit("settings-updated", state.get_settings());
    if changed {
        let delta = HistoryDelta::reset(&state.get_public_history());
        let _ = app.emit("history-delta", &delta);
    }
    Ok(status)
}

#[tauri::command]
pub async fn run_folder_sync(
    app: AppHandle,
    state: State<'_, Arc<AppState>>,
) -> Result<FolderSyncStatus, String> {
    if state.is_full_app_locked() {
        return Err("App is locked".to_string());
    }
    let st = state.inner().clone();
    let (status, changed, cfg_changed) =
        tauri::async_runtime::spawn_blocking(move || st.run_folder_sync())
            .await
            .map_err(|e| format!("Folder sync task failed: {e}"))??;
    if cfg_changed {
        let _ = app.emit("settings-updated", state.get_settings());
    }
    if changed && !state.is_full_app_locked() {
        let delta = HistoryDelta::reset(&state.get_public_history());
        let _ = app.emit("history-delta", &delta);
    }
    Ok(status)
}

#[tauri::command]
pub fn list_sync_devices(state: State<'_, Arc<AppState>>) -> Vec<SyncDeviceInfo> {
    state.list_sync_devices()
}

#[tauri::command]
pub fn delete_sync_device_snapshot(
    state: State<'_, Arc<AppState>>,
    device_id: String,
) -> Result<Vec<SyncDeviceInfo>, String> {
    if state.is_full_app_locked() {
        return Err("App is locked".to_string());
    }
    state.delete_sync_device_snapshot(&device_id)
}

#[tauri::command]
pub fn disable_folder_sync(
    app: AppHandle,
    state: State<'_, Arc<AppState>>,
    clear_passphrase: Option<bool>,
) -> Result<FolderSyncStatus, String> {
    if state.is_full_app_locked() {
        return Err("App is locked".to_string());
    }
    let status = state.disable_folder_sync(clear_passphrase.unwrap_or(false))?;
    let _ = app.emit("settings-updated", state.get_settings());
    Ok(status)
}
