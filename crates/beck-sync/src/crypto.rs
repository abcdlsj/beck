use anyhow::{Result, anyhow};
use argon2::{Algorithm, Argon2, Params, Version};
use base64::Engine as _;
use chacha20poly1305::aead::{Aead, KeyInit, Payload};
use chacha20poly1305::{XChaCha20Poly1305, XNonce};
use flate2::Compression;
use flate2::read::DeflateDecoder;
use flate2::write::DeflateEncoder;
use rand::RngCore;
use serde::{Deserialize, Serialize};
use std::io::{Read, Write};
use zeroize::Zeroize;

pub const KEY_LEN: usize = 32;
pub const NONCE_LEN: usize = 24;
const MAGIC_HEADER_RAW: &[u8; 4] = b"BCK1";
const MAGIC_HEADER_DEFLATE: &[u8; 4] = b"BCK2";
const MAX_DECOMPRESSED_BYTES: u64 = 64 * 1024 * 1024;

const DEFAULT_ARGON2_M_COST: u32 = 65536;
const DEFAULT_ARGON2_T_COST: u32 = 3;
const DEFAULT_ARGON2_P_COST: u32 = 1;
const KEY_CHECK_AAD: &[u8] = b"beck/meta/kdf-check-v1";
const KEY_CHECK_PLAINTEXT: &[u8] = b"beck-e2ee-key-valid-v1";

/// Public bucket metadata (`{prefix}meta/kdf.json`) allowing multiple Macs to derive the exact
/// same 256-bit XChaCha20-Poly1305 key from the user's master passphrase and verify it before sync.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct KdfMetadata {
    pub version: u32,
    pub algorithm: String,
    pub m_cost: u32,
    pub t_cost: u32,
    pub p_cost: u32,
    pub salt_b64: String,
    pub key_check_b64: String,
}

/// Derives a 256-bit encryption key from user master passphrase using Argon2id (Section 4.4).
pub fn derive_master_key(passphrase: &str, salt: &[u8; 16]) -> Result<[u8; KEY_LEN]> {
    derive_master_key_with_params(
        passphrase,
        salt,
        DEFAULT_ARGON2_M_COST,
        DEFAULT_ARGON2_T_COST,
        DEFAULT_ARGON2_P_COST,
    )
}

pub fn derive_master_key_with_params(
    passphrase: &str,
    salt: &[u8; 16],
    m_cost: u32,
    t_cost: u32,
    p_cost: u32,
) -> Result<[u8; KEY_LEN]> {
    let params = Params::new(m_cost, t_cost, p_cost, Some(KEY_LEN))
        .map_err(|e| anyhow!("invalid Argon2id params: {e}"))?;
    let argon2 = Argon2::new(Algorithm::Argon2id, Version::V0x13, params);
    let mut key = [0u8; KEY_LEN];
    argon2
        .hash_password_into(passphrase.as_bytes(), salt, &mut key)
        .map_err(|e| anyhow!("Argon2id key derivation failed: {e}"))?;
    Ok(key)
}

/// Creates fresh KDF metadata (random 16B salt + encrypted verification token) for the first device.
pub fn create_kdf_metadata(passphrase: &str) -> Result<(KdfMetadata, [u8; KEY_LEN])> {
    let trimmed = passphrase.trim();
    if trimmed.len() < 6 {
        return Err(anyhow!("Sync passphrase must be at least 6 characters"));
    }
    let mut salt = [0u8; 16];
    rand::rngs::OsRng.fill_bytes(&mut salt);
    let key = derive_master_key_with_params(
        trimmed,
        &salt,
        DEFAULT_ARGON2_M_COST,
        DEFAULT_ARGON2_T_COST,
        DEFAULT_ARGON2_P_COST,
    )?;
    let check_env = encrypt_envelope(&key, KEY_CHECK_PLAINTEXT, KEY_CHECK_AAD)?;
    let meta = KdfMetadata {
        version: 1,
        algorithm: "argon2id".to_string(),
        m_cost: DEFAULT_ARGON2_M_COST,
        t_cost: DEFAULT_ARGON2_T_COST,
        p_cost: DEFAULT_ARGON2_P_COST,
        salt_b64: base64::engine::general_purpose::STANDARD.encode(salt),
        key_check_b64: base64::engine::general_purpose::STANDARD.encode(check_env),
    };
    Ok((meta, key))
}

/// Derives the 256-bit key from `passphrase` using bucket `KdfMetadata` and verifies it matches.
pub fn derive_and_verify_key(passphrase: &str, meta: &KdfMetadata) -> Result<[u8; KEY_LEN]> {
    if meta.algorithm != "argon2id" {
        return Err(anyhow!("unsupported KDF algorithm: {}", meta.algorithm));
    }
    let salt_vec = base64::engine::general_purpose::STANDARD
        .decode(&meta.salt_b64)
        .map_err(|e| anyhow!("invalid KDF salt base64: {e}"))?;
    if salt_vec.len() != 16 {
        return Err(anyhow!("invalid KDF salt length"));
    }
    let mut salt = [0u8; 16];
    salt.copy_from_slice(&salt_vec);

    let mut key = derive_master_key_with_params(
        passphrase.trim(),
        &salt,
        meta.m_cost,
        meta.t_cost,
        meta.p_cost,
    )?;

    let check_env = base64::engine::general_purpose::STANDARD
        .decode(&meta.key_check_b64)
        .map_err(|e| anyhow!("invalid KDF key_check base64: {e}"))?;
    match decrypt_envelope(&key, &check_env, KEY_CHECK_AAD) {
        Ok(plain) if plain == KEY_CHECK_PLAINTEXT => Ok(key),
        _ => {
            key.zeroize();
            Err(anyhow!(
                "Incorrect sync passphrase (key verification failed)"
            ))
        }
    }
}

/// Verifies whether an already-stored 256-bit key matches bucket `KdfMetadata`.
pub fn verify_key_against_metadata(key: &[u8; KEY_LEN], meta: &KdfMetadata) -> bool {
    let Ok(check_env) = base64::engine::general_purpose::STANDARD.decode(&meta.key_check_b64)
    else {
        return false;
    };
    decrypt_envelope(key, &check_env, KEY_CHECK_AAD)
        .map(|p| p == KEY_CHECK_PLAINTEXT)
        .unwrap_or(false)
}

/// Generates a random 256-bit key.
pub fn generate_random_key() -> [u8; KEY_LEN] {
    let mut key = [0u8; KEY_LEN];
    rand::rngs::OsRng.fill_bytes(&mut key);
    key
}

/// Encrypts raw plaintext using XChaCha20-Poly1305 with associated data (object key binding).
/// Output format: `BCK1` (4B) || `nonce` (24B) || `ciphertext + tag`.
pub fn encrypt_envelope(key: &[u8; KEY_LEN], plaintext: &[u8], aad: &[u8]) -> Result<Vec<u8>> {
    encrypt_with_magic(key, MAGIC_HEADER_RAW, plaintext, aad)
}

/// Compresses plaintext with deflate when beneficial (>10% savings), then encrypts with
/// XChaCha20-Poly1305 (`BCK2` for compressed, `BCK1` for incompressible binary like PNG).
pub fn encrypt_envelope_auto(key: &[u8; KEY_LEN], plaintext: &[u8], aad: &[u8]) -> Result<Vec<u8>> {
    if plaintext.len() >= 128 {
        let mut encoder = DeflateEncoder::new(Vec::new(), Compression::default());
        if encoder.write_all(plaintext).is_ok()
            && let Ok(compressed) = encoder.finish()
            && compressed.len() * 10 < plaintext.len() * 9
        {
            return encrypt_with_magic(key, MAGIC_HEADER_DEFLATE, &compressed, aad);
        }
    }
    encrypt_with_magic(key, MAGIC_HEADER_RAW, plaintext, aad)
}

fn encrypt_with_magic(
    key: &[u8; KEY_LEN],
    magic: &[u8; 4],
    payload_bytes: &[u8],
    aad: &[u8],
) -> Result<Vec<u8>> {
    let cipher = XChaCha20Poly1305::new(key.into());
    let mut nonce_bytes = [0u8; NONCE_LEN];
    rand::rngs::OsRng.fill_bytes(&mut nonce_bytes);
    let nonce = XNonce::from_slice(&nonce_bytes);

    let ciphertext = cipher
        .encrypt(
            nonce,
            Payload {
                msg: payload_bytes,
                aad,
            },
        )
        .map_err(|_| anyhow!("XChaCha20-Poly1305 encryption failed"))?;

    let mut out = Vec::with_capacity(magic.len() + NONCE_LEN + ciphertext.len());
    out.extend_from_slice(magic);
    out.extend_from_slice(&nonce_bytes);
    out.extend_from_slice(&ciphertext);
    Ok(out)
}

/// Decrypts a `BCK1` (raw) or `BCK2` (deflate-compressed) XChaCha20-Poly1305 envelope.
pub fn decrypt_envelope(key: &[u8; KEY_LEN], envelope: &[u8], aad: &[u8]) -> Result<Vec<u8>> {
    let header_len = MAGIC_HEADER_RAW.len() + NONCE_LEN;
    if envelope.len() < header_len + 16 {
        return Err(anyhow!("encrypted envelope truncated"));
    }
    let magic = &envelope[..4];
    let is_compressed = if magic == MAGIC_HEADER_RAW {
        false
    } else if magic == MAGIC_HEADER_DEFLATE {
        true
    } else {
        return Err(anyhow!("invalid encrypted envelope magic"));
    };

    let nonce = XNonce::from_slice(&envelope[4..header_len]);
    let ciphertext = &envelope[header_len..];
    let cipher = XChaCha20Poly1305::new(key.into());
    let decrypted = cipher
        .decrypt(
            nonce,
            Payload {
                msg: ciphertext,
                aad,
            },
        )
        .map_err(|_| {
            anyhow!("XChaCha20-Poly1305 authentication failed (wrong passphrase/key or tampered data)")
        })?;

    if !is_compressed {
        return Ok(decrypted);
    }

    let mut decoder = DeflateDecoder::new(&decrypted[..]).take(MAX_DECOMPRESSED_BYTES + 1);
    let mut out = Vec::new();
    decoder
        .read_to_end(&mut out)
        .map_err(|e| anyhow!("failed decompressing sync payload: {e}"))?;
    if out.len() as u64 > MAX_DECOMPRESSED_BYTES {
        return Err(anyhow!("decompressed sync payload exceeds safety limit"));
    }
    Ok(out)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn argon2id_kdf_metadata_cross_device_verification_and_aad_binding() {
        let (meta, key_a) = create_kdf_metadata("correct horse battery staple").unwrap();
        let key_b = derive_and_verify_key("correct horse battery staple", &meta).unwrap();
        assert_eq!(key_a, key_b);
        assert!(verify_key_against_metadata(&key_b, &meta));
        assert!(derive_and_verify_key("wrong passphrase", &meta).is_err());

        let aad = b"beck/oplog/dev-a/0001.enc";
        let plain = "clipboard payload zero knowledge ".repeat(40);
        let enc = encrypt_envelope_auto(&key_a, plain.as_bytes(), aad).unwrap();
        assert_eq!(&enc[..4], MAGIC_HEADER_DEFLATE);
        assert!(enc.len() < plain.len() / 2);

        let dec = decrypt_envelope(&key_b, &enc, aad).unwrap();
        assert_eq!(dec, plain.as_bytes());

        // Tampered AAD must fail authentication
        assert!(decrypt_envelope(&key_b, &enc, b"beck/oplog/other.enc").is_err());
    }
}
