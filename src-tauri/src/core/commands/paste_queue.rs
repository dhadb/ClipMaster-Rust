use crate::core::state::AppState;
use crate::models::PasteQueueState;
use std::sync::Arc;
use tauri::{AppHandle, Emitter, Manager, State};

#[tauri::command]
pub fn get_paste_queue_state(state: State<'_, Arc<AppState>>) -> PasteQueueState {
    if state.is_full_app_locked() {
        return PasteQueueState {
            active: false,
            auto_advance: false,
            current_index: 0,
            total: 0,
            entries: Vec::new(),
        };
    }
    if !state.is_vault_accessible() && state.paste_queue.contains_vault_entries() {
        return state.paste_queue.stop();
    }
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
    if state.is_full_app_locked() {
        return Err("App is locked".to_string());
    }
    let vault_ok = state.is_vault_accessible();
    let history = state.history.read().clone();
    // Preserve exact user selection order!
    let mut items = Vec::with_capacity(ids.len());
    for id in ids {
        if let Some(item) = history.iter().find(|i| i.id == id) {
            if item.vault && !vault_ok {
                continue;
            }
            items.push((**item).clone());
        }
    }
    if items.is_empty() {
        return Err("请至少选择一条记录开启连填队列".to_string());
    }

    let auto = auto_advance.unwrap_or(true);
    let app_cb = app.clone();
    let state_cb = state.inner().clone();
    let on_ctrl_v = Arc::new(move || {
        if state_cb.is_full_app_locked()
            || (!state_cb.is_vault_accessible() && state_cb.paste_queue.contains_vault_entries())
        {
            let stopped = state_cb.paste_queue.stop();
            let _ = app_cb.emit("paste-queue-updated", &stopped);
            return;
        }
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
    if state.is_full_app_locked() {
        return Err("App is locked".to_string());
    }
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
    if state.is_full_app_locked() {
        return Err("App is locked".to_string());
    }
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
