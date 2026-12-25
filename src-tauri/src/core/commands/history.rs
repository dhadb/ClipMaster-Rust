use crate::core::context_paste::resolve_paste_method;
use crate::core::state::AppState;
use crate::core::transforms::diff_texts as compute_text_diff;
use crate::models::{
    is_english_language, BatchUpdateItemPatch, ClipboardItem, ClipboardItemDraft, CopyOptions,
    CreateItemResult, DeleteItemsResult, HistoryDelta, TextDiffResult, UpdateItemPatch,
};
use crate::spawn_paste_with_feedback;
use crate::win32::drag_drop::{drag_temp_dir, start_native_drag_files, start_native_drag_text};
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
    let (delta, context_notice, typing_text) =
        state.copy_item_to_clipboard(item_id.as_deref(), raw_text.as_deref(), &opts)?;
    if !delta.upserted.is_empty() || !delta.deleted_ids.is_empty() {
        let _ = app.emit("history-delta", &delta);
    }
    let clear_status = state.get_clipboard_clear_status();
    if clear_status.active && opts.clear_clipboard_after_seconds.is_some_and(|s| s > 0) {
        let _ = app.emit("clipboard-clear-scheduled", &clear_status);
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
            let method = resolve_paste_method(Some(&target), &settings.context_paste);
            let is_en = is_english_language(&settings.language);
            spawn_paste_with_feedback(app.clone(), target, method, typing_text, is_en, 55);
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
    if !state.is_full_app_locked()
        && (!res.delta.upserted.is_empty() || !res.delta.deleted_ids.is_empty())
    {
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
    if !state.is_full_app_locked() {
        let _ = app.emit("history-delta", &delta);
    }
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
            trigger_keyword: None,
            content: None,
            vault: None,
            tags: Some(tags),
            workspace: None,
        },
    )?;
    if !state.is_full_app_locked() {
        let _ = app.emit("history-delta", &delta);
    }
    Ok(delta)
}

#[tauri::command]
pub fn toggle_pin(app: AppHandle, state: State<'_, Arc<AppState>>, id: String) -> HistoryDelta {
    let delta = state.toggle_pin(&id);
    if !state.is_full_app_locked() {
        let _ = app.emit("history-delta", &delta);
    }
    delta
}

#[tauri::command]
pub fn toggle_favorite(
    app: AppHandle,
    state: State<'_, Arc<AppState>>,
    id: String,
) -> HistoryDelta {
    let delta = state.toggle_favorite(&id);
    if !state.is_full_app_locked() {
        let _ = app.emit("history-delta", &delta);
    }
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
    if !state.is_full_app_locked() {
        let _ = app.emit("history-delta", &delta);
    }
    delta
}

#[tauri::command]
pub fn delete_item(app: AppHandle, state: State<'_, Arc<AppState>>, id: String) -> HistoryDelta {
    let res = state.delete_items(&[id], 8000);
    if !state.is_full_app_locked() {
        let _ = app.emit("history-delta", &res.delta);
    }
    res.delta
}

#[tauri::command]
pub fn delete_items(
    app: AppHandle,
    state: State<'_, Arc<AppState>>,
    ids: Vec<String>,
) -> DeleteItemsResult {
    let res = state.delete_items(&ids, 8000);
    if !state.is_full_app_locked() {
        let _ = app.emit("history-delta", &res.delta);
    }
    res
}

#[tauri::command]
pub fn restore_items(
    app: AppHandle,
    state: State<'_, Arc<AppState>>,
    items: Vec<ClipboardItem>,
) -> HistoryDelta {
    let delta = state.restore_items(items);
    if !state.is_full_app_locked() {
        let _ = app.emit("history-delta", &delta);
    }
    delta
}

#[tauri::command]
pub fn clear_history(app: AppHandle, state: State<'_, Arc<AppState>>) -> HistoryDelta {
    let delta = state.clear_history(false);
    if !state.is_full_app_locked() {
        let _ = app.emit("history-delta", &delta);
    }
    delta
}

#[tauri::command]
pub fn clear_all_history(app: AppHandle, state: State<'_, Arc<AppState>>) -> HistoryDelta {
    let delta = state.clear_history(true);
    if !state.is_full_app_locked() {
        let _ = app.emit("history-delta", &delta);
    }
    delta
}

#[tauri::command]
pub fn diff_texts(
    state: State<'_, Arc<AppState>>,
    left_id: String,
    right_id: String,
) -> Result<TextDiffResult, String> {
    let left = state
        .get_item_detail(&left_id)
        .ok_or_else(|| "Left item not found".to_string())?;
    let right = state
        .get_item_detail(&right_id)
        .ok_or_else(|| "Right item not found".to_string())?;
    let left_label = left.title.clone().unwrap_or_else(|| {
        left.content
            .lines()
            .next()
            .unwrap_or("A")
            .chars()
            .take(36)
            .collect()
    });
    let right_label = right.title.clone().unwrap_or_else(|| {
        right
            .content
            .lines()
            .next()
            .unwrap_or("B")
            .chars()
            .take(36)
            .collect()
    });
    let left_body = if left.item_type == "image" {
        left.ocr_text.unwrap_or_default()
    } else {
        left.content
    };
    let right_body = if right.item_type == "image" {
        right.ocr_text.unwrap_or_default()
    } else {
        right.content
    };
    Ok(compute_text_diff(
        &left_label,
        &left_body,
        &right_label,
        &right_body,
    ))
}

#[tauri::command]
pub fn get_vault_items(state: State<'_, Arc<AppState>>) -> Result<Vec<ClipboardItem>, String> {
    state.get_vault_items_summaries()
}

#[tauri::command]
pub fn toggle_item_vault(
    app: AppHandle,
    state: State<'_, Arc<AppState>>,
    id: String,
) -> Result<bool, String> {
    let (now_vault, delta) = state.toggle_item_vault(&id)?;
    let _ = app.emit("history-delta", &delta);
    Ok(now_vault)
}

#[tauri::command]
pub fn start_native_drag(state: State<'_, Arc<AppState>>, item_id: String) -> Result<(), String> {
    let item = state
        .get_item_detail(&item_id)
        .ok_or_else(|| "Item not found".to_string())?;
    if item.item_type == "image" {
        let img_path = item
            .image_path
            .as_deref()
            .ok_or_else(|| "Image path missing".to_string())?;
        let vc = if item.vault {
            state.current_vault_cipher()
        } else {
            None
        };
        let png = state
            .images
            .read_image_bytes_for_vault(img_path, vc.as_ref())
            .ok_or_else(|| "Failed to read cached image".to_string())?;
        let dir = drag_temp_dir();
        std::fs::create_dir_all(&dir)
            .map_err(|e| format!("Failed to create drag temp dir: {e}"))?;
        let stem = std::path::Path::new(img_path)
            .file_stem()
            .and_then(|s| s.to_str())
            .filter(|s| !s.is_empty())
            .unwrap_or(&item.id);
        let safe_stem: String = stem
            .chars()
            .filter(|c| c.is_ascii_alphanumeric() || *c == '-' || *c == '_')
            .take(64)
            .collect();
        let temp_file = dir.join(format!("clip-{safe_stem}.png"));
        std::fs::write(&temp_file, &png)
            .map_err(|e| format!("Failed to write temp drag image: {e}"))?;
        return start_native_drag_files(vec![temp_file.to_string_lossy().into_owned()]);
    }
    if item.item_type == "file-list" {
        if let Some(files) = item.files {
            if !files.is_empty() {
                return start_native_drag_files(files);
            }
        }
    }
    start_native_drag_text(item.content)
}
