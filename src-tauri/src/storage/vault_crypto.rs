//! Independent cryptographic isolation for Privacy Vault items (`CMVT1`).
//!
//! Vault rows and Vault images are encrypted with a dedicated 32-byte AES-256-GCM
//! data encryption key (DEK) wrapped by the user's PIN via PBKDF2-HMAC-SHA256
//! (300,000 iterations). When locked, `VaultCipher` is dropped and its key bytes
//! are scrubbed by `Zeroizing`.
//!
//! Windows Hello (`UserConsentVerifier`) returns only a boolean verification
//! result, so by default Hello unlocks ONLY the main app gate while Vault stays
//! strictly PIN-locked. An explicit opt-in toggle (`vault_allow_windows_hello`,
//! default `false`) stores a DPAPI-wrapped copy of the Vault DEK for convenience
//! and deletes it immediately when turned off.

use crate::storage::encrypted_backup::pbkdf2_hmac_sha256;
use crate::win32::dpapi::{dpapi_protect, dpapi_unprotect};
use aes_gcm::aead::{Aead, KeyInit};
use aes_gcm::{Aes256Gcm, Nonce};
use base64::engine::general_purpose::STANDARD as B64;
use base64::Engine;
use rand::RngCore;
use zeroize::Zeroizing;

pub const VAULT_MAGIC: &[u8; 5] = b"CMVT1";
pub const VAULT_DEK_PBKDF2_ITERS: u32 = 300_000;
const DPAPI_WRAP_PREFIX: &str = "dpapi1$";

#[derive(Clone)]
pub struct VaultCipher {
    key: Zeroizing<[u8; 32]>,
}

impl VaultCipher {
    pub fn from_dek(key: Zeroizing<[u8; 32]>) -> Self {
        Self { key }
    }

    pub fn dek_bytes(&self) -> &[u8; 32] {
        &self.key
    }

    pub fn encrypt(&self, plaintext: &[u8]) -> Result<Vec<u8>, String> {
        let cipher = Aes256Gcm::new_from_slice(&self.key[..])
            .map_err(|_| "Vault AES-256-GCM encryption failed".to_string())?;
        let mut nonce_bytes = [0u8; 12];
        rand::thread_rng().fill_bytes(&mut nonce_bytes);
        let nonce = Nonce::from(nonce_bytes);
        let ciphertext = cipher
            .encrypt(&nonce, plaintext)
            .map_err(|_| "Vault AES-256-GCM encryption failed".to_string())?;

        let mut out = Vec::with_capacity(VAULT_MAGIC.len() + 12 + ciphertext.len());
        out.extend_from_slice(VAULT_MAGIC);
        out.extend_from_slice(&nonce_bytes);
        out.extend_from_slice(&ciphertext);
        Ok(out)
    }

    pub fn decrypt(&self, blob: &[u8]) -> Result<Vec<u8>, String> {
        if blob.len() < VAULT_MAGIC.len() + 12 + 16 || &blob[..VAULT_MAGIC.len()] != VAULT_MAGIC {
            return Err("Invalid CMVT1 ciphertext header".to_string());
        }
        let mut nonce_bytes = [0u8; 12];
        nonce_bytes.copy_from_slice(&blob[VAULT_MAGIC.len()..VAULT_MAGIC.len() + 12]);
        let nonce = Nonce::from(nonce_bytes);
        let ciphertext = &blob[VAULT_MAGIC.len() + 12..];
        let cipher = Aes256Gcm::new_from_slice(&self.key[..])
            .map_err(|_| "Vault AES-256-GCM decryption failed".to_string())?;
        cipher
            .decrypt(&nonce, ciphertext)
            .map_err(|_| "Vault AES-256-GCM decryption failed".to_string())
    }

    pub fn encrypt_string(&self, text: &str) -> Result<Vec<u8>, String> {
        self.encrypt(text.as_bytes())
    }

    pub fn decrypt_string(&self, blob: &[u8]) -> Result<String, String> {
        let bytes = self.decrypt(blob)?;
        String::from_utf8(bytes).map_err(|e| format!("Invalid UTF-8 in decrypted vault data: {e}"))
    }
}

pub fn generate_vault_dek() -> Zeroizing<[u8; 32]> {
    let mut key = [0u8; 32];
    rand::thread_rng().fill_bytes(&mut key);
    Zeroizing::new(key)
}

/// Format: `v1$pbkdf2$<iters>$<salt_b64>$<nonce_b64>$<ct_b64>`
pub fn wrap_dek_with_pin(dek: &[u8; 32], pin: &str) -> Result<String, String> {
    let trimmed = pin.trim();
    if trimmed.is_empty() {
        return Err("PIN cannot be empty".to_string());
    }
    let mut salt = [0u8; 16];
    let mut nonce_bytes = [0u8; 12];
    let mut rng = rand::thread_rng();
    rng.fill_bytes(&mut salt);
    rng.fill_bytes(&mut nonce_bytes);

    let kek = pbkdf2_hmac_sha256(trimmed.as_bytes(), &salt, VAULT_DEK_PBKDF2_ITERS, 32);
    let cipher = Aes256Gcm::new_from_slice(&kek[..])
        .map_err(|_| "Failed to initialize Vault DEK wrapper".to_string())?;
    let ct = cipher
        .encrypt(&Nonce::from(nonce_bytes), &dek[..])
        .map_err(|_| "Failed to wrap Vault DEK".to_string())?;

    Ok(format!(
        "v1$pbkdf2${VAULT_DEK_PBKDF2_ITERS}${}${}${}",
        B64.encode(salt),
        B64.encode(nonce_bytes),
        B64.encode(ct)
    ))
}

pub fn unwrap_dek_with_pin(wrapped: &str, pin: &str) -> Result<Zeroizing<[u8; 32]>, String> {
    let mut parts = wrapped.split('$');
    let Some("v1") = parts.next() else {
        return Err("Invalid Vault DEK envelope version".to_string());
    };
    let Some("pbkdf2") = parts.next() else {
        return Err("Invalid Vault DEK KDF".to_string());
    };
    let Some(iters_str) = parts.next() else {
        return Err("Missing Vault DEK iteration count".to_string());
    };
    let Some(salt_b64) = parts.next() else {
        return Err("Missing Vault DEK salt".to_string());
    };
    let Some(nonce_b64) = parts.next() else {
        return Err("Missing Vault DEK nonce".to_string());
    };
    let Some(ct_b64) = parts.next() else {
        return Err("Missing Vault DEK ciphertext".to_string());
    };
    if parts.next().is_some() {
        return Err("Unexpected trailing fields in Vault DEK envelope".to_string());
    }
    let iters = iters_str
        .parse::<u32>()
        .map_err(|_| "Invalid Vault DEK iteration count".to_string())?;
    if !(10_000..=2_000_000).contains(&iters) {
        return Err("Vault DEK iteration count out of range".to_string());
    }
    let salt = B64
        .decode(salt_b64)
        .map_err(|_| "Invalid Vault DEK salt".to_string())?;
    let nonce_bytes = B64
        .decode(nonce_b64)
        .map_err(|_| "Invalid Vault DEK nonce".to_string())?;
    let ct = B64
        .decode(ct_b64)
        .map_err(|_| "Invalid Vault DEK ciphertext".to_string())?;
    if salt.len() < 8 || nonce_bytes.len() != 12 {
        return Err("Corrupted Vault DEK parameters".to_string());
    }
    let mut nonce_arr = [0u8; 12];
    nonce_arr.copy_from_slice(&nonce_bytes);
    let kek = pbkdf2_hmac_sha256(pin.trim().as_bytes(), &salt, iters, 32);
    let cipher = Aes256Gcm::new_from_slice(&kek[..])
        .map_err(|_| "Failed to initialize Vault DEK unwrapper".to_string())?;
    let plain = Zeroizing::new(
        cipher
            .decrypt(&Nonce::from(nonce_arr), ct.as_slice())
            .map_err(|_| "Failed to unwrap Vault DEK with PIN".to_string())?,
    );
    if plain.len() != 32 {
        return Err("Invalid unwrapped Vault DEK length".to_string());
    }
    let mut dek = [0u8; 32];
    dek.copy_from_slice(&plain);
    Ok(Zeroizing::new(dek))
}

pub fn wrap_dek_with_dpapi(dek: &[u8; 32]) -> Result<String, String> {
    let protected = dpapi_protect(dek)?;
    Ok(format!("{DPAPI_WRAP_PREFIX}{}", B64.encode(protected)))
}

pub fn unwrap_dek_with_dpapi(wrapped: &str) -> Result<Zeroizing<[u8; 32]>, String> {
    let raw_b64 = wrapped
        .strip_prefix(DPAPI_WRAP_PREFIX)
        .ok_or_else(|| "Invalid DPAPI Vault DEK envelope".to_string())?;
    let protected = B64
        .decode(raw_b64)
        .map_err(|_| "Invalid DPAPI Vault DEK base64".to_string())?;
    let plain = dpapi_unprotect(&protected)?;
    if plain.len() != 32 {
        return Err("Invalid DPAPI Vault DEK length".to_string());
    }
    let mut dek = [0u8; 32];
    dek.copy_from_slice(&plain);
    Ok(Zeroizing::new(dek))
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::storage::crypto::AppCipher;

    #[test]
    fn vault_cipher_roundtrip_and_isolation_from_app_cipher() {
        let app_cipher = AppCipher::from_raw_key([0x11u8; 32]);
        let dek = generate_vault_dek();
        let vault_cipher = VaultCipher::from_dek(dek.clone());

        let ct = vault_cipher.encrypt_string("top-secret-vault").unwrap();
        assert_eq!(&ct[..5], VAULT_MAGIC);
        assert!(app_cipher.decrypt_string(&ct).is_err());
        assert_eq!(
            vault_cipher.decrypt_string(&ct).unwrap(),
            "top-secret-vault"
        );

        let wrapped = wrap_dek_with_pin(&dek, "2468").unwrap();
        assert!(unwrap_dek_with_pin(&wrapped, "9999").is_err());
        let unwrapped = unwrap_dek_with_pin(&wrapped, "2468").unwrap();
        assert_eq!(&unwrapped[..], &dek[..]);

        // Re-wrap under a new PIN preserves the same DEK.
        let wrapped2 = wrap_dek_with_pin(&unwrapped, "8642").unwrap();
        assert!(unwrap_dek_with_pin(&wrapped2, "2468").is_err());
        let unwrapped2 = unwrap_dek_with_pin(&wrapped2, "8642").unwrap();
        assert_eq!(
            VaultCipher::from_dek(unwrapped2)
                .decrypt_string(&ct)
                .unwrap(),
            "top-secret-vault"
        );
    }

    #[test]
    fn dpapi_wrap_roundtrip() {
        let dek = generate_vault_dek();
        let wrapped = wrap_dek_with_dpapi(&dek).unwrap();
        assert!(wrapped.starts_with(DPAPI_WRAP_PREFIX));
        let unwrapped = unwrap_dek_with_dpapi(&wrapped).unwrap();
        assert_eq!(&unwrapped[..], &dek[..]);
        assert!(unwrap_dek_with_dpapi("bad$prefix").is_err());
    }
}
