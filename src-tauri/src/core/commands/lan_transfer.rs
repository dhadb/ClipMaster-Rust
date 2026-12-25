use crate::core::lan_transfer::{LanSharedPayload, LanTransferStatus};
use crate::core::state::AppState;
use crate::models::{ClipboardItem, ClipboardItemDraft};
use std::sync::Arc;
use tauri::{AppHandle, Emitter, State};

#[tauri::command]
pub fn start_lan_transfer(
    app: AppHandle,
    state: State<'_, Arc<AppState>>,
    item_id: Option<String>,
) -> Result<LanTransferStatus, String> {
    if state.is_full_app_locked() {
        return Err("App is locked".to_string());
    }
    let mut payload = LanSharedPayload::default();
    if let Some(ref id) = item_id {
        let item = state
            .get_item_detail(id)
            .ok_or_else(|| "Selected item is no longer available".to_string())?;
        if item.vault {
            return Err("Vault items cannot be shared via LAN transfer".to_string());
        }
        if item.item_type == "image" {
            if let Some(ref path) = item.image_path {
                payload.image_png = state.images.read_image_bytes(path);
            }
        } else {
            payload.text = Some(item.content);
        }
    } else {
        let live = state.read_live_clipboard_text(None);
        if !live.trim().is_empty() {
            payload.text = Some(live);
        }
    }

    let st_text = state.inner().clone();
    let app_text = app.clone();
    let st_img = state.inner().clone();
    let app_img = app;
    state.lan_transfer.start(
        payload,
        false,
        Arc::new(move |text| {
            if st_text.is_full_app_locked() {
                return Err("App is locked".to_string());
            }
            let _ = st_text.write_raw_text_silent(&text);
            let res = st_text.create_item(ClipboardItemDraft {
                title: Some("LAN Transfer".to_string()),
                trigger_keyword: None,
                vault: false,
                content: text,
                tags: vec!["lan".to_string()],
                pinned: false,
                favorited: false,
            })?;
            if !st_text.is_full_app_locked() {
                let _ = app_text.emit("history-delta", &res.delta);
            }
            Ok(())
        }),
        Arc::new(move |bytes| {
            if st_img.is_full_app_locked() {
                return Err("App is locked".to_string());
            }
            let saved = st_img.images.import_raw_image_bytes(&bytes)?;
            let now = chrono::Utc::now().timestamp_millis();
            let id = uuid::Uuid::new_v4().to_string();
            let item = ClipboardItem {
                id: id.clone(),
                title: Some("LAN Image".to_string()),
                content: format!("[图片] {}", &id[..8]),
                item_type: "image".to_string(),
                timestamp: now,
                first_timestamp: now,
                copy_count: 1,
                copy_timestamps: vec![now],
                image_path: Some(saved.path),
                source_application: Some("LAN Transfer".to_string()),
                tags: vec!["lan".to_string()],
                ..ClipboardItem::default()
            };
            let delta = st_img.insert_external_item(item);
            if !st_img.is_full_app_locked() {
                let _ = app_img.emit("history-delta", &delta);
            }
            Ok(())
        }),
    )
}

#[tauri::command]
pub fn stop_lan_transfer(state: State<'_, Arc<AppState>>) {
    state.lan_transfer.stop();
}

#[tauri::command]
pub fn get_lan_transfer_status(state: State<'_, Arc<AppState>>) -> LanTransferStatus {
    state.lan_transfer.status()
}
