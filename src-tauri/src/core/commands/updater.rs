use crate::core::state::AppState;
use crate::core::updater::{self, DownloadResult, UpdateInfo};
use std::sync::Arc;
use tauri::{AppHandle, Emitter, State};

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

/// Launch a downloaded installer interactively. For portable builds running a
/// portable update binary, delegates atomic in-place replacement to the verified
/// downloaded executable and exits so the file lock can be released cleanly.
#[tauri::command]
pub fn launch_installer(
    app: AppHandle,
    state: State<'_, Arc<AppState>>,
    path: String,
) -> Result<(), String> {
    if state.is_full_app_locked() {
        return Err("App is locked".to_string());
    }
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
    let lower_name = name.to_lowercase();
    if !lower_name.ends_with(".exe") {
        return Err("refusing to launch a non-executable file".to_string());
    }

    if state.portable_mode && lower_name.contains("portable") {
        let current_exe = std::env::current_exe()
            .map_err(|e| format!("failed to locate current executable: {e}"))?;
        let parent = current_exe
            .parent()
            .ok_or_else(|| "cannot resolve portable directory".to_string())?;
        let probe = parent.join(format!(".clipmaster-write-probe-{}", std::process::id()));
        std::fs::write(&probe, b"ok").map_err(|e| {
            format!("便携目录不可写，无法原地更新 / Portable directory is not writable: {e}")
        })?;
        let _ = std::fs::remove_file(&probe);

        state.flush_quick_window_position();
        let pid = std::process::id().to_string();
        let mut cmd = std::process::Command::new(&canonical);
        cmd.arg("--apply-portable-update")
            .arg(&pid)
            .arg(&current_exe);
        if std::env::args().any(|a| a == "--portable") {
            cmd.arg("--relaunch-portable");
        }
        #[cfg(windows)]
        {
            use std::os::windows::process::CommandExt;
            cmd.creation_flags(0x0800_0000);
        }
        cmd.spawn()
            .map_err(|e| format!("failed to launch portable updater: {e}"))?;
        app.exit(0);
        return Ok(());
    }

    std::process::Command::new(&canonical)
        .spawn()
        .map_err(|e| format!("failed to launch installer: {e}"))?;
    Ok(())
}
