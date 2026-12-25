//! Zero-cloud end-to-end encrypted folder sync (`.cmsync`).
//!
//! Works with any user-chosen local folder (OneDrive, Syncthing, Dropbox,
//! iCloud Drive, NAS/SMB share) without opening network ports or trusting any
//! server. Each device writes atomically ONLY to its own
//! `device-<device_id>.cmsync` snapshot file, avoiding file-level write races.
//!
//! Merges are deterministic using `dedupe_hash` + `timestamp` + a bounded
//! tombstone map (`dedupe_hash -> deleted_at_ms`, pruned after 90 days).
//! Re-copying an item after deletion yields a newer timestamp than its
//! tombstone and cleanly resurrects it.

use crate::core::image_pipeline::ImagePipeline;
use crate::core::state::dedupe_history;
use crate::core::template::has_template_variables;
use crate::models::{
    normalize_tags, normalize_title, normalize_workspace, ClipboardItem, SyncDeviceInfo,
    SyncedConfigBundle, CLIPBOARD_TYPES, MAX_COPY_TIMESTAMPS, MAX_TEXT_BYTES,
};
use crate::storage::db::compute_dedupe_hash;
use crate::storage::encrypted_backup::{decrypt_with_passphrase, encrypt_with_passphrase};
use serde::{Deserialize, Serialize};
use sha2::{Digest, Sha256};
use std::collections::{HashMap, HashSet};
use std::path::Path;
use std::time::SystemTime;

pub const SYNC_MAGIC: &[u8; 5] = b"CMSY1";
pub const BLOB_MAGIC: &[u8; 5] = b"CMBL1";
pub const TOMBSTONE_RETENTION_MS: i64 = 90 * 24 * 60 * 60 * 1000;
pub const BLOB_ORPHAN_RETENTION_MS: i64 = 7 * 24 * 60 * 60 * 1000;
pub const MAX_TOMBSTONES: usize = 2000;
pub const MAX_SYNC_FILE_BYTES: u64 = 32 * 1024 * 1024;
pub const MAX_SYNC_BLOB_BYTES: usize = 4 * 1024 * 1024;

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
#[serde(rename_all = "camelCase")]
pub struct SyncFlagState {
    pub pinned: bool,
    pub favorited: bool,
    pub updated_at: i64,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct DeviceSyncSnapshot {
    pub version: u32,
    pub device_id: String,
    pub updated_at: i64,
    pub items: Vec<ClipboardItem>,
    #[serde(default)]
    pub tombstones: HashMap<String, i64>,
    #[serde(default)]
    pub flag_updates: HashMap<String, SyncFlagState>,
    #[serde(default)]
    pub image_blob_hashes: HashMap<String, String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub config_bundle: Option<SyncedConfigBundle>,
}

pub struct SyncMergeOutcome {
    pub merged_history: Vec<ClipboardItem>,
    pub merged_tombstones: HashMap<String, i64>,
    pub merged_flag_updates: HashMap<String, SyncFlagState>,
    pub merged_config_bundle: Option<SyncedConfigBundle>,
    pub config_updated_from_remote: bool,
    pub remote_devices: usize,
    pub synced_items: usize,
    pub changed: bool,
    pub wrote_snapshot: bool,
    pub outbound_fingerprint: String,
}

fn is_valid_sha256_hex(s: &str) -> bool {
    s.len() == 64
        && s.bytes()
            .all(|b| b.is_ascii_digit() || (b'a'..=b'f').contains(&b))
}

fn sha256_hex(bytes: &[u8]) -> String {
    format!("{:x}", Sha256::digest(bytes))
}

pub fn is_valid_device_id(id: &str) -> bool {
    !id.is_empty()
        && id.len() <= 32
        && id
            .bytes()
            .all(|b| b.is_ascii_alphanumeric() || b == b'-' || b == b'_')
}

pub fn list_sync_devices(sync_dir: &Path, own_device_id: &str) -> Vec<SyncDeviceInfo> {
    let mut out = Vec::new();
    let Ok(rd) = std::fs::read_dir(sync_dir) else {
        return out;
    };
    for entry in rd.flatten() {
        let name = entry.file_name().to_string_lossy().into_owned();
        if !name.starts_with("device-") || !name.ends_with(".cmsync") {
            continue;
        }
        let dev_id = name["device-".len()..name.len() - ".cmsync".len()].to_string();
        if !is_valid_device_id(&dev_id) {
            continue;
        }
        let is_self = dev_id == own_device_id;
        let meta = entry.metadata().ok();
        let size_bytes = meta.as_ref().map(|m| m.len()).unwrap_or(0);
        let modified_at = meta
            .and_then(|m| m.modified().ok())
            .and_then(|t| t.duration_since(SystemTime::UNIX_EPOCH).ok())
            .map(|d| d.as_millis() as i64);
        out.push(SyncDeviceInfo {
            device_id: dev_id,
            file_name: name,
            is_self,
            size_bytes,
            modified_at,
        });
    }
    out.sort_by(|a, b| {
        b.is_self
            .cmp(&a.is_self)
            .then_with(|| b.modified_at.cmp(&a.modified_at))
    });
    out
}

pub fn delete_sync_device_snapshot(
    sync_dir: &Path,
    own_device_id: &str,
    target_device_id: &str,
) -> Result<(), String> {
    if !is_valid_device_id(target_device_id) {
        return Err("Invalid device ID".to_string());
    }
    if target_device_id == own_device_id {
        return Err("Cannot delete this device's own sync snapshot".to_string());
    }
    let path = sync_dir.join(device_snapshot_filename(target_device_id));
    if path.exists() {
        std::fs::remove_file(&path)
            .map_err(|e| format!("Failed to remove device snapshot: {e}"))?;
    }
    Ok(())
}

fn cleanup_orphan_blobs(blobs_dir: &Path, referenced: &HashSet<String>, now_ms: i64) {
    let Ok(rd) = std::fs::read_dir(blobs_dir) else {
        return;
    };
    for entry in rd.flatten() {
        let name = entry.file_name().to_string_lossy().into_owned();
        if !name.ends_with(".cmblob") {
            continue;
        }
        let stem = &name[..name.len() - ".cmblob".len()];
        if referenced.contains(stem) {
            continue;
        }
        let age_ms = entry
            .metadata()
            .and_then(|m| m.modified())
            .ok()
            .and_then(|t| t.duration_since(SystemTime::UNIX_EPOCH).ok())
            .map(|d| now_ms.saturating_sub(d.as_millis() as i64))
            .unwrap_or(0);
        if age_ms >= BLOB_ORPHAN_RETENTION_MS {
            let _ = std::fs::remove_file(entry.path());
        }
    }
}

/// Sanitize items decoded from a peer's `.cmsync` snapshot so untrusted or
/// corrupted remote files cannot inject vault items, file lists, invalid types,
/// or oversized payloads.
fn sanitize_inbound_sync_items(
    items: Vec<ClipboardItem>,
    blob_hashes: &HashMap<String, String>,
    allow_images: bool,
) -> Vec<ClipboardItem> {
    items
        .into_iter()
        .filter(|item| {
            if item.item_type == "file-list"
                || item.content.trim().is_empty()
                || item.content.len() > MAX_TEXT_BYTES
            {
                return false;
            }
            if item.item_type == "image" {
                let h = compute_dedupe_hash(item);
                return allow_images
                    && blob_hashes
                        .get(&h)
                        .is_some_and(|bh| is_valid_sha256_hex(bh));
            }
            true
        })
        .map(|mut item| {
            if !CLIPBOARD_TYPES.contains(&item.item_type.as_str()) {
                item.item_type = "text".to_string();
            }
            item.title = normalize_title(item.title.as_deref());
            item.trigger_keyword =
                crate::models::normalize_trigger_keyword(item.trigger_keyword.as_deref());
            item.tags = normalize_tags(&item.tags);
            item.workspace = normalize_workspace(item.workspace.as_deref());
            item.vault = false;
            item.image_path = None;
            item.files = None;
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
            item
        })
        .collect()
}

/// Order-independent SHA-256 fingerprint over synced items (including metadata),
/// tombstones, and LWW pin/favorite states so steady-state sync cycles avoid
/// pointless PBKDF2 rewrites.
pub fn compute_snapshot_fingerprint(
    items: &[ClipboardItem],
    tombstones: &HashMap<String, i64>,
    flag_updates: &HashMap<String, SyncFlagState>,
) -> String {
    let mut item_keys: Vec<String> = items
        .iter()
        .map(|i| {
            let mut tags = i.tags.clone();
            tags.sort();
            format!(
                "{}|{}|{}|{}|{}|{}|{}|{}|{}",
                compute_dedupe_hash(i),
                i.timestamp,
                i.pinned as u8,
                i.favorited as u8,
                i.title.as_deref().unwrap_or(""),
                tags.join("\u{1f}"),
                i.workspace.as_deref().unwrap_or(""),
                i.ocr_text.as_deref().unwrap_or(""),
                i.content.len(),
            )
        })
        .collect();
    item_keys.sort();

    let mut tomb_keys: Vec<(&str, i64)> =
        tombstones.iter().map(|(k, &v)| (k.as_str(), v)).collect();
    tomb_keys.sort_by(|a, b| a.0.cmp(b.0).then_with(|| a.1.cmp(&b.1)));

    let mut flag_keys: Vec<(&str, bool, bool, i64)> = flag_updates
        .iter()
        .map(|(k, v)| (k.as_str(), v.pinned, v.favorited, v.updated_at))
        .collect();
    flag_keys.sort_by(|a, b| a.0.cmp(b.0).then_with(|| a.3.cmp(&b.3)));

    let mut h = Sha256::new();
    for k in item_keys {
        h.update((k.len() as u64).to_be_bytes());
        h.update(k.as_bytes());
    }
    h.update(b"\0TOMB\0");
    for (k, ts) in tomb_keys {
        h.update((k.len() as u64).to_be_bytes());
        h.update(k.as_bytes());
        h.update(ts.to_be_bytes());
    }
    h.update(b"\0FLAG\0");
    for (k, pinned, fav, ts) in flag_keys {
        h.update((k.len() as u64).to_be_bytes());
        h.update(k.as_bytes());
        h.update([pinned as u8, fav as u8]);
        h.update(ts.to_be_bytes());
    }
    format!("{:x}", h.finalize())
}

pub fn filter_items_for_sync(items: &[ClipboardItem], scope: &str) -> Vec<ClipboardItem> {
    filter_items_for_sync_with_images(items, scope, false)
}

pub fn filter_items_for_sync_with_images(
    items: &[ClipboardItem],
    scope: &str,
    include_favorite_images: bool,
) -> Vec<ClipboardItem> {
    items
        .iter()
        .filter(|item| {
            if item.vault || item.item_type == "file-list" {
                return false;
            }
            if item.item_type == "image" {
                return include_favorite_images && (item.favorited || item.pinned);
            }
            if scope == "all-text" {
                return true;
            }
            item.pinned || item.favorited || has_template_variables(&item.content)
        })
        .cloned()
        .map(|mut i| {
            i.image_path = None;
            i.files = None;
            i
        })
        .collect()
}

pub fn prune_tombstones(map: &mut HashMap<String, i64>, now_ms: i64) {
    let cutoff = now_ms.saturating_sub(TOMBSTONE_RETENTION_MS);
    map.retain(|_, &mut ts| ts >= cutoff);
    if map.len() > MAX_TOMBSTONES {
        let mut pairs: Vec<(String, i64)> = map.drain().collect();
        pairs.sort_by_key(|(_, ts)| std::cmp::Reverse(*ts));
        pairs.truncate(MAX_TOMBSTONES);
        for (k, v) in pairs {
            map.insert(k, v);
        }
    }
}

pub fn prune_flag_updates(map: &mut HashMap<String, SyncFlagState>, now_ms: i64) {
    let cutoff = now_ms.saturating_sub(TOMBSTONE_RETENTION_MS);
    map.retain(|_, v| v.updated_at >= cutoff);
    if map.len() > MAX_TOMBSTONES {
        let mut pairs: Vec<(String, SyncFlagState)> = map.drain().collect();
        pairs.sort_by_key(|(_, v)| std::cmp::Reverse(v.updated_at));
        pairs.truncate(MAX_TOMBSTONES);
        for (k, v) in pairs {
            map.insert(k, v);
        }
    }
}

pub fn device_snapshot_filename(device_id: &str) -> String {
    format!("device-{device_id}.cmsync")
}

/// Order-independent SHA-256 fingerprint over all remote `device-*.cmsync`
/// snapshots and `blobs/*.cmblob` files (name, size, mtime nanos) so multi-device
/// updates with skewed clocks or late-arriving blobs always trigger a sync cycle.
pub fn remote_sync_state_fingerprint(sync_dir: &Path, own_device_id: &str) -> String {
    let own_name = device_snapshot_filename(own_device_id);
    let mut entries: Vec<(String, u64, u128)> = Vec::new();
    if let Ok(rd) = std::fs::read_dir(sync_dir) {
        for entry in rd.flatten() {
            let name = entry.file_name().to_string_lossy().into_owned();
            if !name.starts_with("device-") || !name.ends_with(".cmsync") || name == own_name {
                continue;
            }
            if let Ok(meta) = entry.metadata() {
                let mtime_nanos = meta
                    .modified()
                    .ok()
                    .and_then(|t| t.duration_since(SystemTime::UNIX_EPOCH).ok())
                    .map(|d| d.as_nanos())
                    .unwrap_or(0);
                entries.push((format!("snap:{name}"), meta.len(), mtime_nanos));
            }
        }
    }
    let blobs_dir = sync_dir.join("blobs");
    if let Ok(rd) = std::fs::read_dir(&blobs_dir) {
        for entry in rd.flatten() {
            let name = entry.file_name().to_string_lossy().into_owned();
            if !name.ends_with(".cmblob") {
                continue;
            }
            if let Ok(meta) = entry.metadata() {
                let mtime_nanos = meta
                    .modified()
                    .ok()
                    .and_then(|t| t.duration_since(SystemTime::UNIX_EPOCH).ok())
                    .map(|d| d.as_nanos())
                    .unwrap_or(0);
                entries.push((format!("blob:{name}"), meta.len(), mtime_nanos));
            }
        }
    }
    entries.sort();
    let mut h = Sha256::new();
    for (name, len, mtime) in entries {
        h.update((name.len() as u64).to_be_bytes());
        h.update(name.as_bytes());
        h.update(len.to_be_bytes());
        h.update(mtime.to_be_bytes());
    }
    format!("{:x}", h.finalize())
}

/// Filter items eligible for outbound sync, excluding favorite images that exceed
/// `max_sync_image_kb` / `MAX_SYNC_BLOB_BYTES` or cannot be read so `synced_items`
/// and `outbound_fingerprint` stay exact across write and no-op cycles.
pub fn filter_outbound_items_for_sync(
    cfg: &SyncCycleConfig<'_>,
    items: &[ClipboardItem],
) -> Vec<ClipboardItem> {
    let include_images = cfg.sync_favorite_images && cfg.images.is_some();
    let max_bytes = (cfg.max_sync_image_kb.clamp(64, 4096) as usize) * 1024;
    let eligible_img_hashes: HashSet<String> = if include_images {
        let Some(pipeline) = cfg.images else {
            return Vec::new();
        };
        items
            .iter()
            .filter(|i| !i.vault && i.item_type == "image" && (i.favorited || i.pinned))
            .filter(|i| {
                i.image_path
                    .as_deref()
                    .and_then(|p| pipeline.read_image_bytes(p))
                    .is_some_and(|b| {
                        !b.is_empty() && b.len() <= max_bytes && b.len() <= MAX_SYNC_BLOB_BYTES
                    })
            })
            .map(compute_dedupe_hash)
            .collect()
    } else {
        HashSet::new()
    };

    filter_items_for_sync_with_images(items, cfg.scope, include_images)
        .into_iter()
        .filter(|item| {
            item.item_type != "image" || eligible_img_hashes.contains(&compute_dedupe_hash(item))
        })
        .collect()
}

/// Inspect the newest modification time of other devices' `.cmsync` files.
pub fn latest_remote_mtime(sync_dir: &Path, own_device_id: &str) -> Option<SystemTime> {
    let own_name = device_snapshot_filename(own_device_id);
    let mut latest: Option<SystemTime> = None;
    let Ok(rd) = std::fs::read_dir(sync_dir) else {
        return None;
    };
    for entry in rd.flatten() {
        let name = entry.file_name().to_string_lossy().into_owned();
        if !name.starts_with("device-") || !name.ends_with(".cmsync") || name == own_name {
            continue;
        }
        if let Ok(mtime) = entry.metadata().and_then(|m| m.modified()) {
            latest = Some(match latest {
                Some(prev) if prev >= mtime => prev,
                _ => mtime,
            });
        }
    }
    latest
}

pub struct SyncCycleConfig<'a> {
    pub sync_dir: &'a Path,
    pub device_id: &'a str,
    pub scope: &'a str,
    pub passphrase: &'a str,
    pub iterations: u32,
    pub now_ms: i64,
    pub last_written_fingerprint: Option<&'a str>,
    pub sync_favorite_images: bool,
    pub max_sync_image_kb: u32,
    pub images: Option<&'a ImagePipeline>,
    pub sync_config: bool,
    pub local_config_bundle: Option<&'a SyncedConfigBundle>,
}

fn export_favorite_image_blobs(
    cfg: &SyncCycleConfig<'_>,
    items: &[ClipboardItem],
    blobs_dir: &Path,
) -> (HashMap<String, String>, HashSet<String>) {
    let mut map = HashMap::new();
    let mut kept_item_hashes = HashSet::new();
    let Some(pipeline) = cfg.images else {
        return (map, kept_item_hashes);
    };
    let max_bytes = (cfg.max_sync_image_kb.clamp(64, 4096) as usize) * 1024;
    for item in items {
        if item.vault || item.item_type != "image" || !(item.favorited || item.pinned) {
            continue;
        }
        let Some(ref path) = item.image_path else {
            continue;
        };
        let Some(png) = pipeline.read_image_bytes(path) else {
            continue;
        };
        if png.is_empty() || png.len() > max_bytes || png.len() > MAX_SYNC_BLOB_BYTES {
            continue;
        }
        let digest = sha256_hex(&png);
        let blob_path = blobs_dir.join(format!("{digest}.cmblob"));
        if !blob_path.exists() {
            if let Ok(enc) =
                encrypt_with_passphrase(BLOB_MAGIC, &png, cfg.passphrase, cfg.iterations)
            {
                let tmp = blobs_dir.join(format!("{digest}.{}.cmblob.tmp", cfg.device_id));
                if std::fs::write(&tmp, &enc).is_ok() && std::fs::rename(&tmp, &blob_path).is_err()
                {
                    let _ = std::fs::remove_file(&tmp);
                }
            }
        }
        if blob_path.exists() {
            let dedupe = compute_dedupe_hash(item);
            kept_item_hashes.insert(dedupe.clone());
            map.insert(dedupe, digest);
        }
    }
    (map, kept_item_hashes)
}

pub fn write_local_device_snapshot(
    cfg: &SyncCycleConfig<'_>,
    items: &[ClipboardItem],
    tombstones: &HashMap<String, i64>,
    flag_updates: &HashMap<String, SyncFlagState>,
) -> Result<usize, String> {
    std::fs::create_dir_all(cfg.sync_dir)
        .map_err(|e| format!("Failed to create sync directory: {e}"))?;
    let blobs_dir = cfg.sync_dir.join("blobs");
    let (image_blob_hashes, allowed_img_hashes) =
        if cfg.sync_favorite_images && cfg.images.is_some() {
            std::fs::create_dir_all(&blobs_dir)
                .map_err(|e| format!("Failed to create sync blobs directory: {e}"))?;
            export_favorite_image_blobs(cfg, items, &blobs_dir)
        } else {
            (HashMap::new(), HashSet::new())
        };
    let filtered: Vec<ClipboardItem> = filter_items_for_sync_with_images(
        items,
        cfg.scope,
        cfg.sync_favorite_images && cfg.images.is_some(),
    )
    .into_iter()
    .filter(|item| {
        if item.item_type == "image" {
            allowed_img_hashes.contains(&compute_dedupe_hash(item))
        } else {
            true
        }
    })
    .collect();
    let count = filtered.len();
    let snap = DeviceSyncSnapshot {
        version: 1,
        device_id: cfg.device_id.to_string(),
        updated_at: cfg.now_ms,
        items: filtered,
        tombstones: tombstones.clone(),
        flag_updates: flag_updates.clone(),
        image_blob_hashes,
        config_bundle: if cfg.sync_config {
            cfg.local_config_bundle.cloned()
        } else {
            None
        },
    };
    let json =
        serde_json::to_vec(&snap).map_err(|e| format!("Failed to serialize sync snapshot: {e}"))?;
    let enc = encrypt_with_passphrase(SYNC_MAGIC, &json, cfg.passphrase, cfg.iterations)?;

    let final_path = cfg.sync_dir.join(device_snapshot_filename(cfg.device_id));
    let tmp_path = cfg
        .sync_dir
        .join(format!("device-{}.cmsync.tmp", cfg.device_id));
    std::fs::write(&tmp_path, &enc)
        .map_err(|e| format!("Failed to write temp sync snapshot: {e}"))?;
    std::fs::rename(&tmp_path, &final_path)
        .map_err(|e| format!("Failed to commit sync snapshot: {e}"))?;
    Ok(count)
}

/// Read all remote `device-*.cmsync` files in `cfg.sync_dir`, merge them
/// deterministically with `local_history` + `local_tombstones`, and write back
/// this device's updated snapshot atomically.
pub fn run_folder_sync_cycle(
    cfg: &SyncCycleConfig<'_>,
    local_history: &[ClipboardItem],
    local_tombstones: &HashMap<String, i64>,
    local_flag_updates: &HashMap<String, SyncFlagState>,
) -> Result<SyncMergeOutcome, String> {
    std::fs::create_dir_all(cfg.sync_dir)
        .map_err(|e| format!("Failed to access sync directory: {e}"))?;

    let own_name = device_snapshot_filename(cfg.device_id);
    let blobs_dir = cfg.sync_dir.join("blobs");
    let mut referenced_blobs: HashSet<String> = HashSet::new();
    let local_existing_hashes: HashSet<String> = local_history
        .iter()
        .filter(|i| i.item_type == "image" && i.image_path.is_some())
        .map(compute_dedupe_hash)
        .collect();
    let mut merged_tombstones = local_tombstones.clone();
    let mut merged_flag_updates = local_flag_updates.clone();
    let mut merged_config_bundle = cfg.local_config_bundle.cloned();
    let mut config_updated_from_remote = false;
    let mut all_items: Vec<ClipboardItem> = local_history.to_vec();
    let mut remote_devices = 0usize;
    let mut auth_error: Option<String> = None;

    let entries = std::fs::read_dir(cfg.sync_dir)
        .map_err(|e| format!("Failed to list sync directory: {e}"))?;
    for entry in entries.flatten() {
        let name = entry.file_name().to_string_lossy().into_owned();
        if !name.starts_with("device-") || !name.ends_with(".cmsync") || name == own_name {
            continue;
        }
        let meta_len = entry.metadata().map(|m| m.len()).unwrap_or(u64::MAX);
        if meta_len > MAX_SYNC_FILE_BYTES {
            log::warn!("folder_sync: skipping oversized snapshot {name} ({meta_len} bytes)");
            continue;
        }
        let Ok(raw) = std::fs::read(entry.path()) else {
            continue;
        };
        let plain = match decrypt_with_passphrase(SYNC_MAGIC, &raw, cfg.passphrase) {
            Ok(p) => p,
            Err(e) => {
                // Surface wrong-passphrase explicitly if no remote file decrypts cleanly;
                // transient half-written files from a sync daemon are skipped with a warning.
                log::warn!("folder_sync: skipping {name}: {e}");
                auth_error = Some(e);
                continue;
            }
        };
        let Ok(snap) = serde_json::from_slice::<DeviceSyncSnapshot>(&plain) else {
            log::warn!("folder_sync: invalid JSON in {name}");
            continue;
        };
        remote_devices += 1;
        for (hash, ts) in snap.tombstones {
            let cur = merged_tombstones.entry(hash).or_insert(0);
            if ts > *cur {
                *cur = ts;
            }
        }
        for (hash, state) in snap.flag_updates {
            let replace = match merged_flag_updates.get(&hash) {
                Some(cur) => state.updated_at > cur.updated_at,
                None => true,
            };
            if replace {
                merged_flag_updates.insert(hash, state);
            }
        }
        for hash in snap.image_blob_hashes.values() {
            if is_valid_sha256_hex(hash) {
                referenced_blobs.insert(hash.clone());
            }
        }
        if cfg.sync_config {
            if let Some(remote_cfg) = snap.config_bundle {
                let local_ts = merged_config_bundle
                    .as_ref()
                    .map(|c| c.updated_at)
                    .unwrap_or(0);
                if remote_cfg.updated_at > local_ts {
                    merged_config_bundle = Some(remote_cfg);
                    config_updated_from_remote = true;
                }
            }
        }
        let mut inbound = sanitize_inbound_sync_items(
            snap.items,
            &snap.image_blob_hashes,
            cfg.sync_favorite_images && cfg.images.is_some(),
        );
        if cfg.sync_favorite_images {
            if let Some(pipeline) = cfg.images {
                for item in &mut inbound {
                    if item.item_type != "image" {
                        continue;
                    }
                    let dedupe = compute_dedupe_hash(item);
                    if local_existing_hashes.contains(&dedupe) {
                        continue;
                    }
                    let Some(blob_hash) = snap.image_blob_hashes.get(&dedupe) else {
                        continue;
                    };
                    if !is_valid_sha256_hex(blob_hash) {
                        continue;
                    }
                    let blob_path = blobs_dir.join(format!("{blob_hash}.cmblob"));
                    let Ok(raw) = std::fs::read(&blob_path) else {
                        continue;
                    };
                    if raw.len() > MAX_SYNC_BLOB_BYTES + 128 {
                        continue;
                    }
                    let Ok(plain) = decrypt_with_passphrase(BLOB_MAGIC, &raw, cfg.passphrase)
                    else {
                        continue;
                    };
                    if sha256_hex(&plain) != *blob_hash {
                        log::warn!("folder_sync: blob checksum mismatch for {blob_hash}");
                        continue;
                    }
                    if let Ok(saved) = pipeline.import_raw_image_bytes(&plain) {
                        item.image_path = Some(saved.path);
                    }
                }
            }
        }
        inbound.retain(|i| {
            i.item_type != "image"
                || i.image_path.is_some()
                || local_existing_hashes.contains(&compute_dedupe_hash(i))
        });
        all_items.extend(inbound);
    }

    if remote_devices == 0 {
        if let Some(err) = auth_error {
            return Err(err);
        }
    }

    prune_tombstones(&mut merged_tombstones, cfg.now_ms);
    prune_flag_updates(&mut merged_flag_updates, cfg.now_ms);

    let deduped = dedupe_history(all_items);
    let mut merged_history: Vec<ClipboardItem> = deduped
        .into_iter()
        .filter(|item| {
            if item.vault {
                return true;
            }
            let h = compute_dedupe_hash(item);
            match merged_tombstones.get(&h) {
                Some(&deleted_at) => item.timestamp > deleted_at,
                None => true,
            }
        })
        .map(|mut item| {
            if !item.vault {
                let h = compute_dedupe_hash(&item);
                if let Some(flag) = merged_flag_updates.get(&h) {
                    item.pinned = flag.pinned;
                    item.favorited = flag.favorited;
                }
            }
            item
        })
        .collect();
    merged_history.sort_by(|a, b| {
        b.pinned
            .cmp(&a.pinned)
            .then_with(|| b.favorited.cmp(&a.favorited))
            .then_with(|| b.timestamp.cmp(&a.timestamp))
    });

    let empty_tombs = HashMap::new();
    let empty_flags = HashMap::new();
    let changed = compute_snapshot_fingerprint(local_history, &empty_tombs, &empty_flags)
        != compute_snapshot_fingerprint(&merged_history, &empty_tombs, &empty_flags);

    let outbound_items = filter_outbound_items_for_sync(cfg, &merged_history);
    let mut outbound_fingerprint =
        compute_snapshot_fingerprint(&outbound_items, &merged_tombstones, &merged_flag_updates);
    if cfg.sync_config {
        let cfg_ts = merged_config_bundle
            .as_ref()
            .map(|c| c.updated_at)
            .unwrap_or(0);
        outbound_fingerprint.push_str(&format!(":cfg{cfg_ts}"));
    }
    let own_path = cfg.sync_dir.join(&own_name);
    let needs_write =
        !own_path.exists() || cfg.last_written_fingerprint != Some(outbound_fingerprint.as_str());

    let (synced_items, wrote_snapshot) = if needs_write {
        let write_cfg = SyncCycleConfig {
            local_config_bundle: merged_config_bundle.as_ref(),
            ..SyncCycleConfig {
                sync_dir: cfg.sync_dir,
                device_id: cfg.device_id,
                scope: cfg.scope,
                passphrase: cfg.passphrase,
                iterations: cfg.iterations,
                now_ms: cfg.now_ms,
                last_written_fingerprint: cfg.last_written_fingerprint,
                sync_favorite_images: cfg.sync_favorite_images,
                max_sync_image_kb: cfg.max_sync_image_kb,
                images: cfg.images,
                sync_config: cfg.sync_config,
                local_config_bundle: None,
            }
        };
        let count = write_local_device_snapshot(
            &write_cfg,
            &merged_history,
            &merged_tombstones,
            &merged_flag_updates,
        )?;
        (count, true)
    } else {
        (outbound_items.len(), false)
    };
    if cfg.sync_favorite_images && cfg.images.is_some() {
        for item in &merged_history {
            if !item.vault && item.item_type == "image" && (item.favorited || item.pinned) {
                if let Some(ref p) = item.image_path {
                    if let Some(bytes) = cfg.images.and_then(|pl| pl.read_image_bytes(p)) {
                        referenced_blobs.insert(sha256_hex(&bytes));
                    }
                }
            }
        }
        cleanup_orphan_blobs(&blobs_dir, &referenced_blobs, cfg.now_ms);
    }

    Ok(SyncMergeOutcome {
        merged_history,
        merged_tombstones,
        merged_flag_updates,
        merged_config_bundle,
        config_updated_from_remote,
        remote_devices,
        synced_items,
        changed,
        wrote_snapshot,
        outbound_fingerprint,
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    fn mk(id: &str, content: &str, ts: i64, favorited: bool) -> ClipboardItem {
        ClipboardItem {
            id: id.to_string(),
            title: None,
            content: content.to_string(),
            html: None,
            rtf: None,
            has_html: false,
            has_rtf: false,
            item_type: "text".to_string(),
            timestamp: ts,
            pinned: false,
            favorited,
            vault: false,
            copy_count: 1,
            first_timestamp: ts,
            copy_timestamps: vec![ts],
            workspace: None,
            workspace_manual: false,
            source_application: None,
            image_path: None,
            files: None,
            tags: Vec::new(),
            ocr_text: None,
            trigger_keyword: None,
            content_truncated: false,
            content_length: 0,
            ocr_truncated: false,
            has_template: false,
            has_interactive_template: false,
            ..ClipboardItem::default()
        }
    }

    #[test]
    fn two_device_sync_propagates_merges_tombstones_and_resurrects() {
        let dir = std::env::temp_dir().join(format!("cm-sync-2dev-{}", uuid::Uuid::new_v4()));
        let pass = "shared-sync-secret";

        let item_a = mk("a1", "shared favorite snippet", 1000, true);
        let item_a_local = mk("a2", "normal unpinned note", 1000, false);
        let hist_a = vec![item_a.clone(), item_a_local];
        let tomb_a = HashMap::new();

        let cfg = |device_id, passphrase, now_ms| SyncCycleConfig {
            sync_dir: &dir,
            device_id,
            scope: "favorites-and-templates",
            passphrase,
            iterations: 10_000,
            now_ms,
            last_written_fingerprint: None,
            sync_favorite_images: false,
            max_sync_image_kb: 1024,
            images: None,
            sync_config: false,
            local_config_bundle: None,
        };

        // Device A pushes (scope = favorites-and-templates => excludes item_a_local).
        let empty_flags = HashMap::new();
        let out_a = run_folder_sync_cycle(&cfg("devA", pass, 1500), &hist_a, &tomb_a, &empty_flags)
            .unwrap();
        assert_eq!(out_a.synced_items, 1);

        // Wrong passphrase on Device B fails cleanly.
        assert!(run_folder_sync_cycle(
            &cfg("devB", "wrong-pass", 2000),
            &[],
            &HashMap::new(),
            &empty_flags
        )
        .is_err());

        // Device B pulls item_a.
        let out_b =
            run_folder_sync_cycle(&cfg("devB", pass, 2000), &[], &HashMap::new(), &empty_flags)
                .unwrap();
        assert_eq!(out_b.remote_devices, 1);
        assert!(out_b.changed);
        assert_eq!(out_b.merged_history.len(), 1);
        assert_eq!(out_b.merged_history[0].content, "shared favorite snippet");

        // Device B deletes item_a at t=3000 (tombstone propagates back to A).
        let mut tomb_b = out_b.merged_tombstones;
        tomb_b.insert(compute_dedupe_hash(&item_a), 3000);
        run_folder_sync_cycle(&cfg("devB", pass, 3000), &[], &tomb_b, &empty_flags).unwrap();

        let out_a2 = run_folder_sync_cycle(
            &cfg("devA", pass, 3500),
            &out_a.merged_history,
            &out_a.merged_tombstones,
            &empty_flags,
        )
        .unwrap();
        assert!(out_a2.changed);
        assert!(!out_a2
            .merged_history
            .iter()
            .any(|i| i.content == "shared favorite snippet"));

        // Re-copying at t=4000 resurrects item_a cleanly on Device B.
        let resurrected = mk("a3", "shared favorite snippet", 4000, true);
        let mut hist_a3 = out_a2.merged_history;
        hist_a3.push(resurrected);
        run_folder_sync_cycle(
            &cfg("devA", pass, 4000),
            &hist_a3,
            &out_a2.merged_tombstones,
            &empty_flags,
        )
        .unwrap();

        let out_b2 =
            run_folder_sync_cycle(&cfg("devB", pass, 4500), &[], &tomb_b, &empty_flags).unwrap();
        assert!(out_b2
            .merged_history
            .iter()
            .any(|i| i.content == "shared favorite snippet"));

        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn unpin_and_unfavorite_propagate_and_do_not_revert_across_devices() {
        let dir = std::env::temp_dir().join(format!("cm-sync-flags-{}", uuid::Uuid::new_v4()));
        let pass = "flags-sync-secret";

        let mut item = mk("f1", "pin toggle snippet", 1000, true);
        item.pinned = true;
        let h = compute_dedupe_hash(&item);

        let mk_cfg = |device_id, now_ms| SyncCycleConfig {
            sync_dir: &dir,
            device_id,
            scope: "favorites-and-templates",
            passphrase: pass,
            iterations: 10_000,
            now_ms,
            last_written_fingerprint: None,
            sync_favorite_images: false,
            max_sync_image_kb: 1024,
            images: None,
            sync_config: false,
            local_config_bundle: None,
        };

        // Device A pushes pinned+favorited item; Device B pulls it.
        let mut flags_a = HashMap::new();
        flags_a.insert(
            h.clone(),
            SyncFlagState {
                pinned: true,
                favorited: true,
                updated_at: 1000,
            },
        );
        let out_a = run_folder_sync_cycle(
            &mk_cfg("devA", 1100),
            std::slice::from_ref(&item),
            &HashMap::new(),
            &flags_a,
        )
        .unwrap();
        let out_b =
            run_folder_sync_cycle(&mk_cfg("devB", 1200), &[], &HashMap::new(), &HashMap::new())
                .unwrap();
        assert!(out_b.merged_history[0].pinned);
        assert!(out_b.merged_history[0].favorited);

        // Device A unpins and unfavorites at t=2000; must NOT revert on next sync!
        let mut local_a = out_a.merged_history;
        local_a[0].pinned = false;
        local_a[0].favorited = false;
        let mut unpin_flags_a = out_a.merged_flag_updates;
        unpin_flags_a.insert(
            h.clone(),
            SyncFlagState {
                pinned: false,
                favorited: false,
                updated_at: 2000,
            },
        );
        let out_a2 = run_folder_sync_cycle(
            &mk_cfg("devA", 2100),
            &local_a,
            &HashMap::new(),
            &unpin_flags_a,
        )
        .unwrap();
        assert!(!out_a2.merged_history[0].pinned);
        assert!(!out_a2.merged_history[0].favorited);

        let out_b2 = run_folder_sync_cycle(
            &mk_cfg("devB", 2200),
            &out_b.merged_history,
            &out_b.merged_tombstones,
            &out_b.merged_flag_updates,
        )
        .unwrap();
        assert!(!out_b2.merged_history[0].pinned);
        assert!(!out_b2.merged_history[0].favorited);

        // Re-pinning later at t=3000 wins over t=2000 unpin.
        let mut repin_flags_b = out_b2.merged_flag_updates;
        repin_flags_b.insert(
            h,
            SyncFlagState {
                pinned: true,
                favorited: false,
                updated_at: 3000,
            },
        );
        let out_b3 = run_folder_sync_cycle(
            &mk_cfg("devB", 3100),
            &out_b2.merged_history,
            &out_b2.merged_tombstones,
            &repin_flags_b,
        )
        .unwrap();
        assert!(out_b3.merged_history[0].pinned);
        assert!(!out_b3.merged_history[0].favorited);

        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn steady_state_two_device_sync_does_not_rewrite_snapshots() {
        let dir = std::env::temp_dir().join(format!("cm-sync-steady-{}", uuid::Uuid::new_v4()));
        let pass = "steady-sync-secret";
        let item = mk("s1", "steady favorite snippet", 1000, true);

        let cfg_a1 = SyncCycleConfig {
            sync_dir: &dir,
            device_id: "devA",
            scope: "favorites-and-templates",
            passphrase: pass,
            iterations: 10_000,
            now_ms: 1500,
            last_written_fingerprint: None,
            sync_favorite_images: false,
            max_sync_image_kb: 1024,
            images: None,
            sync_config: false,
            local_config_bundle: None,
        };
        let empty_flags = HashMap::new();
        let out_a1 = run_folder_sync_cycle(
            &cfg_a1,
            std::slice::from_ref(&item),
            &HashMap::new(),
            &empty_flags,
        )
        .unwrap();
        assert!(out_a1.wrote_snapshot);
        let path_a = dir.join(device_snapshot_filename("devA"));
        let bytes_a1 = std::fs::read(&path_a).unwrap();

        let cfg_a2 = SyncCycleConfig {
            now_ms: 2500,
            last_written_fingerprint: Some(&out_a1.outbound_fingerprint),
            ..cfg_a1
        };
        let out_a2 = run_folder_sync_cycle(
            &cfg_a2,
            &out_a1.merged_history,
            &out_a1.merged_tombstones,
            &out_a1.merged_flag_updates,
        )
        .unwrap();
        assert!(!out_a2.changed);
        assert!(!out_a2.wrote_snapshot);
        assert_eq!(std::fs::read(&path_a).unwrap(), bytes_a1);

        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn inbound_sanitization_same_ms_tombstone_and_metadata_change() {
        let dir = std::env::temp_dir().join(format!("cm-sync-san-{}", uuid::Uuid::new_v4()));
        std::fs::create_dir_all(&dir).unwrap();
        let pass = "sanitize-sync-secret";

        let base_item = mk("b1", "shared meta item", 2000, true);
        let mut peer_item = base_item.clone();
        peer_item.title = Some("Remote Title".to_string());
        peer_item.tags = vec!["remote".to_string()];

        let mut weird_item = mk("w1", "sanitized weird item", 2100, true);
        weird_item.item_type = "bogus-type".to_string();
        weird_item.has_html = true;
        weird_item.html = None;
        weird_item.ocr_text = Some("o".repeat(MAX_TEXT_BYTES + 1));
        weird_item.copy_timestamps = (0..50).collect();

        let mut bad_img = mk("bad-img", "[图片] abc", 2000, true);
        bad_img.item_type = "image".to_string();
        bad_img.image_path = Some("C:\\evil.png".to_string());

        let mut bad_file = mk("bad-file", "C:\\a.txt", 2000, true);
        bad_file.item_type = "file-list".to_string();
        bad_file.files = Some(vec!["C:\\a.txt".to_string()]);

        let oversized = mk("huge", &"x".repeat(MAX_TEXT_BYTES + 1), 2000, true);
        let same_ms_victim = mk("v1", "deleted same ms", 3000, true);

        let mut peer_tombs = HashMap::new();
        peer_tombs.insert(compute_dedupe_hash(&same_ms_victim), 3000);
        let peer_snap = DeviceSyncSnapshot {
            version: 1,
            device_id: "peer".to_string(),
            updated_at: 3500,
            items: vec![peer_item, weird_item, bad_img, bad_file, oversized],
            tombstones: peer_tombs,
            flag_updates: HashMap::new(),
            image_blob_hashes: HashMap::new(),
            config_bundle: None,
        };
        let enc = encrypt_with_passphrase(
            SYNC_MAGIC,
            &serde_json::to_vec(&peer_snap).unwrap(),
            pass,
            10_000,
        )
        .unwrap();
        std::fs::write(dir.join(device_snapshot_filename("peer")), enc).unwrap();

        let cfg = SyncCycleConfig {
            sync_dir: &dir,
            device_id: "local",
            scope: "favorites-and-templates",
            passphrase: pass,
            iterations: 10_000,
            now_ms: 4000,
            last_written_fingerprint: None,
            sync_favorite_images: false,
            max_sync_image_kb: 1024,
            images: None,
            sync_config: false,
            local_config_bundle: None,
        };
        let out = run_folder_sync_cycle(
            &cfg,
            &[base_item, same_ms_victim],
            &HashMap::new(),
            &HashMap::new(),
        )
        .unwrap();
        assert!(out.changed);
        assert_eq!(out.merged_history.len(), 2);
        let meta = out
            .merged_history
            .iter()
            .find(|i| i.content == "shared meta item")
            .unwrap();
        assert_eq!(meta.title.as_deref(), Some("Remote Title"));
        assert_eq!(meta.tags, vec!["remote"]);
        let weird = out
            .merged_history
            .iter()
            .find(|i| i.content == "sanitized weird item")
            .unwrap();
        assert_eq!(weird.item_type, "text");
        assert!(!weird.has_html);
        assert!(weird.ocr_text.is_none());
        assert_eq!(weird.copy_timestamps.len(), MAX_COPY_TIMESTAMPS);

        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn device_list_delete_safety_and_favorite_image_blob_sync() {
        use crate::storage::crypto::AppCipher;

        let base = std::env::temp_dir().join(format!("cm-sync-p2-{}", uuid::Uuid::new_v4()));
        let sync_dir = base.join("sync");
        let pipe_a =
            ImagePipeline::new(base.join("imgA"), AppCipher::from_raw_key([7u8; 32])).unwrap();
        let pipe_b =
            ImagePipeline::new(base.join("imgB"), AppCipher::from_raw_key([8u8; 32])).unwrap();

        let img = image::RgbaImage::from_pixel(4, 4, image::Rgba([20, 120, 220, 255]));
        let mut png = Vec::new();
        image::DynamicImage::ImageRgba8(img)
            .write_to(&mut std::io::Cursor::new(&mut png), image::ImageFormat::Png)
            .unwrap();
        let saved = pipe_a.import_raw_image_bytes(&png).unwrap();

        let mut fav_img = mk("img1", &format!("[图片] {}", saved.hash), 2000, true);
        fav_img.item_type = "image".to_string();
        fav_img.image_path = Some(saved.path);

        let mut vault_text = mk("v1", "top secret vault item", 2500, true);
        vault_text.vault = true;

        let pass = "sync-phase2-secret";
        let cfg_a = SyncCycleConfig {
            sync_dir: &sync_dir,
            device_id: "devA",
            scope: "all-text",
            passphrase: pass,
            iterations: 10_000,
            now_ms: 3000,
            last_written_fingerprint: None,
            sync_favorite_images: true,
            max_sync_image_kb: 256,
            images: Some(&pipe_a),
            sync_config: false,
            local_config_bundle: None,
        };
        let out_a = run_folder_sync_cycle(
            &cfg_a,
            &[fav_img, vault_text],
            &HashMap::new(),
            &HashMap::new(),
        )
        .unwrap();
        assert_eq!(out_a.synced_items, 1); // vault item excluded, favorite image included

        let cfg_b = SyncCycleConfig {
            device_id: "devB",
            images: Some(&pipe_b),
            now_ms: 3500,
            ..cfg_a
        };
        let out_b = run_folder_sync_cycle(&cfg_b, &[], &HashMap::new(), &HashMap::new()).unwrap();
        assert_eq!(out_b.merged_history.len(), 1);
        assert_eq!(out_b.merged_history[0].item_type, "image");
        assert!(out_b.merged_history[0].image_path.is_some());

        let devices = list_sync_devices(&sync_dir, "devA");
        assert_eq!(devices.len(), 2);
        assert!(devices[0].is_self);
        assert!(delete_sync_device_snapshot(&sync_dir, "devA", "devA").is_err());
        assert!(delete_sync_device_snapshot(&sync_dir, "devA", "../evil").is_err());
        delete_sync_device_snapshot(&sync_dir, "devA", "devB").unwrap();
        assert_eq!(list_sync_devices(&sync_dir, "devA").len(), 1);

        let _ = std::fs::remove_dir_all(&base);
    }

    #[test]
    fn vault_items_are_immune_to_remote_tombstones_and_flag_updates() {
        let dir = std::env::temp_dir().join(format!("cm-sync-vault-{}", uuid::Uuid::new_v4()));
        std::fs::create_dir_all(&dir).unwrap();
        let pass = "vault-immunity-secret";

        let mut local_vault = mk("v1", "shared secret note", 1000, true);
        local_vault.vault = true;
        let h = compute_dedupe_hash(&local_vault);

        let mut peer_tombs = HashMap::new();
        peer_tombs.insert(h.clone(), 9000);
        let mut peer_flags = HashMap::new();
        peer_flags.insert(
            h,
            SyncFlagState {
                pinned: true,
                favorited: false,
                updated_at: 9000,
            },
        );
        let peer_snap = DeviceSyncSnapshot {
            version: 1,
            device_id: "peer".to_string(),
            updated_at: 9000,
            items: Vec::new(),
            tombstones: peer_tombs,
            flag_updates: peer_flags,
            image_blob_hashes: HashMap::new(),
            config_bundle: None,
        };
        let enc = encrypt_with_passphrase(
            SYNC_MAGIC,
            &serde_json::to_vec(&peer_snap).unwrap(),
            pass,
            10_000,
        )
        .unwrap();
        std::fs::write(dir.join(device_snapshot_filename("peer")), enc).unwrap();

        let cfg = SyncCycleConfig {
            sync_dir: &dir,
            device_id: "local",
            scope: "all-text",
            passphrase: pass,
            iterations: 10_000,
            now_ms: 9500,
            last_written_fingerprint: None,
            sync_favorite_images: false,
            max_sync_image_kb: 1024,
            images: None,
            sync_config: false,
            local_config_bundle: None,
        };
        let out =
            run_folder_sync_cycle(&cfg, &[local_vault], &HashMap::new(), &HashMap::new()).unwrap();
        assert_eq!(out.merged_history.len(), 1);
        assert!(out.merged_history[0].vault);
        assert!(out.merged_history[0].favorited);
        assert!(!out.merged_history[0].pinned);

        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn remote_sync_state_fingerprint_detects_new_device_and_blob() {
        let dir = std::env::temp_dir().join(format!("cm-sync-fp-{}", uuid::Uuid::new_v4()));
        let blobs = dir.join("blobs");
        std::fs::create_dir_all(&blobs).unwrap();

        let p1 = dir.join(device_snapshot_filename("peerA"));
        std::fs::write(&p1, b"snapshot-a").unwrap();
        let fp1 = remote_sync_state_fingerprint(&dir, "local");

        // Adding a second remote device snapshot (even with smaller content/mtime) changes sig.
        let p2 = dir.join(device_snapshot_filename("peerB"));
        std::fs::write(&p2, b"b").unwrap();
        let fp2 = remote_sync_state_fingerprint(&dir, "local");
        assert_ne!(fp1, fp2);

        // Own snapshot is ignored.
        std::fs::write(dir.join(device_snapshot_filename("local")), b"self").unwrap();
        assert_eq!(remote_sync_state_fingerprint(&dir, "local"), fp2);

        // Late-arriving encrypted image blob changes sig.
        std::fs::write(blobs.join("abcd.cmblob"), b"blobdata").unwrap();
        let fp3 = remote_sync_state_fingerprint(&dir, "local");
        assert_ne!(fp2, fp3);

        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn config_bundle_syncs_via_lww_when_enabled() {
        let dir = std::env::temp_dir().join(format!("cm-sync-cfg-{}", uuid::Uuid::new_v4()));
        let pass = "config-sync-secret";

        let bundle_a = SyncedConfigBundle {
            updated_at: 5000,
            app_paste_rules: vec![crate::models::AppPasteRule {
                id: "ap1".to_string(),
                app_pattern: "mintty".to_string(),
                paste_method: "shift-insert".to_string(),
                enabled: true,
            }],
            ..SyncedConfigBundle::default()
        };
        let cfg_a = SyncCycleConfig {
            sync_dir: &dir,
            device_id: "devA",
            scope: "favorites-and-templates",
            passphrase: pass,
            iterations: 10_000,
            now_ms: 5000,
            last_written_fingerprint: None,
            sync_favorite_images: false,
            max_sync_image_kb: 1024,
            images: None,
            sync_config: true,
            local_config_bundle: Some(&bundle_a),
        };
        run_folder_sync_cycle(&cfg_a, &[], &HashMap::new(), &HashMap::new()).unwrap();

        let older_b = SyncedConfigBundle {
            updated_at: 2000,
            ..SyncedConfigBundle::default()
        };
        let cfg_b = SyncCycleConfig {
            device_id: "devB",
            now_ms: 6000,
            local_config_bundle: Some(&older_b),
            ..cfg_a
        };
        let out_b = run_folder_sync_cycle(&cfg_b, &[], &HashMap::new(), &HashMap::new()).unwrap();
        assert!(out_b.config_updated_from_remote);
        assert_eq!(
            out_b.merged_config_bundle.unwrap().app_paste_rules[0].app_pattern,
            "mintty"
        );

        let _ = std::fs::remove_dir_all(&dir);
    }
}
