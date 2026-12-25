use crate::core::state::AppState;
use crate::models::{
    BatchUpdateItemPatch, ClipboardItem, ClipboardItemDraft, CopyOptions, CreateItemResult,
    DeleteItemsResult, HistoryDelta, UpdateItemPatch,
};
use crate::win32::quick_paste::send_targeted_paste;
use std::sync::Arc;
use tauri::{AppHandle, Emitter, Manager, State};

#[tauri::command]
pub fn get_history(state: State<'_, Arc<AppState>>) -> Vec<ClipboardItem> {
    state.get_history_summaries()
}

#[tauri::command]
pub fn get_item_detail(state: State<'_, Arc<AppState>>, id: String) -> Option<ClipboardItem> {
    state.get_item_detail(&id)
}

#[tauri::command]
pub fn search_history_ids(
    state: State<'_, Arc<AppState>>,
    query: String,
    limit: Option<usize>,
) -> Vec<String> {
    state.search_history_ids(&query, limit)
}

#[tauri::command]
pub fn copy_to_clipboard(
    app: AppHandle,
    state: State<'_, Arc<AppState>>,
    item_id: Option<String>,
    raw_text: Option<String>,
    options: Option<CopyOptions>,
) -> Result<HistoryDelta, String> {
    let opts = options.unwrap_or_default();
    let settings = state.get_settings();
    let (delta, context_notice) =
        state.copy_item_to_clipboard(item_id.as_deref(), raw_text.as_deref(), &opts)?;
    if !delta.upserted.is_empty() || !delta.deleted_ids.is_empty() {
        let _ = app.emit("history-delta", &delta);
    }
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

    Ok(delta)
}

#[tauri::command]
pub fn create_item(
    app: AppHandle,
    state: State<'_, Arc<AppState>>,
    draft: ClipboardItemDraft,
) -> Result<CreateItemResult, String> {
    let res = state.create_item(draft)?;
    if !res.delta.upserted.is_empty() || !res.delta.deleted_ids.is_empty() {
        let _ = app.emit("history-delta", &res.delta);
    }
    Ok(res)
}

#[tauri::command]
pub fn update_item(
    app: AppHandle,
    state: State<'_, Arc<AppState>>,
    id: String,
    patch: UpdateItemPatch,
) -> Result<HistoryDelta, String> {
    let delta = state.update_item(&id, patch)?;
    let _ = app.emit("history-delta", &delta);
    Ok(delta)
}

#[tauri::command]
pub fn update_item_tags(
    app: AppHandle,
    state: State<'_, Arc<AppState>>,
    id: String,
    tags: Vec<String>,
) -> Result<HistoryDelta, String> {
    let delta = state.update_item(
        &id,
        UpdateItemPatch {
            title: None,
            content: None,
            tags: Some(tags),
            workspace: None,
        },
    )?;
    let _ = app.emit("history-delta", &delta);
    Ok(delta)
}

#[tauri::command]
pub fn toggle_pin(app: AppHandle, state: State<'_, Arc<AppState>>, id: String) -> HistoryDelta {
    let delta = state.toggle_pin(&id);
    let _ = app.emit("history-delta", &delta);
    delta
}

#[tauri::command]
pub fn toggle_favorite(
    app: AppHandle,
    state: State<'_, Arc<AppState>>,
    id: String,
) -> HistoryDelta {
    let delta = state.toggle_favorite(&id);
    let _ = app.emit("history-delta", &delta);
    delta
}

#[tauri::command]
pub fn batch_update_items(
    app: AppHandle,
    state: State<'_, Arc<AppState>>,
    ids: Vec<String>,
    patch: BatchUpdateItemPatch,
) -> HistoryDelta {
    let delta = state.batch_update_items(&ids, patch);
    let _ = app.emit("history-delta", &delta);
    delta
}

#[tauri::command]
pub fn delete_item(app: AppHandle, state: State<'_, Arc<AppState>>, id: String) -> HistoryDelta {
    let res = state.delete_items(&[id], 8000);
    let _ = app.emit("history-delta", &res.delta);
    res.delta
}

#[tauri::command]
pub fn delete_items(
    app: AppHandle,
    state: State<'_, Arc<AppState>>,
    ids: Vec<String>,
) -> DeleteItemsResult {
    let res = state.delete_items(&ids, 8000);
    let _ = app.emit("history-delta", &res.delta);
    res
}

#[tauri::command]
pub fn restore_items(
    app: AppHandle,
    state: State<'_, Arc<AppState>>,
    items: Vec<ClipboardItem>,
) -> HistoryDelta {
    let delta = state.restore_items(items);
    let _ = app.emit("history-delta", &delta);
    delta
}

#[tauri::command]
pub fn clear_history(app: AppHandle, state: State<'_, Arc<AppState>>) -> HistoryDelta {
    let delta = state.clear_history(false);
    let _ = app.emit("history-delta", &delta);
    delta
}

#[tauri::command]
pub fn clear_all_history(app: AppHandle, state: State<'_, Arc<AppState>>) -> HistoryDelta {
    let delta = state.clear_history(true);
    let _ = app.emit("history-delta", &delta);
    delta
}
