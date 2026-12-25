use crate::core::context_paste::resolve_paste_method;
use crate::core::qr::{decode_qr_from_image_bytes, generate_qr_svg as build_qr_svg};
use crate::core::state::AppState;
use crate::models::{
    is_english_language, ImageCacheCleanupResult, ImageInfoPayload, ImageMaskRegion,
    ImageRedactionResult, OcrSensitiveRegion, OcrStatus, RedactorRules, ScreenCaptureResult,
};
use crate::spawn_paste_with_feedback;
use crate::win32::ocr::{query_ocr_status, recognize_image_bytes};
use crate::win32::screen_capture::{capture_virtual_screen, crop_normalized_png, sample_pixel_hex};
use base64::engine::general_purpose::STANDARD as B64;
use base64::Engine;
use std::sync::Arc;
use tauri::{
    AppHandle, Emitter, Manager, PhysicalPosition, PhysicalSize, State, WebviewUrl,
    WebviewWindowBuilder,
};

fn resolve_accessible_image_vault(state: &AppState, image_path: &str) -> Option<bool> {
    if state.is_full_app_locked() {
        return None;
    }
    let target = state.images.resolve_safe_path(image_path)?;
    let vault_ok = state.is_vault_accessible();
    let guard = state.history.read();
    guard.iter().find_map(|i| {
        if (!i.vault || vault_ok)
            && i.image_path
                .as_deref()
                .and_then(|p| state.images.resolve_safe_path(p))
                .is_some_and(|p| p == target)
        {
            Some(i.vault)
        } else {
            None
        }
    })
}

fn restore_main_if_needed(app: &AppHandle, state: &AppState) {
    let restore = state
        .capture_restore_main
        .swap(false, std::sync::atomic::Ordering::SeqCst);
    if restore {
        if let Some(main) = app.get_webview_window("main") {
            let _ = main.show();
            let _ = main.set_focus();
        }
    }
}

#[tauri::command]
pub fn get_image_data_url(
    state: State<'_, Arc<AppState>>,
    image_path: String,
    size: Option<String>,
) -> Option<String> {
    let is_vault = resolve_accessible_image_vault(&state, &image_path)?;
    let vc = if is_vault {
        state.current_vault_cipher()
    } else {
        None
    };
    state.images.get_data_url_for_vault(
        &image_path,
        size.as_deref().unwrap_or("thumb"),
        vc.as_ref(),
    )
}

#[tauri::command]
pub fn get_image_info(
    state: State<'_, Arc<AppState>>,
    image_path: String,
) -> Option<ImageInfoPayload> {
    let is_vault = resolve_accessible_image_vault(&state, &image_path)?;
    let vc = if is_vault {
        state.current_vault_cipher()
    } else {
        None
    };
    state
        .images
        .get_image_info_for_vault(&image_path, vc.as_ref())
}

#[tauri::command]
pub fn save_image_as(
    state: State<'_, Arc<AppState>>,
    image_path: String,
    dest_path: String,
) -> Result<bool, String> {
    if state.is_full_app_locked() {
        return Err("App is locked".to_string());
    }
    let is_vault = resolve_accessible_image_vault(&state, &image_path)
        .ok_or_else(|| "Vault is locked".to_string())?;
    let vc = if is_vault {
        state.current_vault_cipher()
    } else {
        None
    };
    let bytes = state
        .images
        .read_image_bytes_for_vault(&image_path, vc.as_ref())
        .ok_or_else(|| "Image file not found or unreadable".to_string())?;
    std::fs::write(&dest_path, bytes).map_err(|e| format!("Failed to save image: {e}"))?;
    Ok(true)
}

#[tauri::command]
pub fn cleanup_image_cache(state: State<'_, Arc<AppState>>) -> ImageCacheCleanupResult {
    state.cleanup_image_cache()
}

#[tauri::command]
pub fn get_ocr_status(state: State<'_, Arc<AppState>>) -> OcrStatus {
    let lang = state.settings.read().ocr_language.clone();
    query_ocr_status(Some(&lang))
}

#[tauri::command]
pub fn run_ocr_for_item(
    app: AppHandle,
    state: State<'_, Arc<AppState>>,
    item_id: String,
) -> Result<String, String> {
    let text = state.run_ocr_for_item(&item_id)?;
    if !state.is_full_app_locked() {
        if let Some(item) = state.get_item_detail(&item_id) {
            if !item.vault {
                let total = state.history.read().iter().filter(|i| !i.vault).count();
                let delta =
                    crate::models::HistoryDelta::upsert(vec![item.to_summary()], Vec::new(), total);
                let _ = app.emit("history-delta", &delta);
            }
        }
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
    if state.is_full_app_locked() {
        return Err("App is locked".to_string());
    }
    let item = state
        .get_item_detail(&item_id)
        .filter(|i| i.item_type == "image")
        .ok_or_else(|| "Image item not found or locked".to_string())?;
    let image_path = item
        .image_path
        .ok_or_else(|| "Image item not found".to_string())?;
    let vc = if item.vault {
        state.current_vault_cipher()
    } else {
        None
    };
    let settings = state.get_settings();
    let (active_rules, is_en, ocr_lang) = (
        rules.unwrap_or(settings.redactor_rules),
        is_english_language(&settings.language),
        settings.ocr_language,
    );
    let png_bytes = state
        .images
        .read_image_bytes_for_vault(&image_path, vc.as_ref())
        .ok_or_else(|| "Failed to read cached image".to_string())?;

    tauri::async_runtime::spawn_blocking(move || {
        crate::win32::ocr::detect_sensitive_boxes_in_image(
            &png_bytes,
            &active_rules,
            is_en,
            Some(&ocr_lang),
        )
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
            let settings = state.get_settings();
            let method = resolve_paste_method(Some(&target), &settings.context_paste);
            let is_en = is_english_language(&settings.language);
            spawn_paste_with_feedback(app.clone(), target, method, None, is_en, 55);
        }
    }
    Ok(ImageRedactionResult {
        copied: true,
        pasted,
        new_item_id,
        delta,
    })
}

#[tauri::command]
pub fn generate_qr_svg(text: String) -> Result<String, String> {
    build_qr_svg(&text)
}

#[tauri::command]
pub async fn decode_qr_from_item(
    state: State<'_, Arc<AppState>>,
    item_id: String,
) -> Result<Vec<String>, String> {
    if state.is_full_app_locked() {
        return Err("App is locked".to_string());
    }
    let item = state
        .get_item_detail(&item_id)
        .filter(|i| i.item_type == "image")
        .ok_or_else(|| "Image item not found or locked".to_string())?;
    let image_path = item
        .image_path
        .ok_or_else(|| "Image item not found or locked".to_string())?;
    let vc = if item.vault {
        state.current_vault_cipher()
    } else {
        None
    };
    let bytes = state
        .images
        .read_image_bytes_for_vault(&image_path, vc.as_ref())
        .ok_or_else(|| "Failed to read cached image".to_string())?;
    tauri::async_runtime::spawn_blocking(move || decode_qr_from_image_bytes(&bytes))
        .await
        .map_err(|e| format!("QR decode task failed: {e}"))?
}

pub fn start_screen_capture_inner(
    app: &AppHandle,
    state: &Arc<AppState>,
    mode: &str,
) -> Result<(), String> {
    if state.is_full_app_locked() {
        return Err("App is locked".to_string());
    }
    let normalized = match mode {
        "qr" => "qr",
        "redact" => "redact",
        "pin" => "pin",
        "eyedropper" => "eyedropper",
        _ => "ocr",
    };

    if let Some(existing) = app.get_webview_window("capture") {
        let _ = existing.close();
    }

    let was_visible = app
        .get_webview_window("main")
        .and_then(|w| w.is_visible().ok())
        .unwrap_or(false);
    state
        .capture_restore_main
        .store(was_visible, std::sync::atomic::Ordering::SeqCst);
    if was_visible {
        if let Some(main) = app.get_webview_window("main") {
            let _ = main.hide();
        }
        std::thread::sleep(std::time::Duration::from_millis(120));
    }

    let snapshot = match capture_virtual_screen() {
        Ok(s) => s,
        Err(e) => {
            restore_main_if_needed(app, state);
            return Err(e);
        }
    };
    let (vx, vy, vw, vh) = (snapshot.vx, snapshot.vy, snapshot.vw, snapshot.vh);
    *state.capture_snapshot.lock() = Some(snapshot);

    let lang = if is_english_language(&state.get_settings().language) {
        "en"
    } else {
        "zh"
    };
    let url = format!("index.html?window=capture&mode={normalized}&lang={lang}");
    let win = match WebviewWindowBuilder::new(app, "capture", WebviewUrl::App(url.into()))
        .title("ClipMaster Capture")
        .decorations(false)
        .transparent(true)
        .always_on_top(true)
        .resizable(false)
        .skip_taskbar(true)
        .shadow(false)
        .visible(false)
        .build()
    {
        Ok(w) => w,
        Err(e) => {
            *state.capture_snapshot.lock() = None;
            restore_main_if_needed(app, state);
            return Err(format!("Failed to open capture overlay: {e}"));
        }
    };

    let destroy_app = app.clone();
    let destroy_state = state.clone();
    win.on_window_event(move |event| {
        if matches!(event, tauri::WindowEvent::Destroyed) {
            *destroy_state.capture_snapshot.lock() = None;
            restore_main_if_needed(&destroy_app, &destroy_state);
        }
    });

    let _ = win.set_position(PhysicalPosition::new(vx, vy));
    let _ = win.set_size(PhysicalSize::new(vw.max(1) as u32, vh.max(1) as u32));
    let _ = win.show();
    let _ = win.set_focus();
    Ok(())
}

#[tauri::command]
pub async fn start_screen_capture(
    app: AppHandle,
    state: State<'_, Arc<AppState>>,
    mode: Option<String>,
) -> Result<(), String> {
    let st = state.inner().clone();
    let mode_str = mode.unwrap_or_else(|| "ocr".to_string());
    tauri::async_runtime::spawn_blocking(move || start_screen_capture_inner(&app, &st, &mode_str))
        .await
        .map_err(|e| format!("Capture start failed: {e}"))?
}

#[tauri::command]
pub fn get_capture_preview(state: State<'_, Arc<AppState>>) -> Result<String, String> {
    if state.is_full_app_locked() {
        return Err("App is locked".to_string());
    }
    let guard = state.capture_snapshot.lock();
    let snap = guard
        .as_ref()
        .ok_or_else(|| "No active capture snapshot".to_string())?;
    Ok(format!(
        "data:image/png;base64,{}",
        B64.encode(&snap.png_bytes)
    ))
}

#[tauri::command]
pub async fn complete_screen_capture(
    app: AppHandle,
    state: State<'_, Arc<AppState>>,
    mode: String,
    nx: f64,
    ny: f64,
    nw: f64,
    nh: f64,
) -> Result<ScreenCaptureResult, String> {
    if state.is_full_app_locked() {
        *state.capture_snapshot.lock() = None;
        let _ = state
            .capture_restore_main
            .swap(false, std::sync::atomic::Ordering::SeqCst);
        if let Some(win) = app.get_webview_window("capture") {
            let _ = win.close();
        }
        return Err("App is locked".to_string());
    }
    let restore = state
        .capture_restore_main
        .swap(false, std::sync::atomic::Ordering::SeqCst);
    if let Some(win) = app.get_webview_window("capture") {
        let _ = win.close();
    }
    let snapshot = state
        .capture_snapshot
        .lock()
        .take()
        .ok_or_else(|| "No active capture snapshot".to_string())?;
    let st = state.inner().clone();
    let mode_norm = match mode.as_str() {
        "qr" => "qr".to_string(),
        "redact" => "redact".to_string(),
        "pin" => "pin".to_string(),
        "eyedropper" => "eyedropper".to_string(),
        _ => "ocr".to_string(),
    };

    let pin_pos_and_size = if mode_norm == "pin" {
        let x0 = snapshot.vx + (nx.clamp(0.0, 1.0) * snapshot.vw as f64).floor() as i32;
        let y0 = snapshot.vy + (ny.clamp(0.0, 1.0) * snapshot.vh as f64).floor() as i32;
        let pw = ((nw.clamp(0.0, 1.0) * snapshot.vw as f64).round() as u32).clamp(160, 1000);
        let ph = ((nh.clamp(0.0, 1.0) * snapshot.vh as f64).round() as u32).clamp(90, 800);
        Some(((x0, y0), (pw, ph)))
    } else {
        None
    };

    type PendingPin = (crate::models::PinnedCardPayload, (i32, i32));
    let result = tauri::async_runtime::spawn_blocking(
        move || -> Result<(ScreenCaptureResult, Option<PendingPin>), String> {
            if mode_norm == "eyedropper" {
                let hex = sample_pixel_hex(&snapshot, nx, ny)?;
                let _ = st.write_raw_text_silent(&hex);
                let created = st.create_item(crate::models::ClipboardItemDraft {
                    title: None,
                    trigger_keyword: None,
                    content: hex.clone(),
                    tags: vec!["color".to_string()],
                    pinned: false,
                    favorited: false,
                    vault: false,
                })?;
                return Ok((
                    ScreenCaptureResult {
                        mode: mode_norm,
                        text: Some(hex),
                        qr_codes: Vec::new(),
                        saved_item_id: created.item_id,
                        delta: Some(created.delta),
                    },
                    None,
                ));
            }
            let cropped = crop_normalized_png(&snapshot, nx, ny, nw, nh)?;
            match mode_norm.as_str() {
                "pin" => {
                    let (saved_id, delta) = st.import_captured_image(&cropped)?;
                    let ((px, py), (pw, ph)) = pin_pos_and_size.unwrap_or(((120, 120), (360, 240)));
                    let pin_id = uuid::Uuid::new_v4().simple().to_string();
                    let payload = crate::models::PinnedCardPayload {
                        id: pin_id,
                        kind: "image".to_string(),
                        title: None,
                        text: None,
                        image_data_url: Some(format!(
                            "data:image/png;base64,{}",
                            B64.encode(&cropped)
                        )),
                        width: pw,
                        height: ph,
                        from_vault: false,
                    };
                    Ok((
                        ScreenCaptureResult {
                            mode: mode_norm,
                            text: None,
                            qr_codes: Vec::new(),
                            saved_item_id: Some(saved_id),
                            delta: Some(delta),
                        },
                        Some((payload, (px, py))),
                    ))
                }
                "qr" => {
                    let codes = decode_qr_from_image_bytes(&cropped)?;
                    if let Some(first) = codes.first() {
                        let _ = st.write_raw_text_silent(first);
                    }
                    Ok((
                        ScreenCaptureResult {
                            mode: mode_norm,
                            text: None,
                            qr_codes: codes,
                            saved_item_id: None,
                            delta: None,
                        },
                        None,
                    ))
                }
                "redact" => {
                    let (saved_id, delta) = st.import_captured_image(&cropped)?;
                    Ok((
                        ScreenCaptureResult {
                            mode: mode_norm,
                            text: None,
                            qr_codes: Vec::new(),
                            saved_item_id: Some(saved_id),
                            delta: Some(delta),
                        },
                        None,
                    ))
                }
                _ => {
                    let ocr_lang = st.settings.read().ocr_language.clone();
                    let text = recognize_image_bytes(&cropped, Some(&ocr_lang))?;
                    let cleaned = text.trim().to_string();
                    if !cleaned.is_empty() {
                        let _ = st.write_raw_text_silent(&cleaned);
                    }
                    Ok((
                        ScreenCaptureResult {
                            mode: mode_norm,
                            text: Some(cleaned),
                            qr_codes: Vec::new(),
                            saved_item_id: None,
                            delta: None,
                        },
                        None,
                    ))
                }
            }
        },
    )
    .await
    .map_err(|e| format!("Capture processing failed: {e}"))??;

    let (result, pending_pin) = result;
    if let Some((payload, pos)) = pending_pin {
        super::pin_window::open_pin_window(&app, state.inner(), payload, Some(pos))?;
    }

    if let Some(ref delta) = result.delta {
        let _ = app.emit("history-delta", delta);
    }
    if restore || result.mode == "redact" || !result.qr_codes.is_empty() {
        if let Some(main) = app.get_webview_window("main") {
            let _ = main.show();
            let _ = main.set_focus();
        }
    }
    let _ = app.emit("screen-capture-result", &result);
    Ok(result)
}

#[tauri::command]
pub fn cancel_screen_capture(app: AppHandle, state: State<'_, Arc<AppState>>) {
    *state.capture_snapshot.lock() = None;
    let restore = state
        .capture_restore_main
        .swap(false, std::sync::atomic::Ordering::SeqCst);
    if let Some(win) = app.get_webview_window("capture") {
        let _ = win.close();
    }
    if restore {
        if let Some(main) = app.get_webview_window("main") {
            let _ = main.show();
            let _ = main.set_focus();
        }
    }
}
