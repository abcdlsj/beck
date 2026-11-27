use anyhow::{Result, anyhow};
use argon2::{Algorithm, Argon2, Params, Version};
use chacha20poly1305::aead::{Aead, KeyInit, Payload};
use chacha20poly1305::{XChaCha20Poly1305, XNonce};
use rand::RngCore;

pub const KEY_LEN: usize = 32;
pub const NONCE_LEN: usize = 24;
const MAGIC_HEADER: &[u8; 4] = b"BCK1";

/// Derives a 256-bit encryption key from user master passphrase using Argon2id (Section 4.4).
pub fn derive_master_key(passphrase: &str, salt: &[u8; 16]) -> Result<[u8; KEY_LEN]> {
    let params = Params::new(65536, 3, 1, Some(KEY_LEN))
        .map_err(|e| anyhow!("invalid Argon2id params: {e}"))?;
    let argon2 = Argon2::new(Algorithm::Argon2id, Version::V0x13, params);
    let mut key = [0u8; KEY_LEN];
    argon2
        .hash_password_into(passphrase.as_bytes(), salt, &mut key)
        .map_err(|e| anyhow!("Argon2id key derivation failed: {e}"))?;
    Ok(key)
}

/// Generates a random 256-bit key for Keychain storage when user opts into auto-generated key.
pub fn generate_random_key() -> [u8; KEY_LEN] {
    let mut key = [0u8; KEY_LEN];
    rand::rngs::OsRng.fill_bytes(&mut key);
    key
}

/// Encrypts plaintext using XChaCha20-Poly1305 with associated data (object key binding).
/// Output format: `BCK1` (4B) || `nonce` (24B) || `ciphertext + tag`.
pub fn encrypt_envelope(key: &[u8; KEY_LEN], plaintext: &[u8], aad: &[u8]) -> Result<Vec<u8>> {
    let cipher = XChaCha20Poly1305::new(key.into());
    let mut nonce_bytes = [0u8; NONCE_LEN];
    rand::rngs::OsRng.fill_bytes(&mut nonce_bytes);
    let nonce = XNonce::from_slice(&nonce_bytes);

    let ciphertext = cipher
        .encrypt(nonce, Payload { msg: plaintext, aad })
        .map_err(|_| anyhow!("XChaCha20-Poly1305 encryption failed"))?;

    let mut out = Vec::with_capacity(MAGIC_HEADER.len() + NONCE_LEN + ciphertext.len());
    out.extend_from_slice(MAGIC_HEADER);
    out.extend_from_slice(&nonce_bytes);
    out.extend_from_slice(&ciphertext);
    Ok(out)
}

/// Decrypts an XChaCha20-Poly1305 envelope verifying the AAD and Poly1305 authentication tag.
pub fn decrypt_envelope(key: &[u8; KEY_LEN], envelope: &[u8], aad: &[u8]) -> Result<Vec<u8>> {
    let header_len = MAGIC_HEADER.len() + NONCE_LEN;
    if envelope.len() < header_len + 16 {
        return Err(anyhow!("encrypted envelope truncated"));
    }
    if &envelope[..4] != MAGIC_HEADER {
        return Err(anyhow!("invalid encrypted envelope magic"));
    }
    let nonce = XNonce::from_slice(&envelope[4..header_len]);
    let ciphertext = &envelope[header_len..];
    let cipher = XChaCha20Poly1305::new(key.into());
    cipher
        .decrypt(
            nonce,
            Payload {
                msg: ciphertext,
                aad,
            },
        )
        .map_err(|_| anyhow!("XChaCha20-Poly1305 authentication failed (wrong key or tampered data)"))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn argon2id_and_xchacha20_roundtrip_and_aad_binding() {
        let salt = [7u8; 16];
        let key = derive_master_key("correct horse battery staple", &salt).unwrap();
        let aad = b"beck/oplog/0001.enc";
        let plain = b"clipboard payload zero knowledge";

        let enc = encrypt_envelope(&key, plain, aad).unwrap();
        let dec = decrypt_envelope(&key, &enc, aad).unwrap();
        assert_eq!(dec, plain);

        // Tampered AAD must fail authentication
        assert!(decrypt_envelope(&key, &enc, b"beck/oplog/other.enc").is_err());
    }
}
