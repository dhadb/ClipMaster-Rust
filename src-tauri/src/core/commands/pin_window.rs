//! Always-on-top borderless Pin-to-Screen floating windows (Snipaste/PixPin style).
//! Closed and cleared automatically when App Lock activates.

use crate::core::state::AppState;
use crate::models::{is_english_language, PinnedCardPayload};
use crate::win32::clipboard_monitor::write_clipboard_image;
use base64::engine::general_purpose::STANDARD as B64;
use base64::Engine;
use std::sync::Arc;
use tauri::{
    AppHandle, Manager, PhysicalPosition, PhysicalSize, State, WebviewUrl, WebviewWindowBuilder,
};

pub fn open_pin_window(
    app: &AppHandle,
    state: &Arc<AppState>,
    payload: PinnedCardPayload,
    pos: Option<(i32, i32)>,
) -> Result<String, String> {
    let pin_id = payload.id.clone();
    let label = format!("pin-{pin_id}");
    let width = payload.width.clamp(160, 1200);
    let height = payload.height.clamp(90, 900);
    state.pinned_cards.write().insert(pin_id.clone(), payload);

    let lang = if is_english_language(&state.get_settings().language) {
        "en"
    } else {
        "zh"
    };
    let url = format!("index.html?pin={pin_id}&lang={lang}");
    let win = WebviewWindowBuilder::new(app, &label, WebviewUrl::App(url.into()))
        .title("ClipMaster Pin")
        .decorations(false)
        .transparent(true)
        .always_on_top(true)
        .resizable(true)
        .skip_taskbar(true)
        .shadow(true)
        .visible(false)
        .build()
        .map_err(|e| {
            state.pinned_cards.write().remove(&pin_id);
            format!("Failed to open pin window: {e}")
        })?;

    let destroy_state = state.clone();
    let destroy_id = pin_id.clone();
    win.on_window_event(move |event| {
        if matches!(event, tauri::WindowEvent::Destroyed) {
            destroy_state.pinned_cards.write().remove(&destroy_id);
        }
    });

    let _ = win.set_size(PhysicalSize::new(width, height));
    if let Some((x, y)) = pos {
        let _ = win.set_position(PhysicalPosition::new(x, y));
    } else {
        let _ = win.center();
    }
    let _ = win.show();
    Ok(pin_id)
}

#[tauri::command]
pub fn pin_item_to_screen(
    app: AppHandle,
    state: State<'_, Arc<AppState>>,
    item_id: String,
) -> Result<String, String> {
    if state.is_full_app_locked() {
        return Err("App is locked".to_string());
    }
    let item = state
        .get_item_detail(&item_id)
        .ok_or_else(|| "Item not found or locked".to_string())?;
    let pin_id = uuid::Uuid::new_v4().simple().to_string();

    let payload = if item.item_type == "image" {
        let img_path = item
            .image_path
            .as_deref()
            .ok_or_else(|| "Image path missing".to_string())?;
        let vc = if item.vault {
            state.current_vault_cipher()
        } else {
            None
        };
        let bytes = state
            .images
            .read_image_bytes_for_vault(img_path, vc.as_ref())
            .ok_or_else(|| "Failed to read cached image".to_string())?;
        let info = state.images.get_image_info_for_vault(img_path, vc.as_ref());
        let (w, h) = info.map(|i| (i.width, i.height)).unwrap_or((360, 260));
        let scale = (640.0 / (w.max(h) as f64)).min(1.0);
        let mime = if bytes.starts_with(&[0xFF, 0xD8, 0xFF]) {
            "image/jpeg"
        } else if bytes.starts_with(b"RIFF") && bytes.get(8..12) == Some(b"WEBP") {
            "image/webp"
        } else {
            "image/png"
        };
        PinnedCardPayload {
            id: pin_id,
            kind: "image".to_string(),
            title: item.title,
            text: None,
            image_data_url: Some(format!("data:{mime};base64,{}", B64.encode(&bytes))),
            width: ((w as f64 * scale).round() as u32).clamp(180, 760),
            height: ((h as f64 * scale).round() as u32).clamp(120, 620),
            from_vault: item.vault,
        }
    } else {
        let lines = item.content.lines().count().clamp(2, 16) as u32;
        PinnedCardPayload {
            id: pin_id,
            kind: "text".to_string(),
            title: item.title,
            text: Some(item.content),
            image_data_url: None,
            width: 360,
            height: (68 + lines * 24).clamp(140, 460),
            from_vault: item.vault,
        }
    };

    open_pin_window(&app, state.inner(), payload, None)
}

#[tauri::command]
pub fn get_pin_card(
    state: State<'_, Arc<AppState>>,
    pin_id: String,
) -> Result<PinnedCardPayload, String> {
    if state.is_full_app_locked() {
        return Err("App is locked".to_string());
    }
    let guard = state.pinned_cards.read();
    let payload = guard
        .get(&pin_id)
        .ok_or_else(|| "Pinned card not found".to_string())?;
    if payload.from_vault && !state.is_vault_accessible() {
        return Err("Vault is locked".to_string());
    }
    Ok(payload.clone())
}

#[tauri::command]
pub fn copy_pin_card(state: State<'_, Arc<AppState>>, pin_id: String) -> Result<bool, String> {
    if state.is_full_app_locked() {
        return Err("App is locked".to_string());
    }
    let payload = state
        .pinned_cards
        .read()
        .get(&pin_id)
        .cloned()
        .ok_or_else(|| "Pinned card not found".to_string())?;
    if payload.from_vault && !state.is_vault_accessible() {
        return Err("Vault is locked".to_string());
    }
    if payload.kind == "image" {
        if let Some(url) = payload.image_data_url {
            if let Some(b64) = url.strip_prefix("data:image/png;base64,") {
                let bytes = B64
                    .decode(b64)
                    .map_err(|e| format!("Invalid pinned image data: {e}"))?;
                let seq = write_clipboard_image(&bytes)?;
                state.mark_self_seq(seq);
                return Ok(true);
            }
        }
        return Err("Pinned image data missing".to_string());
    }
    if let Some(text) = payload.text {
        state.write_raw_text_silent(&text)?;
        return Ok(true);
    }
    Ok(false)
}

#[tauri::command]
pub fn close_pin_window(app: AppHandle, state: State<'_, Arc<AppState>>, pin_id: String) {
    state.pinned_cards.write().remove(&pin_id);
    let label = format!("pin-{pin_id}");
    if let Some(win) = app.get_webview_window(&label) {
        let _ = win.close();
    }
}
