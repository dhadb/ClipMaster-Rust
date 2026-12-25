use crate::core::classifier::classify_content;
use crate::core::image_pipeline::ImagePipeline;
use crate::models::{
    normalize_tags, normalize_workspace, ClipboardItem, LegacyImportOptions, LegacyInspectResult,
    Settings, CLIPBOARD_TYPES, MAX_COPY_TIMESTAMPS, MAX_TEXT_BYTES,
};
use crate::storage::crypto::LegacyElectronCrypto;
use crate::win32::foreground::normalize_source_application;
use base64::engine::general_purpose::STANDARD as BASE64;
use base64::Engine;
use serde::Deserialize;
use std::fs::OpenOptions;
use std::io::Read;
use std::path::{Path, PathBuf};

const ENCRYPTED_STORAGE_FORMAT: &str = "clipmaster-encrypted-v1";

#[derive(Debug, Deserialize)]
#[serde(rename_all = "camelCase")]
struct LegacyEnvelope {
    format: Option<String>,
    payload: Option<String>,
}

#[derive(Debug, Deserialize)]
#[serde(rename_all = "camelCase")]
struct LegacyAppData {
    #[serde(default)]
    history: Vec<serde_json::Value>,
    #[serde(default)]
    settings: Option<serde_json::Value>,
}

/// Returns the default legacy Electron ClipMaster data directory (`%AppData%\ClipMaster`).
/// We ONLY ever open files inside this directory strictly READ-ONLY.
pub fn default_legacy_dir() -> Option<PathBuf> {
    dirs::config_dir().map(|d| d.join("ClipMaster"))
}

fn read_file_strictly_read_only(path: &Path) -> Result<Vec<u8>, String> {
    let mut file = OpenOptions::new()
        .read(true)
        .open(path)
        .map_err(|e| format!("Read-only open failed for {}: {e}", path.display()))?;
    let mut buf = Vec::new();
    file.read_to_end(&mut buf)
        .map_err(|e| format!("Read failed for {}: {e}", path.display()))?;
    Ok(buf)
}

fn read_legacy_document(
    legacy_dir: &Path,
) -> Result<(LegacyAppData, bool, LegacyElectronCrypto), String> {
    let primary = legacy_dir.join("clipmaster-data.json");
    let backup = legacy_dir.join("clipmaster-data.json.bak");
    let data_file = if primary.exists() {
        primary
    } else if backup.exists() {
        backup
    } else {
        return Err("Legacy clipmaster-data.json not found".to_string());
    };

    let raw_bytes = read_file_strictly_read_only(&data_file)?;
    let raw_str = String::from_utf8(raw_bytes)
        .map_err(|e| format!("Legacy data file is not valid UTF-8: {e}"))?;
    let legacy_crypto = LegacyElectronCrypto::load_read_only(legacy_dir)?;

    let envelope: LegacyEnvelope =
        serde_json::from_str(&raw_str).map_err(|e| format!("Legacy data JSON parse error: {e}"))?;

    if envelope.format.as_deref() == Some(ENCRYPTED_STORAGE_FORMAT) {
        let payload_b64 = envelope
            .payload
            .ok_or_else(|| "Legacy encrypted envelope missing payload".to_string())?;
        let payload_bytes = BASE64
            .decode(payload_b64.trim())
            .map_err(|e| format!("Legacy payload base64 decode failed: {e}"))?;
        let decrypted = legacy_crypto.decrypt_safe_storage_bytes(&payload_bytes)?;
        let app_data: LegacyAppData = serde_json::from_str(&decrypted)
            .map_err(|e| format!("Failed to parse decrypted legacy JSON: {e}"))?;
        Ok((app_data, true, legacy_crypto))
    } else {
        let app_data: LegacyAppData = serde_json::from_str(&raw_str)
            .map_err(|e| format!("Failed to parse plaintext legacy JSON: {e}"))?;
        Ok((app_data, false, legacy_crypto))
    }
}

pub fn inspect_legacy_dir(
    legacy_dir: &Path,
    already_migrated_at: Option<i64>,
) -> LegacyInspectResult {
    let legacy_dir_str = legacy_dir.to_string_lossy().into_owned();
    let data_file = legacy_dir.join("clipmaster-data.json");
    let backup_file = legacy_dir.join("clipmaster-data.json.bak");
    let data_exists = data_file.exists() || backup_file.exists();

    let images_dir = legacy_dir.join("images");
    let image_files_count = if images_dir.exists() {
        std::fs::read_dir(&images_dir)
            .map(|rd| {
                rd.filter_map(|e| e.ok())
                    .filter(|e| {
                        let name = e.file_name().to_string_lossy().to_lowercase();
                        name.ends_with(".png") && !name.ends_with(".thumb.png")
                    })
                    .count()
            })
            .unwrap_or(0)
    } else {
        0
    };

    if !legacy_dir.exists() || !data_exists {
        return LegacyInspectResult {
            found: false,
            legacy_dir: legacy_dir_str,
            data_file_exists: false,
            encrypted: false,
            total_items: 0,
            favorite_items: 0,
            pinned_items: 0,
            image_items: 0,
            image_files_count,
            already_migrated_at,
            error: None,
        };
    }

    match read_legacy_document(legacy_dir) {
        Ok((data, encrypted, _)) => {
            let total_items = data.history.len();
            let favorite_items = data
                .history
                .iter()
                .filter(|v| {
                    v.get("favorited")
                        .and_then(|b| b.as_bool())
                        .unwrap_or(false)
                })
                .count();
            let pinned_items = data
                .history
                .iter()
                .filter(|v| v.get("pinned").and_then(|b| b.as_bool()).unwrap_or(false))
                .count();
            let image_items = data
                .history
                .iter()
                .filter(|v| v.get("type").and_then(|t| t.as_str()) == Some("image"))
                .count();
            LegacyInspectResult {
                found: true,
                legacy_dir: legacy_dir_str,
                data_file_exists: true,
                encrypted,
                total_items,
                favorite_items,
                pinned_items,
                image_items,
                image_files_count,
                already_migrated_at,
                error: None,
            }
        }
        Err(err) => LegacyInspectResult {
            found: true,
            legacy_dir: legacy_dir_str,
            data_file_exists: true,
            encrypted: true,
            total_items: 0,
            favorite_items: 0,
            pinned_items: 0,
            image_items: 0,
            image_files_count,
            already_migrated_at,
            error: Some(err),
        },
    }
}

pub struct LegacyMigrationPayload {
    pub items: Vec<ClipboardItem>,
    pub imported_images: usize,
    pub skipped_images: usize,
    pub settings_patch: Option<Settings>,
}

/// Settings the legacy import must NOT overwrite. Overwriting retention policy
/// would immediately prune the user's existing history, and overwriting
/// appearance/language would silently change the current look and feel.
const PRESERVE_ON_IMPORT: &[&str] = &[
    // Coexistence-safe hotkeys / startup
    "hotkey",
    "searchHotkey",
    "clearHotkey",
    "autoStart",
    // Retention policy
    "maxHistory",
    "autoDeleteDays",
    "verificationCodeTtlMinutes",
    // Personal appearance / UI preferences
    "theme",
    "accentColor",
    "vibrancyEnabled",
    "fontSize",
    "opacity",
    "listDensity",
    "language",
];

fn merge_legacy_settings(current: &Settings, raw: &serde_json::Value) -> Option<Settings> {
    let mut merged = serde_json::to_value(current).ok()?;
    if let (Some(dst), Some(src)) = (merged.as_object_mut(), raw.as_object()) {
        for (k, v) in src {
            if PRESERVE_ON_IMPORT.contains(&k.as_str()) {
                continue;
            }
            dst.insert(k.clone(), v.clone());
        }
    }
    serde_json::from_value::<Settings>(merged)
        .ok()
        .map(Settings::sanitize)
}

/// Strictly read-only migration from legacy `%AppData%\ClipMaster\` into ClipMaster Rust's
/// isolated storage and image directory.
pub fn migrate_legacy_dir(
    legacy_dir: &Path,
    options: &LegacyImportOptions,
    current_settings: &Settings,
    image_pipeline: &ImagePipeline,
) -> Result<LegacyMigrationPayload, String> {
    let (data, _encrypted, legacy_crypto) = read_legacy_document(legacy_dir)?;
    let legacy_images_dir = legacy_dir.join("images");

    let mut items = Vec::new();
    let mut imported_images = 0usize;
    let mut skipped_images = 0usize;

    if options.import_history {
        for raw in &data.history {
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
            let item_type = if CLIPBOARD_TYPES.contains(&raw_type) {
                raw_type.to_string()
            } else {
                classify_content(content).to_string()
            };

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
            let pinned = obj.get("pinned").and_then(|v| v.as_bool()).unwrap_or(false);
            let favorited = obj
                .get("favorited")
                .and_then(|v| v.as_bool())
                .unwrap_or(false);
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
            let files = if item_type == "file-list" {
                let list: Vec<String> = obj
                    .get("files")
                    .and_then(|v| v.as_array())
                    .map(|arr| {
                        arr.iter()
                            .filter_map(|x| x.as_str())
                            .map(|s| s.trim().to_string())
                            .filter(|s| !s.is_empty())
                            .collect()
                    })
                    .unwrap_or_else(|| {
                        content
                            .lines()
                            .map(|l| l.trim().to_string())
                            .filter(|l| !l.is_empty())
                            .collect()
                    });
                if list.is_empty() {
                    continue;
                }
                Some(list)
            } else {
                None
            };

            let tags: Vec<String> = obj
                .get("tags")
                .and_then(|v| v.as_array())
                .map(|arr| {
                    normalize_tags(
                        &arr.iter()
                            .filter_map(|t| t.as_str().map(|s| s.to_string()))
                            .collect::<Vec<_>>(),
                    )
                })
                .unwrap_or_default();

            let mut copy_timestamps: Vec<i64> = obj
                .get("copyTimestamps")
                .and_then(|v| v.as_array())
                .map(|arr| {
                    arr.iter()
                        .filter_map(|t| t.as_i64())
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

            let workspace = normalize_workspace(obj.get("workspace").and_then(|v| v.as_str()));
            let workspace_manual = obj
                .get("workspaceManual")
                .and_then(|v| v.as_bool())
                .unwrap_or(false);
            let source_application = obj
                .get("sourceApplication")
                .and_then(|v| v.as_str())
                .and_then(normalize_source_application);

            let mut migrated_image_path: Option<String> = None;
            if item_type == "image" {
                if !options.import_images {
                    skipped_images += 1;
                    continue;
                }
                let legacy_path_opt = obj.get("imagePath").and_then(|v| v.as_str());
                let resolved_src = legacy_path_opt.and_then(|p| {
                    let candidate = PathBuf::from(p);
                    if candidate.exists() {
                        Some(candidate)
                    } else {
                        candidate
                            .file_name()
                            .map(|name| legacy_images_dir.join(name))
                            .filter(|alt| alt.exists())
                    }
                });

                let Some(src_path) = resolved_src else {
                    skipped_images += 1;
                    continue;
                };

                match read_file_strictly_read_only(&src_path)
                    .and_then(|raw| legacy_crypto.decrypt_legacy_image_bytes(&raw))
                    .and_then(|png_bytes| image_pipeline.import_raw_image_bytes(&png_bytes))
                {
                    Ok(saved) => {
                        migrated_image_path = Some(saved.path);
                        imported_images += 1;
                    }
                    Err(_) => {
                        skipped_images += 1;
                        continue;
                    }
                }
            }

            items.push(ClipboardItem {
                id: uuid::Uuid::new_v4().to_string(),
                title: None,
                content: content.to_string(),
                has_html: html.is_some(),
                has_rtf: rtf.is_some(),
                html,
                rtf,
                item_type,
                timestamp,
                pinned,
                favorited,
                copy_count,
                first_timestamp,
                copy_timestamps,
                workspace,
                workspace_manual,
                source_application,
                image_path: migrated_image_path,
                files,
                tags,
                ocr_text: None,
                trigger_keyword: None,
                vault: false,
                content_truncated: false,
                content_length: 0,
                ocr_truncated: false,
                has_template: false,
                has_interactive_template: false,
                ..ClipboardItem::default()
            });
        }
    }

    let settings_patch = if options.import_settings {
        data.settings
            .as_ref()
            .and_then(|raw_settings| merge_legacy_settings(current_settings, raw_settings))
    } else {
        None
    };

    Ok(LegacyMigrationPayload {
        items,
        imported_images,
        skipped_images,
        settings_patch,
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn read_only_inspect_does_not_modify_real_legacy_dir_if_present() {
        let Some(legacy_dir) = default_legacy_dir() else {
            return;
        };
        let data_file = legacy_dir.join("clipmaster-data.json");
        if !data_file.exists() {
            return;
        }
        let before_meta = std::fs::metadata(&data_file).unwrap();
        let before_modified = before_meta.modified().unwrap();
        let before_len = before_meta.len();

        let result = inspect_legacy_dir(&legacy_dir, None);
        assert!(result.found);
        assert!(result.data_file_exists);
        assert!(
            result.error.is_none(),
            "Legacy read-only decrypt failed: {:?}",
            result.error
        );
        assert!(
            result.total_items > 0,
            "Expected items in legacy clipmaster-data.json"
        );

        let after_meta = std::fs::metadata(&data_file).unwrap();
        assert_eq!(before_modified, after_meta.modified().unwrap());
        assert_eq!(before_len, after_meta.len());
    }

    #[test]
    fn legacy_settings_preserve_retention_and_appearance() {
        let current = crate::models::Settings::default();
        let raw = serde_json::json!({
            "theme": "ocean",
            "accentColor": "violet",
            "fontSize": 18,
            "opacity": 0.8,
            "listDensity": "compact",
            "language": "en-US",
            "maxHistory": 500,
            "autoDeleteDays": 7,
            "verificationCodeTtlMinutes": 1,
            "recordImages": false,
            "soundEnabled": true
        });
        let merged = merge_legacy_settings(&current, &raw).expect("merge settings");

        // Preserved: retention policy and appearance must not change.
        assert_eq!(merged.theme, current.theme);
        assert_eq!(merged.font_size, current.font_size);
        assert_eq!(merged.opacity, current.opacity);
        assert_eq!(merged.language, current.language);
        assert_eq!(merged.max_history, current.max_history);
        assert_eq!(merged.auto_delete_days, current.auto_delete_days);
        assert_eq!(
            merged.verification_code_ttl_minutes,
            current.verification_code_ttl_minutes
        );

        // Non-preserved behavioural fields are imported.
        assert!(!merged.record_images);
        assert!(merged.sound_enabled);
    }
}
