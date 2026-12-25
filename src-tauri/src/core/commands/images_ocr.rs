use crate::core::state::AppState;
use crate::models::{
    is_english_language, ImageCacheCleanupResult, ImageInfoPayload, ImageMaskRegion,
    ImageRedactionResult, OcrSensitiveRegion, OcrStatus, RedactorRules,
};
use crate::win32::ocr::query_ocr_status;
use crate::win32::quick_paste::send_targeted_paste;
use std::sync::Arc;
use tauri::{AppHandle, Emitter, Manager, State};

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
    if let Some(item) = state.get_item_detail(&item_id) {
        let total = state.history.read().len();
        let delta = crate::models::HistoryDelta::upsert(vec![item.to_summary()], Vec::new(), total);
        let _ = app.emit("history-delta", &delta);
    }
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
    let (new_item_id, delta) = tauri::async_runtime::spawn_blocking(move || {
        st.apply_redacted_image(&item_id, &regions, save_new)
    })
    .await
    .map_err(|e| format!("Image redaction task failed: {e}"))??;
    if new_item_id.is_some() {
        let _ = app.emit("history-delta", &delta);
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
        delta,
    })
}
