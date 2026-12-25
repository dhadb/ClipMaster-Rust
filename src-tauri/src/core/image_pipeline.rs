use crate::models::{
    ImageCacheCleanupResult, ImageInfoPayload, ImageMaskRegion, MAX_IMAGE_BYTES, MAX_IMAGE_EDGE,
    MAX_IMAGE_PIXELS, MAX_THUMBNAIL_BYTES, THUMBNAIL_EDGE,
};
use crate::storage::crypto::AppCipher;
use crate::storage::vault_crypto::{VaultCipher, VAULT_MAGIC};
use base64::engine::general_purpose::STANDARD as BASE64;
use base64::Engine;
use image::imageops::FilterType;
use image::{GenericImageView, ImageFormat};
use parking_lot::Mutex;
use sha2::{Digest, Sha256};
use std::collections::{HashMap, HashSet};
use std::io::Cursor;
use std::path::{Path, PathBuf};
use std::sync::Arc;
use std::time::{Duration, Instant};

#[derive(Debug, Clone)]
pub struct SavedImage {
    pub path: String,
    pub hash: String,
}

#[derive(Clone)]
pub struct ImagePipeline {
    images_dir: PathBuf,
    cipher: AppCipher,
    pending_deletes: Arc<Mutex<HashMap<String, Instant>>>,
    // Cache of encoded thumbnail data URLs keyed by the (content-addressed) thumb
    // path, so list re-renders skip decrypt + decode + resize + JPEG + base64.
    thumb_data_urls: Arc<Mutex<HashMap<String, String>>>,
}

impl ImagePipeline {
    pub fn new(images_dir: PathBuf, cipher: AppCipher) -> Result<Self, String> {
        std::fs::create_dir_all(&images_dir)
            .map_err(|e| format!("Failed to create images directory: {e}"))?;
        Ok(Self {
            images_dir,
            cipher,
            pending_deletes: Arc::new(Mutex::new(HashMap::new())),
            thumb_data_urls: Arc::new(Mutex::new(HashMap::new())),
        })
    }

    /// Cheap check so the 3s housekeeping timer can skip rebuilding the active
    /// image set when nothing is queued for deletion.
    pub fn has_pending_deletes(&self) -> bool {
        !self.pending_deletes.lock().is_empty()
    }

    pub fn images_dir(&self) -> &Path {
        &self.images_dir
    }

    pub fn resolve_safe_path(&self, image_path: &str) -> Option<PathBuf> {
        let candidate = PathBuf::from(image_path);
        let canonical_root =
            std::fs::canonicalize(&self.images_dir).unwrap_or_else(|_| self.images_dir.clone());
        let resolved = if candidate.exists() {
            std::fs::canonicalize(&candidate).ok()?
        } else {
            let file_name = candidate.file_name()?;
            canonical_root.join(file_name)
        };
        if resolved.starts_with(&canonical_root) {
            Some(resolved)
        } else {
            None
        }
    }

    fn thumbnail_path(image_path: &Path) -> PathBuf {
        let stem = image_path
            .file_stem()
            .and_then(|s| s.to_str())
            .unwrap_or("img");
        image_path
            .parent()
            .unwrap_or_else(|| Path::new("."))
            .join(format!("{stem}.thumb.jpg"))
    }

    fn write_encrypted_file(&self, path: &Path, plain_bytes: &[u8]) -> Result<(), String> {
        let enc = self.cipher.encrypt(plain_bytes)?;
        let tmp = path.with_extension(format!("tmp.{}", uuid::Uuid::new_v4().simple()));
        std::fs::write(&tmp, &enc).map_err(|e| format!("Failed to write image tmp: {e}"))?;
        if let Err(e) = std::fs::rename(&tmp, path) {
            let _ = std::fs::remove_file(&tmp);
            return Err(format!("Failed to commit image file: {e}"));
        }
        Ok(())
    }

    fn write_vault_encrypted_file(
        &self,
        path: &Path,
        plain_bytes: &[u8],
        vault_cipher: &VaultCipher,
    ) -> Result<(), String> {
        let enc = vault_cipher.encrypt(plain_bytes)?;
        let tmp = path.with_extension(format!("tmp.{}", uuid::Uuid::new_v4().simple()));
        std::fs::write(&tmp, &enc).map_err(|e| format!("Failed to write vault image tmp: {e}"))?;
        if let Err(e) = std::fs::rename(&tmp, path) {
            let _ = std::fs::remove_file(&tmp);
            return Err(format!("Failed to commit vault image file: {e}"));
        }
        Ok(())
    }

    pub fn clear_thumb_cache(&self) {
        self.thumb_data_urls.lock().clear();
    }

    pub fn read_image_bytes(&self, image_path: &str) -> Option<Vec<u8>> {
        self.read_image_bytes_for_vault(image_path, None)
    }

    pub fn read_image_bytes_for_vault(
        &self,
        image_path: &str,
        vault_cipher: Option<&VaultCipher>,
    ) -> Option<Vec<u8>> {
        let resolved = self.resolve_safe_path(image_path)?;
        let raw = std::fs::read(&resolved).ok()?;
        if raw.len() >= VAULT_MAGIC.len() && &raw[..VAULT_MAGIC.len()] == VAULT_MAGIC {
            vault_cipher?.decrypt(&raw).ok()
        } else if raw.len() >= 5 && &raw[..5] == b"CMRS1" {
            self.cipher.decrypt(&raw).ok()
        } else {
            Some(raw)
        }
    }

    /// Re-encrypt an image when moving into or out of Vault. When `isolated_copy`
    /// is true (e.g. another entry shares the same content-addressed file), writes
    /// a dedicated copy so neither entry loses access or breaks `CMVT1` isolation.
    pub fn reencrypt_image_between_vault_isolated(
        &self,
        image_path: &str,
        to_vault: bool,
        vault_cipher: &VaultCipher,
        isolated_copy: bool,
    ) -> Result<String, String> {
        let resolved = self
            .resolve_safe_path(image_path)
            .ok_or_else(|| "Invalid image path".to_string())?;
        if !resolved.exists() {
            return Ok(image_path.to_string());
        }
        let plain = self
            .read_image_bytes_for_vault(image_path, Some(vault_cipher))
            .ok_or_else(|| "Failed to decrypt image for vault re-encryption".to_string())?;
        let target = if isolated_copy {
            let fname = if to_vault {
                format!("vault-{}.png", uuid::Uuid::new_v4().simple())
            } else {
                let mut h = Sha256::new();
                h.update(&plain);
                format!("{}.png", &format!("{:x}", h.finalize())[..20])
            };
            self.images_dir.join(fname)
        } else {
            resolved.clone()
        };
        if to_vault {
            self.write_vault_encrypted_file(&target, &plain, vault_cipher)?;
        } else {
            self.write_encrypted_file(&target, &plain)?;
        }
        if !isolated_copy {
            let thumb = Self::thumbnail_path(&resolved);
            let _ = std::fs::remove_file(&thumb);
            self.thumb_data_urls
                .lock()
                .remove(&thumb.to_string_lossy().into_owned());
        }
        Ok(target.to_string_lossy().into_owned())
    }

    pub fn reencrypt_image_between_vault(
        &self,
        image_path: &str,
        to_vault: bool,
        vault_cipher: &VaultCipher,
    ) -> Result<(), String> {
        let _ =
            self.reencrypt_image_between_vault_isolated(image_path, to_vault, vault_cipher, false)?;
        Ok(())
    }

    fn ensure_thumbnail_with_vault(
        &self,
        image_path: &Path,
        vault_cipher: Option<&VaultCipher>,
    ) -> Option<(PathBuf, bool)> {
        let thumb_path = Self::thumbnail_path(image_path);
        if thumb_path.exists() {
            let is_vault = std::fs::read(&thumb_path).ok().is_some_and(|b| {
                b.len() >= VAULT_MAGIC.len() && &b[..VAULT_MAGIC.len()] == VAULT_MAGIC
            });
            return Some((thumb_path, is_vault));
        }
        let main_is_vault = std::fs::read(image_path).ok().is_some_and(|b| {
            b.len() >= VAULT_MAGIC.len() && &b[..VAULT_MAGIC.len()] == VAULT_MAGIC
        });
        let plain = self.read_image_bytes_for_vault(&image_path.to_string_lossy(), vault_cipher)?;
        let img = image::load_from_memory(&plain).ok()?;
        let (w, h) = img.dimensions();
        if w == 0 || h == 0 {
            return None;
        }
        let max_side = w.max(h);
        let resized = if max_side > THUMBNAIL_EDGE {
            let scale = THUMBNAIL_EDGE as f64 / max_side as f64;
            let nw = ((w as f64 * scale).round() as u32).max(1);
            let nh = ((h as f64 * scale).round() as u32).max(1);
            img.resize(nw, nh, FilterType::Triangle)
        } else {
            img
        };
        let mut jpeg_buf = Vec::new();
        let rgb = resized.to_rgb8();
        let mut encoder = image::codecs::jpeg::JpegEncoder::new_with_quality(&mut jpeg_buf, 78);
        encoder.encode_image(&rgb).ok()?;
        if jpeg_buf.len() > MAX_THUMBNAIL_BYTES {
            return None;
        }
        if main_is_vault {
            let vc = vault_cipher?;
            let _ = self.write_vault_encrypted_file(&thumb_path, &jpeg_buf, vc);
        } else {
            let _ = self.write_encrypted_file(&thumb_path, &jpeg_buf);
        }
        Some((thumb_path, main_is_vault))
    }

    fn ensure_thumbnail(&self, image_path: &Path) -> Option<PathBuf> {
        self.ensure_thumbnail_with_vault(image_path, None)
            .map(|(p, _)| p)
    }

    /// Encode and encrypt a Vault image directly with `VaultCipher` under a dedicated
    /// `vault-<uuid>.png` path (never writing `CMRS1` to disk or colliding with public images).
    pub fn write_vault_image_bytes(
        &self,
        raw_bytes: &[u8],
        vault_cipher: &VaultCipher,
    ) -> Result<SavedImage, String> {
        let mut img =
            image::load_from_memory(raw_bytes).map_err(|e| format!("Invalid image data: {e}"))?;
        let (w, h) = img.dimensions();
        if w == 0 || h == 0 {
            return Err("Empty image dimensions".to_string());
        }
        let pixels = (w as u64) * (h as u64);
        let mut scale = 1.0f64;
        if w.max(h) > MAX_IMAGE_EDGE {
            scale = scale.min(MAX_IMAGE_EDGE as f64 / w.max(h) as f64);
        }
        if pixels > MAX_IMAGE_PIXELS {
            scale = scale.min((MAX_IMAGE_PIXELS as f64 / pixels as f64).sqrt());
        }
        if scale < 1.0 {
            let nw = ((w as f64 * scale).round() as u32).max(1);
            let nh = ((h as f64 * scale).round() as u32).max(1);
            img = img.resize(nw, nh, FilterType::Triangle);
        }
        let mut png_bytes = Vec::new();
        img.write_to(&mut Cursor::new(&mut png_bytes), ImageFormat::Png)
            .map_err(|e| format!("PNG encode failed: {e}"))?;
        let hash = {
            let mut hasher = Sha256::new();
            hasher.update(&png_bytes);
            format!("{:x}", hasher.finalize())[..16].to_string()
        };
        std::fs::create_dir_all(&self.images_dir)
            .map_err(|e| format!("Failed to create images dir: {e}"))?;
        let dest = self
            .images_dir
            .join(format!("vault-{}.png", uuid::Uuid::new_v4().simple()));
        self.write_vault_encrypted_file(&dest, &png_bytes, vault_cipher)?;
        Ok(SavedImage {
            path: dest.to_string_lossy().into_owned(),
            hash,
        })
    }

    /// Constrain, hash, encrypt, and persist PNG bytes into ClipMaster Rust's isolated `images/` dir.
    pub fn import_raw_image_bytes(&self, raw_bytes: &[u8]) -> Result<SavedImage, String> {
        let mut img =
            image::load_from_memory(raw_bytes).map_err(|e| format!("Invalid image data: {e}"))?;
        let (w, h) = img.dimensions();
        if w == 0 || h == 0 {
            return Err("Empty image dimensions".to_string());
        }

        // Constrain max edge and pixel count
        let pixels = (w as u64) * (h as u64);
        let mut scale = 1.0f64;
        if w.max(h) > MAX_IMAGE_EDGE {
            scale = scale.min(MAX_IMAGE_EDGE as f64 / w.max(h) as f64);
        }
        if pixels > MAX_IMAGE_PIXELS {
            scale = scale.min((MAX_IMAGE_PIXELS as f64 / pixels as f64).sqrt());
        }
        if scale < 1.0 {
            let nw = ((w as f64 * scale).round() as u32).max(1);
            let nh = ((h as f64 * scale).round() as u32).max(1);
            img = img.resize(nw, nh, FilterType::Triangle);
        }

        let mut png_bytes = Vec::new();
        img.write_to(&mut Cursor::new(&mut png_bytes), ImageFormat::Png)
            .map_err(|e| format!("PNG encode failed: {e}"))?;

        for _ in 0..3 {
            if png_bytes.len() <= MAX_IMAGE_BYTES {
                break;
            }
            let (cw, ch) = img.dimensions();
            img = img.resize(
                ((cw as f64 * 0.72).round() as u32).max(1),
                ((ch as f64 * 0.72).round() as u32).max(1),
                FilterType::Triangle,
            );
            png_bytes.clear();
            img.write_to(&mut Cursor::new(&mut png_bytes), ImageFormat::Png)
                .map_err(|e| format!("PNG resize encode failed: {e}"))?;
        }
        if png_bytes.len() > MAX_IMAGE_BYTES {
            return Err("Image exceeds maximum byte limit".to_string());
        }

        let mut hasher = Sha256::new();
        hasher.update(&png_bytes);
        let hash = format!("{:x}", hasher.finalize())[..24].to_string();

        let target = self.images_dir.join(format!("{hash}.png"));
        if !target.exists() {
            self.write_encrypted_file(&target, &png_bytes)?;
        }
        let _ = self.ensure_thumbnail(&target);
        Ok(SavedImage {
            path: target.to_string_lossy().into_owned(),
            hash,
        })
    }

    pub fn get_data_url(&self, image_path: &str, size: &str) -> Option<String> {
        self.get_data_url_for_vault(image_path, size, None)
    }

    pub fn get_data_url_for_vault(
        &self,
        image_path: &str,
        size: &str,
        vault_cipher: Option<&VaultCipher>,
    ) -> Option<String> {
        let resolved = self.resolve_safe_path(image_path)?;
        if !resolved.exists() {
            return None;
        }
        if size == "thumb" {
            let (thumb, is_vault) = self.ensure_thumbnail_with_vault(&resolved, vault_cipher)?;
            let key = thumb.to_string_lossy().into_owned();
            // Never serve or persist Vault thumbnails in the shared RAM cache.
            if !is_vault {
                if let Some(cached) = self.thumb_data_urls.lock().get(&key).cloned() {
                    return Some(cached);
                }
            }
            let bytes = self.read_image_bytes_for_vault(&key, vault_cipher)?;
            if bytes.len() > MAX_THUMBNAIL_BYTES {
                return None;
            }
            let url = format!("data:image/jpeg;base64,{}", BASE64.encode(&bytes));
            if !is_vault {
                let mut cache = self.thumb_data_urls.lock();
                if cache.len() >= 64 {
                    let drop_n = (cache.len() / 4).max(1);
                    let stale: Vec<String> = cache.keys().take(drop_n).cloned().collect();
                    for k in stale {
                        cache.remove(&k);
                    }
                }
                cache.insert(key, url.clone());
            }
            return Some(url);
        }
        let bytes = self.read_image_bytes_for_vault(&resolved.to_string_lossy(), vault_cipher)?;
        if bytes.len() > MAX_IMAGE_BYTES {
            return None;
        }
        let mime = if resolved
            .extension()
            .and_then(|e| e.to_str())
            .map(|e| e.eq_ignore_ascii_case("jpg"))
            .unwrap_or(false)
        {
            "image/jpeg"
        } else {
            "image/png"
        };
        Some(format!("data:{mime};base64,{}", BASE64.encode(&bytes)))
    }

    pub fn get_image_info(&self, image_path: &str) -> Option<ImageInfoPayload> {
        self.get_image_info_for_vault(image_path, None)
    }

    pub fn get_image_info_for_vault(
        &self,
        image_path: &str,
        vault_cipher: Option<&VaultCipher>,
    ) -> Option<ImageInfoPayload> {
        let resolved = self.resolve_safe_path(image_path)?;
        let meta = std::fs::metadata(&resolved).ok()?;
        let bytes = self.read_image_bytes_for_vault(&resolved.to_string_lossy(), vault_cipher)?;
        let img = image::load_from_memory(&bytes).ok()?;
        let (width, height) = img.dimensions();
        Some(ImageInfoPayload {
            bytes: meta.len(),
            width,
            height,
        })
    }

    pub fn schedule_delete(&self, image_path: Option<&str>, delay_ms: u64) {
        let Some(p) = image_path else {
            return;
        };
        if delay_ms == 0 {
            self.delete_now(p);
            return;
        }
        let deadline = Instant::now() + Duration::from_millis(delay_ms);
        self.pending_deletes.lock().insert(p.to_string(), deadline);
    }

    pub fn cancel_delete(&self, image_path: Option<&str>) {
        if let Some(p) = image_path {
            self.pending_deletes.lock().remove(p);
        }
    }

    pub fn flush_expired_deletes(&self, active_paths: &HashSet<String>) {
        let now = Instant::now();
        let expired: Vec<String> = {
            let mut guard = self.pending_deletes.lock();
            let keys: Vec<String> = guard
                .iter()
                .filter(|(_, &deadline)| now >= deadline)
                .map(|(k, _)| k.clone())
                .collect();
            for k in &keys {
                guard.remove(k);
            }
            keys
        };
        for path in expired {
            if !active_paths.contains(&path) {
                self.delete_now(&path);
            }
        }
    }

    pub fn delete_now(&self, image_path: &str) {
        let Some(resolved) = self.resolve_safe_path(image_path) else {
            return;
        };
        let _ = std::fs::remove_file(&resolved);
        let thumb = Self::thumbnail_path(&resolved);
        let _ = std::fs::remove_file(&thumb);
        // Drop the cached data URL so a later render can't serve a stale entry.
        self.thumb_data_urls
            .lock()
            .remove(&thumb.to_string_lossy().into_owned());
    }

    pub fn cleanup_unused(&self, active_paths: &HashSet<String>) -> ImageCacheCleanupResult {
        let mut used = HashSet::new();
        for p in active_paths {
            if let Some(resolved) = self.resolve_safe_path(p) {
                used.insert(resolved.clone());
                used.insert(Self::thumbnail_path(&resolved));
            }
        }
        let mut deleted = 0usize;
        let mut bytes = 0u64;
        if let Ok(entries) = std::fs::read_dir(&self.images_dir) {
            for entry in entries.flatten() {
                let path = entry.path();
                if !path.is_file() {
                    continue;
                }
                let canonical = std::fs::canonicalize(&path).unwrap_or(path.clone());
                if used.contains(&canonical) {
                    continue;
                }
                if let Ok(meta) = std::fs::metadata(&path) {
                    bytes += meta.len();
                }
                if std::fs::remove_file(&path).is_ok() {
                    deleted += 1;
                }
            }
        }
        ImageCacheCleanupResult { deleted, bytes }
    }

    pub fn stats(&self) -> (usize, u64) {
        let mut count = 0usize;
        let mut bytes = 0u64;
        if let Ok(entries) = std::fs::read_dir(&self.images_dir) {
            for entry in entries.flatten() {
                let path = entry.path();
                if path.is_file() {
                    if let Ok(meta) = entry.metadata() {
                        bytes += meta.len();
                    }
                    let name = entry.file_name().to_string_lossy().to_lowercase();
                    if name.ends_with(".png") {
                        count += 1;
                    }
                }
            }
        }
        (count, bytes)
    }
}

/// Apply mosaic, box-blur, or solid dark masking regions to a PNG image without
/// mutating any cached file on disk. Out-of-bounds rectangles are clamped cleanly.
pub fn apply_image_masks(png_bytes: &[u8], regions: &[ImageMaskRegion]) -> Result<Vec<u8>, String> {
    let mut img = image::load_from_memory(png_bytes)
        .map_err(|e| format!("Failed to decode image for redaction: {e}"))?
        .to_rgba8();
    let (img_w, img_h) = img.dimensions();
    if img_w == 0 || img_h == 0 || regions.is_empty() {
        let mut out = Vec::new();
        image::DynamicImage::ImageRgba8(img)
            .write_to(&mut Cursor::new(&mut out), ImageFormat::Png)
            .map_err(|e| format!("Failed to encode image: {e}"))?;
        return Ok(out);
    }

    for region in regions {
        let x0 = region.x.min(img_w);
        let y0 = region.y.min(img_h);
        let x1 = region.x.saturating_add(region.width).min(img_w);
        let y1 = region.y.saturating_add(region.height).min(img_h);
        let rw = x1.saturating_sub(x0);
        let rh = y1.saturating_sub(y0);
        if rw == 0 || rh == 0 {
            continue;
        }

        match region.style.as_str() {
            "solid" => {
                let fill = image::Rgba([18u8, 20u8, 26u8, 255u8]);
                for y in y0..y1 {
                    for x in x0..x1 {
                        img.put_pixel(x, y, fill);
                    }
                }
            }
            "blur" => {
                // 2-pass separable box blur over the region (radius 8).
                let radius: usize = 8;
                let w = rw as usize;
                let h = rh as usize;
                let mut src = vec![[0u8; 4]; w * h];
                let mut tmp = vec![[0u8; 4]; w * h];
                for yy in 0..h {
                    for xx in 0..w {
                        src[yy * w + xx] = img.get_pixel(x0 + xx as u32, y0 + yy as u32).0;
                    }
                }
                for _pass in 0..2 {
                    // Horizontal pass
                    for yy in 0..h {
                        for xx in 0..w {
                            let lo = xx.saturating_sub(radius);
                            let hi = (xx + radius).min(w - 1);
                            let mut acc = [0u32; 4];
                            let count = (hi - lo + 1) as u32;
                            for kx in lo..=hi {
                                let p = src[yy * w + kx];
                                acc[0] += p[0] as u32;
                                acc[1] += p[1] as u32;
                                acc[2] += p[2] as u32;
                                acc[3] += p[3] as u32;
                            }
                            tmp[yy * w + xx] = [
                                (acc[0] / count) as u8,
                                (acc[1] / count) as u8,
                                (acc[2] / count) as u8,
                                (acc[3] / count) as u8,
                            ];
                        }
                    }
                    // Vertical pass
                    for yy in 0..h {
                        let lo = yy.saturating_sub(radius);
                        let hi = (yy + radius).min(h - 1);
                        let count = (hi - lo + 1) as u32;
                        for xx in 0..w {
                            let mut acc = [0u32; 4];
                            for ky in lo..=hi {
                                let p = tmp[ky * w + xx];
                                acc[0] += p[0] as u32;
                                acc[1] += p[1] as u32;
                                acc[2] += p[2] as u32;
                                acc[3] += p[3] as u32;
                            }
                            src[yy * w + xx] = [
                                (acc[0] / count) as u8,
                                (acc[1] / count) as u8,
                                (acc[2] / count) as u8,
                                (acc[3] / count) as u8,
                            ];
                        }
                    }
                }
                for yy in 0..h {
                    for xx in 0..w {
                        img.put_pixel(
                            x0 + xx as u32,
                            y0 + yy as u32,
                            image::Rgba(src[yy * w + xx]),
                        );
                    }
                }
            }
            _ => {
                // "mosaic" (default)
                let block = (rw.min(rh) / 6).clamp(8, 20);
                let mut by = y0;
                while by < y1 {
                    let by_end = (by + block).min(y1);
                    let mut bx = x0;
                    while bx < x1 {
                        let bx_end = (bx + block).min(x1);
                        let mut acc = [0u64; 4];
                        let mut count = 0u64;
                        for y in by..by_end {
                            for x in bx..bx_end {
                                let p = img.get_pixel(x, y).0;
                                acc[0] += p[0] as u64;
                                acc[1] += p[1] as u64;
                                acc[2] += p[2] as u64;
                                acc[3] += p[3] as u64;
                                count += 1;
                            }
                        }
                        let denom = count.max(1);
                        let avg = image::Rgba([
                            (acc[0] / denom) as u8,
                            (acc[1] / denom) as u8,
                            (acc[2] / denom) as u8,
                            (acc[3] / denom) as u8,
                        ]);
                        for y in by..by_end {
                            for x in bx..bx_end {
                                img.put_pixel(x, y, avg);
                            }
                        }
                        bx = bx_end;
                    }
                    by = by_end;
                }
            }
        }
    }

    let mut out = Vec::new();
    image::DynamicImage::ImageRgba8(img)
        .write_to(&mut Cursor::new(&mut out), ImageFormat::Png)
        .map_err(|e| format!("Failed to encode redacted PNG: {e}"))?;
    Ok(out)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn synthetic_png() -> Vec<u8> {
        let mut img = image::RgbaImage::new(40, 40);
        for y in 0..40 {
            for x in 0..40 {
                let v = if (x + y) % 2 == 0 { 255u8 } else { 0u8 };
                img.put_pixel(x, y, image::Rgba([v, 100, 200 - v / 2, 255]));
            }
        }
        let mut png = Vec::new();
        image::DynamicImage::ImageRgba8(img)
            .write_to(&mut Cursor::new(&mut png), ImageFormat::Png)
            .unwrap();
        png
    }

    #[test]
    fn masks_inside_region_without_changing_outside_and_clamps_bounds() {
        let orig_bytes = synthetic_png();
        let orig = image::load_from_memory(&orig_bytes).unwrap().to_rgba8();

        // Solid fill + out-of-bounds clamp
        let solid_png = apply_image_masks(
            &orig_bytes,
            &[ImageMaskRegion {
                x: 20,
                y: 20,
                width: 100,
                height: 100,
                style: "solid".to_string(),
            }],
        )
        .unwrap();
        let solid = image::load_from_memory(&solid_png).unwrap().to_rgba8();
        assert_eq!(solid.get_pixel(5, 5), orig.get_pixel(5, 5));
        assert_eq!(solid.get_pixel(30, 30).0, [18, 20, 26, 255]);

        // Mosaic & blur execute without panic and preserve outside pixel
        let multi = apply_image_masks(
            &orig_bytes,
            &[
                ImageMaskRegion {
                    x: 0,
                    y: 0,
                    width: 16,
                    height: 16,
                    style: "mosaic".to_string(),
                },
                ImageMaskRegion {
                    x: 18,
                    y: 0,
                    width: 16,
                    height: 16,
                    style: "blur".to_string(),
                },
            ],
        )
        .unwrap();
        let masked = image::load_from_memory(&multi).unwrap().to_rgba8();
        assert_eq!(masked.get_pixel(5, 35), orig.get_pixel(5, 35));
        assert_ne!(masked.get_pixel(0, 0), orig.get_pixel(0, 0));
        assert_ne!(masked.get_pixel(20, 4), orig.get_pixel(20, 4));
    }
}
