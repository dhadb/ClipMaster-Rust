use crate::win32::dpapi::{dpapi_protect, dpapi_unprotect};
use aes_gcm::aead::{Aead, KeyInit};
use aes_gcm::{Aes256Gcm, Nonce};
use base64::engine::general_purpose::STANDARD as BASE64;
use base64::Engine;
use rand::RngCore;
use std::fs;
use std::path::Path;
use zeroize::Zeroizing;

pub const RUST_MAGIC: &[u8; 5] = b"CMRS1";
pub use crate::storage::vault_crypto::{VaultCipher, VAULT_MAGIC};
pub const LEGACY_IMAGE_MAGIC: &[u8; 6] = b"CMENC1";
pub const CHROMIUM_V10_PREFIX: &[u8; 3] = b"v10";
pub const DPAPI_KEY_PREFIX: &[u8; 5] = b"DPAPI";

#[derive(Clone)]
pub struct AppCipher {
    key: Zeroizing<[u8; 32]>,
    pub dpapi_protected: bool,
}

impl AppCipher {
    /// Load or generate a 32-byte AES-256 master key protected by Windows DPAPI
    /// inside ClipMaster Rust's isolated data directory (`master.key`).
    pub fn load_or_create(key_path: &Path) -> Result<Self, String> {
        if key_path.exists() {
            let raw = fs::read(key_path).map_err(|e| format!("Failed to read master.key: {e}"))?;
            let unprotected = dpapi_unprotect(&raw)?;
            if unprotected.len() != 32 {
                return Err(format!(
                    "Invalid master key length: expected 32, got {}",
                    unprotected.len()
                ));
            }
            let mut key = [0u8; 32];
            key.copy_from_slice(&unprotected);
            return Ok(Self {
                key: Zeroizing::new(key),
                dpapi_protected: cfg!(windows),
            });
        }

        let mut key = [0u8; 32];
        rand::thread_rng().fill_bytes(&mut key);
        let protected = dpapi_protect(&key)?;
        if let Some(parent) = key_path.parent() {
            fs::create_dir_all(parent).map_err(|e| format!("Failed to create key dir: {e}"))?;
        }
        let tmp = key_path.with_extension("key.tmp");
        fs::write(&tmp, &protected).map_err(|e| format!("Failed to write master.key.tmp: {e}"))?;
        fs::rename(&tmp, key_path).map_err(|e| format!("Failed to commit master.key: {e}"))?;
        Ok(Self {
            key: Zeroizing::new(key),
            dpapi_protected: cfg!(windows),
        })
    }

    #[cfg(test)]
    pub fn from_raw_key(key: [u8; 32]) -> Self {
        Self {
            key: Zeroizing::new(key),
            dpapi_protected: true,
        }
    }

    pub fn encrypt(&self, plaintext: &[u8]) -> Result<Vec<u8>, String> {
        let cipher = Aes256Gcm::new_from_slice(&self.key[..])
            .map_err(|_| "AES-256-GCM encryption failed".to_string())?;
        let mut nonce_bytes = [0u8; 12];
        rand::thread_rng().fill_bytes(&mut nonce_bytes);
        let nonce = Nonce::from(nonce_bytes);
        let ciphertext = cipher
            .encrypt(&nonce, plaintext)
            .map_err(|_| "AES-256-GCM encryption failed".to_string())?;

        let mut out = Vec::with_capacity(RUST_MAGIC.len() + 12 + ciphertext.len());
        out.extend_from_slice(RUST_MAGIC);
        out.extend_from_slice(&nonce_bytes);
        out.extend_from_slice(&ciphertext);
        Ok(out)
    }

    pub fn decrypt(&self, blob: &[u8]) -> Result<Vec<u8>, String> {
        if blob.len() < RUST_MAGIC.len() + 12 + 16 || &blob[..RUST_MAGIC.len()] != RUST_MAGIC {
            return Err("Invalid CMRS1 ciphertext header".to_string());
        }
        let mut nonce_bytes = [0u8; 12];
        nonce_bytes.copy_from_slice(&blob[RUST_MAGIC.len()..RUST_MAGIC.len() + 12]);
        let nonce = Nonce::from(nonce_bytes);
        let ciphertext = &blob[RUST_MAGIC.len() + 12..];
        let cipher = Aes256Gcm::new_from_slice(&self.key[..])
            .map_err(|_| "AES-256-GCM decryption failed".to_string())?;
        cipher
            .decrypt(&nonce, ciphertext)
            .map_err(|_| "AES-256-GCM decryption failed".to_string())
    }

    pub fn encrypt_string(&self, text: &str) -> Result<Vec<u8>, String> {
        self.encrypt(text.as_bytes())
    }

    pub fn decrypt_string(&self, blob: &[u8]) -> Result<String, String> {
        let bytes = self.decrypt(blob)?;
        String::from_utf8(bytes).map_err(|e| format!("Invalid UTF-8 in decrypted string: {e}"))
    }
}

/// Strictly read-only decryptor for legacy Electron `safeStorage` (Chromium OSCrypt `v10`) data.
pub struct LegacyElectronCrypto {
    aes_key: Option<Zeroizing<[u8; 32]>>,
}

impl LegacyElectronCrypto {
    /// Load `os_crypt.encrypted_key` strictly read-only from `<legacy_dir>/Local State`.
    pub fn load_read_only(legacy_dir: &Path) -> Result<Self, String> {
        let local_state_path = legacy_dir.join("Local State");
        if !local_state_path.exists() {
            return Ok(Self { aes_key: None });
        }
        let content = std::fs::File::open(&local_state_path)
            .and_then(|mut f| {
                let mut s = String::new();
                std::io::Read::read_to_string(&mut f, &mut s)?;
                Ok(s)
            })
            .map_err(|e| format!("Failed to read legacy Local State: {e}"))?;

        let json: serde_json::Value = serde_json::from_str(&content)
            .map_err(|e| format!("Failed to parse legacy Local State JSON: {e}"))?;
        let Some(enc_key_b64) = json
            .get("os_crypt")
            .and_then(|v| v.get("encrypted_key"))
            .and_then(|v| v.as_str())
        else {
            return Ok(Self { aes_key: None });
        };

        let raw = BASE64
            .decode(enc_key_b64.trim())
            .map_err(|e| format!("Invalid base64 in legacy encrypted_key: {e}"))?;
        if raw.len() <= DPAPI_KEY_PREFIX.len() || &raw[..DPAPI_KEY_PREFIX.len()] != DPAPI_KEY_PREFIX
        {
            return Err("Legacy encrypted_key does not start with DPAPI prefix".to_string());
        }
        let unwrapped = dpapi_unprotect(&raw[DPAPI_KEY_PREFIX.len()..])?;
        if unwrapped.len() != 32 {
            return Err(format!(
                "Unexpected legacy AES key length: {}",
                unwrapped.len()
            ));
        }
        let mut key = [0u8; 32];
        key.copy_from_slice(&unwrapped);
        Ok(Self {
            aes_key: Some(Zeroizing::new(key)),
        })
    }

    #[cfg(test)]
    pub fn from_test_key(key: [u8; 32]) -> Self {
        Self {
            aes_key: Some(Zeroizing::new(key)),
        }
    }

    /// Decrypt an Electron `safeStorage.encryptString(...)` buffer:
    /// - If starts with `v10` (3 bytes): AES-256-GCM with 12-byte nonce + ciphertext+tag
    /// - Otherwise: fallback to raw Windows DPAPI `CryptUnprotectData`
    pub fn decrypt_safe_storage_bytes(&self, payload: &[u8]) -> Result<String, String> {
        if payload.len() > 3 + 12 + 16 && &payload[..3] == CHROMIUM_V10_PREFIX {
            let key = self
                .aes_key
                .as_ref()
                .ok_or_else(|| "Legacy Local State AES key is missing".to_string())?;
            let mut nonce_bytes = [0u8; 12];
            nonce_bytes.copy_from_slice(&payload[3..15]);
            let nonce = Nonce::from(nonce_bytes);
            let ciphertext = &payload[15..];
            let cipher = Aes256Gcm::new_from_slice(&key[..])
                .map_err(|_| "Legacy v10 AES-256-GCM decryption failed".to_string())?;
            let plaintext = cipher
                .decrypt(&nonce, ciphertext)
                .map_err(|_| "Legacy v10 AES-256-GCM decryption failed".to_string())?;
            return String::from_utf8(plaintext)
                .map_err(|e| format!("Legacy decrypted payload is not valid UTF-8: {e}"));
        }

        // Older Electron/Chromium fallback: raw DPAPI blob
        let plaintext = dpapi_unprotect(payload)?;
        String::from_utf8(plaintext.to_vec())
            .map_err(|e| format!("Legacy DPAPI payload is not valid UTF-8: {e}"))
    }

    /// Decrypt a legacy `CMENC1`-prefixed image file (or return raw bytes if plaintext image).
    pub fn decrypt_legacy_image_bytes(&self, raw: &[u8]) -> Result<Vec<u8>, String> {
        if raw.len() >= LEGACY_IMAGE_MAGIC.len()
            && &raw[..LEGACY_IMAGE_MAGIC.len()] == LEGACY_IMAGE_MAGIC
        {
            let b64_str = self.decrypt_safe_storage_bytes(&raw[LEGACY_IMAGE_MAGIC.len()..])?;
            return BASE64
                .decode(b64_str.trim())
                .map_err(|e| format!("Legacy decrypted image base64 invalid: {e}"));
        }
        Ok(raw.to_vec())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn app_cipher_encrypt_decrypt_roundtrip() {
        let cipher = AppCipher::from_raw_key([0x42u8; 32]);
        let msg = "Hello ClipMaster Rust 剪贴板加密测试!";
        let enc = cipher.encrypt_string(msg).expect("encrypt");
        assert_eq!(&enc[..5], RUST_MAGIC);
        let dec = cipher.decrypt_string(&enc).expect("decrypt");
        assert_eq!(dec, msg);
    }

    #[test]
    fn legacy_v10_and_cmenc1_decryption_matches_electron_format() {
        let key = [0x11u8; 32];
        let aes = Aes256Gcm::new_from_slice(&key[..]).unwrap();
        let nonce_bytes = [0x22u8; 12];
        let nonce = Nonce::from(nonce_bytes);

        // Simulate Electron safeStorage.encryptString(json)
        let sample_json = r#"{"schemaVersion":2,"history":[{"content":"hello"}]}"#;
        let ct = aes.encrypt(&nonce, sample_json.as_bytes()).unwrap();
        let mut v10_blob = Vec::new();
        v10_blob.extend_from_slice(b"v10");
        v10_blob.extend_from_slice(&nonce_bytes);
        v10_blob.extend_from_slice(&ct);

        let legacy = LegacyElectronCrypto::from_test_key(key);
        let decrypted = legacy.decrypt_safe_storage_bytes(&v10_blob).unwrap();
        assert_eq!(decrypted, sample_json);

        // Simulate CMENC1 + v10(base64(png))
        let fake_png = b"\x89PNG\r\n\x1a\nFAKEIMAGEBYTES";
        let b64 = BASE64.encode(fake_png);
        let img_ct = aes.encrypt(&nonce, b64.as_bytes()).unwrap();
        let mut cmenc_blob = Vec::new();
        cmenc_blob.extend_from_slice(b"CMENC1");
        cmenc_blob.extend_from_slice(b"v10");
        cmenc_blob.extend_from_slice(&nonce_bytes);
        cmenc_blob.extend_from_slice(&img_ct);

        let decoded_png = legacy.decrypt_legacy_image_bytes(&cmenc_blob).unwrap();
        assert_eq!(decoded_png.as_slice(), fake_png);
    }
}
