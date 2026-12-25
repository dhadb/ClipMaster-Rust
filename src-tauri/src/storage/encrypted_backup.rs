//! Password-protected encrypted archive (`.cmbackup`) built strictly on the
//! existing `sha2`, `aes-gcm`, `rand`, and `zeroize` crates (zero new deps).
//!
//! Format (`CMBK1`):
//!   - `b"CMBK1"` (5 bytes)
//!   - `iterations: u32` big-endian (4 bytes, validated in `10_000..=2_000_000`)
//!   - `salt` (16 random bytes)
//!   - `nonce` (12 random bytes)
//!   - `AES-256-GCM` ciphertext + tag of JSON-encoded `EncryptedBackupEnvelope`

use crate::core::image_pipeline::ImagePipeline;
use crate::core::state::dedupe_history;
use crate::models::{
    normalize_tags, normalize_title, normalize_workspace, ClipboardItem, Settings, CLIPBOARD_TYPES,
    MAX_COPY_TIMESTAMPS, MAX_TEXT_BYTES,
};
use aes_gcm::aead::{Aead, KeyInit};
use aes_gcm::{Aes256Gcm, Nonce};
use base64::engine::general_purpose::STANDARD as BASE64;
use base64::Engine;
use rand::RngCore;
use serde::{Deserialize, Serialize};
use sha2::{Digest, Sha256};
use std::collections::HashMap;
use std::path::Path;
use zeroize::Zeroizing;

pub const BACKUP_MAGIC: &[u8; 5] = b"CMBK1";
pub const DEFAULT_PBKDF2_ITERATIONS: u32 = 600_000;
pub const MIN_PBKDF2_ITERATIONS: u32 = 10_000;
pub const MAX_PBKDF2_ITERATIONS: u32 = 2_000_000;
pub const MIN_PASSPHRASE_CHARS: usize = 6;
pub const MAX_ARCHIVE_IMAGE_BYTES: usize = 128 * 1024 * 1024;

#[derive(Debug, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct EncryptedBackupEnvelope {
    pub version: u32,
    pub exported_at: String,
    pub items: Vec<ClipboardItem>,
    pub settings: Settings,
    #[serde(default)]
    pub images: HashMap<String, String>,
}

/// RFC 2104 HMAC-SHA256.
pub fn hmac_sha256(key: &[u8], data: &[u8]) -> [u8; 32] {
    const BLOCK_SIZE: usize = 64;
    let mut k_pad = [0u8; BLOCK_SIZE];
    if key.len() > BLOCK_SIZE {
        let digest = Sha256::digest(key);
        k_pad[..32].copy_from_slice(&digest);
    } else {
        k_pad[..key.len()].copy_from_slice(key);
    }

    let mut ipad = [0x36u8; BLOCK_SIZE];
    let mut opad = [0x5cu8; BLOCK_SIZE];
    for i in 0..BLOCK_SIZE {
        ipad[i] ^= k_pad[i];
        opad[i] ^= k_pad[i];
    }

    let mut inner = Sha256::new();
    inner.update(ipad);
    inner.update(data);
    let inner_hash = inner.finalize();

    let mut outer = Sha256::new();
    outer.update(opad);
    outer.update(inner_hash);
    let outer_hash = outer.finalize();

    let mut out = [0u8; 32];
    out.copy_from_slice(&outer_hash);
    out
}

/// RFC 2898 PBKDF2-HMAC-SHA256 returning a derived key of length `out_len`.
pub fn pbkdf2_hmac_sha256(
    password: &[u8],
    salt: &[u8],
    iterations: u32,
    out_len: usize,
) -> Zeroizing<Vec<u8>> {
    let mut dk = Zeroizing::new(Vec::with_capacity(out_len));
    let mut block_idx: u32 = 1;
    while dk.len() < out_len {
        let mut salt_block = Vec::with_capacity(salt.len() + 4);
        salt_block.extend_from_slice(salt);
        salt_block.extend_from_slice(&block_idx.to_be_bytes());
        let mut u = hmac_sha256(password, &salt_block);
        let mut t = u;
        for _ in 1..iterations {
            u = hmac_sha256(password, &u);
            for (ti, ui) in t.iter_mut().zip(u.iter()) {
                *ti ^= *ui;
            }
        }
        let take = (out_len - dk.len()).min(32);
        dk.extend_from_slice(&t[..take]);
        block_idx = block_idx.wrapping_add(1);
    }
    dk
}

pub fn encrypt_with_passphrase(
    magic: &[u8; 5],
    plaintext: &[u8],
    passphrase: &str,
    iterations: u32,
) -> Result<Vec<u8>, String> {
    if passphrase.chars().count() < MIN_PASSPHRASE_CHARS {
        return Err(format!(
            "Passphrase must be at least {MIN_PASSPHRASE_CHARS} characters"
        ));
    }
    if !(MIN_PBKDF2_ITERATIONS..=MAX_PBKDF2_ITERATIONS).contains(&iterations) {
        return Err("Invalid PBKDF2 iteration count".to_string());
    }
    let mut salt = [0u8; 16];
    let mut nonce_bytes = [0u8; 12];
    rand::thread_rng().fill_bytes(&mut salt);
    rand::thread_rng().fill_bytes(&mut nonce_bytes);

    let key = pbkdf2_hmac_sha256(passphrase.as_bytes(), &salt, iterations, 32);
    let cipher = Aes256Gcm::new_from_slice(&key[..])
        .map_err(|_| "AES-256-GCM key initialization failed".to_string())?;
    let ct = cipher
        .encrypt(&Nonce::from(nonce_bytes), plaintext)
        .map_err(|_| "AES-256-GCM encryption failed".to_string())?;

    let mut out = Vec::with_capacity(5 + 4 + 16 + 12 + ct.len());
    out.extend_from_slice(magic);
    out.extend_from_slice(&iterations.to_be_bytes());
    out.extend_from_slice(&salt);
    out.extend_from_slice(&nonce_bytes);
    out.extend_from_slice(&ct);
    Ok(out)
}

pub fn decrypt_with_passphrase(
    magic: &[u8; 5],
    blob: &[u8],
    passphrase: &str,
) -> Result<Vec<u8>, String> {
    const HEADER_LEN: usize = 5 + 4 + 16 + 12;
    if blob.len() < HEADER_LEN + 16 || &blob[..5] != magic {
        return Err("Invalid encrypted archive header or corrupted file".to_string());
    }
    let iterations = u32::from_be_bytes([blob[5], blob[6], blob[7], blob[8]]);
    if !(MIN_PBKDF2_ITERATIONS..=MAX_PBKDF2_ITERATIONS).contains(&iterations) {
        return Err("Unsupported PBKDF2 iteration count in archive".to_string());
    }
    let salt = &blob[9..25];
    let mut nonce_bytes = [0u8; 12];
    nonce_bytes.copy_from_slice(&blob[25..37]);
    let ct = &blob[37..];

    let key = pbkdf2_hmac_sha256(passphrase.as_bytes(), salt, iterations, 32);
    let cipher = Aes256Gcm::new_from_slice(&key[..])
        .map_err(|_| "AES-256-GCM key initialization failed".to_string())?;
    cipher
        .decrypt(&Nonce::from(nonce_bytes), ct)
        .map_err(|_| "Wrong passphrase or corrupted encrypted archive".to_string())
}

pub fn export_encrypted_backup_to_bytes(
    items: &[ClipboardItem],
    settings: &Settings,
    images_pipeline: &ImagePipeline,
    passphrase: &str,
    include_images: bool,
    iterations: u32,
) -> Result<Vec<u8>, String> {
    let mut images = HashMap::new();
    let mut total_img_bytes = 0usize;
    let mut packed_items = Vec::with_capacity(items.len());

    for item in items {
        let mut cloned = item.clone();
        if include_images && item.item_type == "image" {
            if let Some(ref p) = item.image_path {
                if let Some(stem) = Path::new(p).file_stem().and_then(|s| s.to_str()) {
                    if !images.contains_key(stem) {
                        if let Some(bytes) = images_pipeline.read_image_bytes(p) {
                            total_img_bytes = total_img_bytes.saturating_add(bytes.len());
                            if total_img_bytes > MAX_ARCHIVE_IMAGE_BYTES {
                                return Err(
                                    "Total image size exceeds 128 MiB backup limit".to_string()
                                );
                            }
                            images.insert(stem.to_string(), BASE64.encode(&bytes));
                        }
                    }
                    cloned.image_path = Some(stem.to_string());
                }
            }
        } else if !include_images && item.item_type == "image" {
            continue;
        }
        packed_items.push(cloned);
    }

    let envelope = EncryptedBackupEnvelope {
        version: 1,
        exported_at: chrono::Utc::now().to_rfc3339(),
        items: packed_items,
        settings: settings.clone(),
        images,
    };
    let json = serde_json::to_vec(&envelope)
        .map_err(|e| format!("Failed to serialize backup envelope: {e}"))?;
    encrypt_with_passphrase(BACKUP_MAGIC, &json, passphrase, iterations)
}

pub struct DecodedBackupImport {
    pub items: Vec<ClipboardItem>,
    pub settings: Settings,
    pub imported_images: usize,
}

pub fn import_encrypted_backup_from_bytes(
    blob: &[u8],
    passphrase: &str,
    current_settings: &Settings,
    images_pipeline: &ImagePipeline,
) -> Result<DecodedBackupImport, String> {
    let json_bytes = decrypt_with_passphrase(BACKUP_MAGIC, blob, passphrase)?;
    let envelope: EncryptedBackupEnvelope = serde_json::from_slice(&json_bytes)
        .map_err(|e| format!("Invalid backup payload JSON: {e}"))?;

    let mut path_map: HashMap<String, String> = HashMap::new();
    let mut total_img_bytes = 0usize;
    let mut imported_images = 0usize;

    for (stem, b64) in envelope.images {
        let raw = BASE64
            .decode(b64.trim())
            .map_err(|e| format!("Invalid base64 image in backup ({stem}): {e}"))?;
        total_img_bytes = total_img_bytes.saturating_add(raw.len());
        if total_img_bytes > MAX_ARCHIVE_IMAGE_BYTES {
            return Err("Archive image payload exceeds 128 MiB limit".to_string());
        }
        if let Ok(saved) = images_pipeline.import_raw_image_bytes(&raw) {
            path_map.insert(stem, saved.path);
            imported_images += 1;
        }
    }

    let mut items = Vec::with_capacity(envelope.items.len());
    for mut item in envelope.items {
        if item.item_type == "image" {
            if let Some(ref key) = item.image_path {
                let stem = Path::new(key)
                    .file_stem()
                    .and_then(|s| s.to_str())
                    .unwrap_or(key);
                if let Some(mapped) = path_map.get(stem) {
                    item.image_path = Some(mapped.clone());
                } else {
                    continue;
                }
            } else {
                continue;
            }
        } else {
            item.image_path = None;
            if item.content.trim().is_empty() || item.content.len() > MAX_TEXT_BYTES {
                continue;
            }
        }
        if !CLIPBOARD_TYPES.contains(&item.item_type.as_str()) {
            item.item_type = "text".to_string();
        }
        item.title = normalize_title(item.title.as_deref());
        item.trigger_keyword =
            crate::models::normalize_trigger_keyword(item.trigger_keyword.as_deref());
        item.tags = normalize_tags(&item.tags);
        item.workspace = normalize_workspace(item.workspace.as_deref());
        if item.html.as_ref().is_some_and(|h| h.len() > MAX_TEXT_BYTES) {
            item.html = None;
        }
        if item.rtf.as_ref().is_some_and(|r| r.len() > MAX_TEXT_BYTES) {
            item.rtf = None;
        }
        if item
            .ocr_text
            .as_ref()
            .is_some_and(|o| o.len() > MAX_TEXT_BYTES)
        {
            item.ocr_text = None;
        }
        item.copy_timestamps.truncate(MAX_COPY_TIMESTAMPS);
        item.has_html = item.html.as_ref().is_some_and(|h| !h.is_empty());
        item.has_rtf = item.rtf.as_ref().is_some_and(|r| !r.is_empty());
        items.push(item);
    }

    // Preserve local machine-scoped settings when restoring across devices.
    let mut merged_settings = envelope.settings.sanitize();
    merged_settings.hotkey = current_settings.hotkey.clone();
    merged_settings.search_hotkey = current_settings.search_hotkey.clone();
    merged_settings.clear_hotkey = current_settings.clear_hotkey.clone();
    merged_settings.redact_hotkey = current_settings.redact_hotkey.clone();
    merged_settings.plain_paste_hotkey = current_settings.plain_paste_hotkey.clone();
    merged_settings.pause_toggle_hotkey = current_settings.pause_toggle_hotkey.clone();
    merged_settings.capture_ocr_hotkey = current_settings.capture_ocr_hotkey.clone();
    merged_settings.auto_start = current_settings.auto_start;
    merged_settings.folder_sync = current_settings.folder_sync.clone();
    merged_settings.last_quick_x = current_settings.last_quick_x;
    merged_settings.last_quick_y = current_settings.last_quick_y;
    merged_settings.app_lock_enabled = current_settings.app_lock_enabled;
    merged_settings.app_lock_use_windows_hello = current_settings.app_lock_use_windows_hello;
    merged_settings.app_lock_idle_minutes = current_settings.app_lock_idle_minutes;
    merged_settings.app_lock_on_session_lock = current_settings.app_lock_on_session_lock;
    merged_settings.app_lock_vault_only = current_settings.app_lock_vault_only;
    merged_settings.custom_scripts_enabled = current_settings.custom_scripts_enabled;
    merged_settings.local_script_actions = current_settings.local_script_actions.clone();
    merged_settings.context_paste.markdown_assets_dir =
        current_settings.context_paste.markdown_assets_dir.clone();

    Ok(DecodedBackupImport {
        items: dedupe_history(items),
        settings: merged_settings,
        imported_images,
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::storage::crypto::AppCipher;

    fn hex(bytes: &[u8]) -> String {
        bytes.iter().map(|b| format!("{b:02x}")).collect()
    }

    #[test]
    fn pbkdf2_hmac_sha256_matches_rfc_6070_vectors() {
        // RFC 7914 / standard PBKDF2-HMAC-SHA256 test vectors.
        let dk1 = pbkdf2_hmac_sha256(b"password", b"salt", 1, 32);
        assert_eq!(
            hex(&dk1),
            "120fb6cffcf8b32c43e7225256c4f837a86548c92ccc35480805987cb70be17b"
        );
        let dk2 = pbkdf2_hmac_sha256(b"password", b"salt", 2, 32);
        assert_eq!(
            hex(&dk2),
            "ae4d0c95af6b46d32d0adff928f06dd02a303f8ef3c251dfd6e2d85a95474c43"
        );
        let dk4096 = pbkdf2_hmac_sha256(b"password", b"salt", 4096, 32);
        assert_eq!(
            hex(&dk4096),
            "c5e478d59288c841aa530db6845c4c8d962893a001ce4e11a4963873aa98134a"
        );
    }

    #[test]
    fn cmbackup_roundtrip_with_image_title_and_wrong_passphrase() {
        let base = std::env::temp_dir().join(format!("cm-bk-test-{}", uuid::Uuid::new_v4()));
        let src_images =
            ImagePipeline::new(base.join("src_img"), AppCipher::from_raw_key([1u8; 32])).unwrap();
        let dst_images =
            ImagePipeline::new(base.join("dst_img"), AppCipher::from_raw_key([2u8; 32])).unwrap();

        let img = image::RgbaImage::from_pixel(4, 4, image::Rgba([10, 200, 120, 255]));
        let mut png = Vec::new();
        image::DynamicImage::ImageRgba8(img)
            .write_to(&mut std::io::Cursor::new(&mut png), image::ImageFormat::Png)
            .unwrap();
        let saved = src_images.import_raw_image_bytes(&png).unwrap();

        let items = vec![
            ClipboardItem {
                id: "t1".to_string(),
                title: Some("Saved Prompt".to_string()),
                content: "hello {{clipboard}}".to_string(),
                html: None,
                rtf: None,
                has_html: false,
                has_rtf: false,
                item_type: "text".to_string(),
                timestamp: 1000,
                pinned: true,
                favorited: true,
                copy_count: 2,
                first_timestamp: 900,
                copy_timestamps: vec![1000],
                workspace: Some("VS Code".to_string()),
                workspace_manual: false,
                source_application: None,
                image_path: None,
                files: None,
                tags: vec!["ai".to_string()],
                ocr_text: None,
                trigger_keyword: None,
                vault: false,
                content_truncated: false,
                content_length: 0,
                ocr_truncated: false,
                has_template: false,
                has_interactive_template: false,
                ..ClipboardItem::default()
            },
            ClipboardItem {
                id: "i1".to_string(),
                title: Some("Shot".to_string()),
                content: format!("[图片] {}", saved.hash),
                html: None,
                rtf: None,
                has_html: false,
                has_rtf: false,
                item_type: "image".to_string(),
                timestamp: 2000,
                pinned: false,
                favorited: false,
                copy_count: 1,
                first_timestamp: 2000,
                copy_timestamps: vec![2000],
                workspace: None,
                workspace_manual: false,
                source_application: None,
                image_path: Some(saved.path.clone()),
                files: None,
                tags: Vec::new(),
                ocr_text: Some("OCR text".to_string()),
                trigger_keyword: None,
                vault: false,
                content_truncated: false,
                content_length: 0,
                ocr_truncated: false,
                has_template: false,
                has_interactive_template: false,
                ..ClipboardItem::default()
            },
        ];

        let src_settings = Settings {
            theme: "ocean".to_string(),
            hotkey: "Ctrl+Alt+Z".to_string(),
            last_quick_x: Some(120),
            last_quick_y: Some(240),
            context_paste: crate::models::ContextPasteSettings {
                markdown_assets_dir: r"C:\Users\Alice\Pictures\ClipMaster-Assets".to_string(),
                ..Default::default()
            },
            folder_sync: crate::models::FolderSyncSettings {
                enabled: true,
                sync_dir: r"D:\PC-A-Sync".to_string(),
                device_id: "device-pc-a".to_string(),
                scope: "all-text".to_string(),
                interval_minutes: 10,
                sync_favorite_images: false,
                max_sync_image_kb: 1024,
                sync_config: false,
            },
            ..Default::default()
        };

        let blob = export_encrypted_backup_to_bytes(
            &items,
            &src_settings,
            &src_images,
            "super-secret-pass",
            true,
            10_000,
        )
        .unwrap();
        assert_eq!(&blob[..5], BACKUP_MAGIC);

        // Wrong passphrase must fail cleanly.
        assert!(import_encrypted_backup_from_bytes(
            &blob,
            "wrong-passphrase",
            &Settings::default(),
            &dst_images
        )
        .is_err());

        // Corrupt magic must fail cleanly.
        let mut corrupt = blob.clone();
        corrupt[0] = b'X';
        assert!(import_encrypted_backup_from_bytes(
            &corrupt,
            "super-secret-pass",
            &Settings::default(),
            &dst_images
        )
        .is_err());

        // Valid restore recovers image, title, theme, while preserving local hotkey,
        // folder sync identity, and quick-paste window coordinates.
        let local_settings = Settings {
            hotkey: "Alt+Shift+V".to_string(),
            last_quick_x: Some(800),
            last_quick_y: Some(600),
            context_paste: crate::models::ContextPasteSettings {
                markdown_assets_dir: r"C:\Users\Bob\Pictures\ClipMaster-Assets".to_string(),
                ..Default::default()
            },
            folder_sync: crate::models::FolderSyncSettings {
                enabled: false,
                sync_dir: r"D:\PC-B-Sync".to_string(),
                device_id: "device-pc-b".to_string(),
                scope: "favorites-and-templates".to_string(),
                interval_minutes: 5,
                sync_favorite_images: false,
                max_sync_image_kb: 1024,
                sync_config: false,
            },
            ..Default::default()
        };
        let restored = import_encrypted_backup_from_bytes(
            &blob,
            "super-secret-pass",
            &local_settings,
            &dst_images,
        )
        .unwrap();
        assert_eq!(restored.items.len(), 2);
        assert_eq!(restored.imported_images, 1);
        assert_eq!(restored.settings.theme, "ocean");
        assert_eq!(restored.settings.hotkey, "Alt+Shift+V");
        assert_eq!(restored.settings.folder_sync.device_id, "device-pc-b");
        assert_eq!(restored.settings.folder_sync.sync_dir, r"D:\PC-B-Sync");
        assert!(!restored.settings.folder_sync.enabled);
        assert_eq!(restored.settings.last_quick_x, Some(800));
        assert_eq!(restored.settings.last_quick_y, Some(600));
        assert_eq!(
            restored.settings.context_paste.markdown_assets_dir,
            r"C:\Users\Bob\Pictures\ClipMaster-Assets"
        );
        let restored_img = restored.items.iter().find(|i| i.id == "i1").unwrap();
        assert!(dst_images
            .read_image_bytes(restored_img.image_path.as_deref().unwrap())
            .is_some());

        let _ = std::fs::remove_dir_all(&base);
    }
}
