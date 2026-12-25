use crate::core::classifier::classify_content;
use crate::models::{
    normalize_tags, normalize_workspace, ClipboardItem, Settings, CLIPBOARD_TYPES,
    MAX_COPY_TIMESTAMPS, MAX_HISTORY_TEXT_BYTES, MAX_TEXT_BYTES,
};
use crate::win32::foreground::normalize_source_application;
use serde::{Deserialize, Serialize};

#[derive(Debug, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct TextMetadataBackup {
    pub format: String,
    pub version: String,
    pub exported_at: String,
    pub images_excluded: usize,
    pub local_file_records_excluded: usize,
    pub items: Vec<ClipboardItem>,
    pub settings: Settings,
}

pub fn create_text_metadata_backup(
    items: &[ClipboardItem],
    settings: &Settings,
) -> TextMetadataBackup {
    let mut images_excluded = 0usize;
    let mut local_file_records_excluded = 0usize;
    let mut exported_items = Vec::new();

    for item in items {
        if item.item_type == "image" {
            images_excluded += 1;
            continue;
        }
        if item.item_type == "file-list" {
            local_file_records_excluded += 1;
            continue;
        }
        let mut cloned = item.clone();
        cloned.image_path = None;
        cloned.files = None;
        exported_items.push(cloned);
    }

    TextMetadataBackup {
        format: "clipmaster-text-metadata".to_string(),
        version: "1.3".to_string(),
        exported_at: chrono::Utc::now().to_rfc3339(),
        images_excluded,
        local_file_records_excluded,
        items: exported_items,
        settings: settings.clone(),
    }
}

pub fn parse_import_payload(
    payload: &serde_json::Value,
    current_settings: &Settings,
) -> Result<(Vec<ClipboardItem>, Option<Settings>), String> {
    let raw_items: Vec<&serde_json::Value> = if let Some(arr) = payload.as_array() {
        arr.iter().collect()
    } else if let Some(obj) = payload.as_object() {
        obj.get("items")
            .or_else(|| obj.get("history"))
            .and_then(|v| v.as_array())
            .map(|arr| arr.iter().collect())
            .unwrap_or_default()
    } else {
        return Err("Invalid import payload format".to_string());
    };

    let mut total_bytes = 0usize;
    let mut imported = Vec::new();
    for raw in raw_items.into_iter().take(5000) {
        let Some(obj) = raw.as_object() else {
            continue;
        };
        let Some(content) = obj.get("content").and_then(|v| v.as_str()) else {
            continue;
        };
        if content.trim().is_empty() || content.len() > MAX_TEXT_BYTES {
            continue;
        }
        let raw_type = obj.get("type").and_then(|v| v.as_str()).unwrap_or("text");
        if raw_type == "image" || raw_type == "file-list" {
            continue;
        }
        let item_type = if CLIPBOARD_TYPES.contains(&raw_type) {
            raw_type.to_string()
        } else {
            classify_content(content).to_string()
        };
        let html = obj
            .get("html")
            .and_then(|v| v.as_str())
            .filter(|s| !s.is_empty() && s.len() <= MAX_TEXT_BYTES)
            .map(|s| s.to_string());
        let rtf = obj
            .get("rtf")
            .and_then(|v| v.as_str())
            .filter(|s| !s.is_empty() && s.len() <= MAX_TEXT_BYTES)
            .map(|s| s.to_string());

        total_bytes += content.len()
            + html.as_deref().map_or(0, str::len)
            + rtf.as_deref().map_or(0, str::len);
        if total_bytes > MAX_HISTORY_TEXT_BYTES {
            return Err("Import batch exceeds maximum data budget".to_string());
        }

        let timestamp = obj
            .get("timestamp")
            .and_then(|v| v.as_i64())
            .filter(|&t| t > 0)
            .unwrap_or_else(|| chrono::Utc::now().timestamp_millis());
        let first_timestamp = obj
            .get("firstTimestamp")
            .and_then(|v| v.as_i64())
            .filter(|&t| t > 0)
            .unwrap_or(timestamp);
        let copy_count = obj
            .get("copyCount")
            .and_then(|v| v.as_i64())
            .unwrap_or(1)
            .max(1);
        let tags = obj
            .get("tags")
            .and_then(|v| v.as_array())
            .map(|a| {
                normalize_tags(
                    &a.iter()
                        .filter_map(|x| x.as_str().map(String::from))
                        .collect::<Vec<_>>(),
                )
            })
            .unwrap_or_default();
        let mut copy_timestamps: Vec<i64> = obj
            .get("copyTimestamps")
            .and_then(|v| v.as_array())
            .map(|a| {
                a.iter()
                    .filter_map(|x| x.as_i64())
                    .filter(|&t| t > 0)
                    .collect()
            })
            .unwrap_or_default();
        if !copy_timestamps.contains(&timestamp) {
            copy_timestamps.push(timestamp);
        }
        copy_timestamps.sort_by(|a, b| b.cmp(a));
        copy_timestamps.dedup();
        copy_timestamps.truncate(MAX_COPY_TIMESTAMPS);

        imported.push(ClipboardItem {
            id: uuid::Uuid::new_v4().to_string(),
            title: crate::models::normalize_title(obj.get("title").and_then(|v| v.as_str())),
            content: content.to_string(),
            has_html: html.is_some(),
            has_rtf: rtf.is_some(),
            html,
            rtf,
            item_type,
            timestamp,
            pinned: obj.get("pinned").and_then(|v| v.as_bool()).unwrap_or(false),
            favorited: obj
                .get("favorited")
                .and_then(|v| v.as_bool())
                .unwrap_or(false),
            vault: obj.get("vault").and_then(|v| v.as_bool()).unwrap_or(false),
            copy_count,
            first_timestamp,
            copy_timestamps,
            workspace: normalize_workspace(obj.get("workspace").and_then(|v| v.as_str())),
            workspace_manual: obj
                .get("workspaceManual")
                .and_then(|v| v.as_bool())
                .unwrap_or(false),
            source_application: obj
                .get("sourceApplication")
                .and_then(|v| v.as_str())
                .and_then(normalize_source_application),
            source_url: obj
                .get("sourceUrl")
                .and_then(|v| v.as_str())
                .map(|s| s.trim().to_string())
                .filter(|s| s.starts_with("http://") || s.starts_with("https://")),
            source_window_title: obj
                .get("sourceWindowTitle")
                .and_then(|v| v.as_str())
                .and_then(crate::win32::foreground::sanitize_window_title),
            image_path: None,
            files: None,
            tags,
            ocr_text: obj
                .get("ocrText")
                .and_then(|v| v.as_str())
                .filter(|s| !s.trim().is_empty())
                .map(|s| s.to_string()),
            trigger_keyword: crate::models::normalize_trigger_keyword(
                obj.get("triggerKeyword").and_then(|v| v.as_str()),
            ),
            content_truncated: false,
            content_length: 0,
            ocr_truncated: false,
            has_template: false,
            has_interactive_template: false,
            rich_lazy: false,
            cached_dedupe_hash: None,
        });
    }

    let settings_patch = payload
        .as_object()
        .and_then(|o| o.get("settings"))
        .and_then(|raw_s| {
            let mut merged = serde_json::to_value(current_settings).ok()?;
            if let (Some(dst), Some(src)) = (merged.as_object_mut(), raw_s.as_object()) {
                for (k, v) in src {
                    if matches!(
                        k.as_str(),
                        "hotkey"
                            | "searchHotkey"
                            | "clearHotkey"
                            | "redactHotkey"
                            | "plainPasteHotkey"
                            | "pauseToggleHotkey"
                            | "captureOcrHotkey"
                            | "autoStart"
                            | "folderSync"
                            | "lastQuickX"
                            | "lastQuickY"
                            | "appLockEnabled"
                            | "appLockUseWindowsHello"
                            | "appLockIdleMinutes"
                            | "appLockOnSessionLock"
                            | "appLockVaultOnly"
                            | "customScriptsEnabled"
                            | "localScriptActions"
                    ) {
                        continue;
                    }
                    dst.insert(k.clone(), v.clone());
                }
            }
            serde_json::from_value::<Settings>(merged).ok().map(|s| {
                let mut clean = s.sanitize();
                clean.context_paste.markdown_assets_dir =
                    current_settings.context_paste.markdown_assets_dir.clone();
                clean
            })
        });

    Ok((imported, settings_patch))
}
