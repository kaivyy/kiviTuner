//! Clean-room user-supplied-password decryption for protected legacy XDF containers.
//!
//! Container format: 4-byte magic `[0x05, 0x22, 0x97, 0x00]`, minimum size
//! `> 0x107` (263 bytes), ciphertext starting at offset `0x108`. Keys are derived
//! strictly from user-supplied passwords via MD5 + RC4 without bundled bypass secrets.

use super::types::{XdfError, ENCRYPTED_XDF_MAGIC};
use md5::{Digest, Md5};

pub const LEGACY_XDF_PAYLOAD_OFFSET: usize = 0x108;

fn rc4_apply(key: &[u8], data: &[u8]) -> Vec<u8> {
    let mut s = [0u8; 256];
    for (i, slot) in s.iter_mut().enumerate() {
        *slot = i as u8;
    }
    let mut j: u8 = 0;
    for i in 0..256 {
        j = j.wrapping_add(s[i]).wrapping_add(key[i % key.len()]);
        s.swap(i, j as usize);
    }

    let mut out = Vec::with_capacity(data.len());
    let mut i: u8 = 0;
    j = 0;
    for &byte in data {
        i = i.wrapping_add(1);
        j = j.wrapping_add(s[i as usize]);
        s.swap(i as usize, j as usize);
        let k = s[s[i as usize].wrapping_add(s[j as usize]) as usize];
        out.push(byte ^ k);
    }
    out
}

fn derive_cryptoapi_rc4_key(md5_digest: &[u8; 16]) -> [u8; 16] {
    let mut ipad = [0x36u8; 64];
    let mut opad = [0x5Cu8; 64];
    for idx in 0..16 {
        ipad[idx] ^= md5_digest[idx];
        opad[idx] ^= md5_digest[idx];
    }
    let h1: [u8; 16] = Md5::digest(ipad).into();
    let _h2: [u8; 16] = Md5::digest(opad).into();
    h1
}

fn looks_like_xdf_xml(plain: &[u8]) -> bool {
    let trimmed = plain
        .strip_prefix(b"\xEF\xBB\xBF")
        .unwrap_or(plain);
    let Ok(head) = std::str::from_utf8(&trimmed[..trimmed.len().min(256)]) else {
        return false;
    };
    let lower = head.trim_start().to_ascii_lowercase();
    lower.starts_with("<?xml") || lower.starts_with("<xdfformat")
}

/// Decrypts a user-supplied password-protected XDF (`0x972205` @ offset `0x108`) via MD5 + RC4.
pub fn decrypt_legacy_rc4_xdf(raw: &[u8], password: &str) -> Result<Vec<u8>, XdfError> {
    if !raw.starts_with(&ENCRYPTED_XDF_MAGIC) || raw.len() <= LEGACY_XDF_PAYLOAD_OFFSET {
        return Err(XdfError::Encrypted(
            "Buffer is not a valid protected XDF container (expected header 05 22 97 00 and len > 0x108)"
                .to_string(),
        ));
    }
    if password.is_empty() {
        return Err(XdfError::Encrypted(
            "A non-empty password is required to decrypt this XDF definition".to_string(),
        ));
    }

    let ciphertext = &raw[LEGACY_XDF_PAYLOAD_OFFSET..];
    let digest: [u8; 16] = Md5::digest(password.as_bytes()).into();
    let cryptoapi_full = derive_cryptoapi_rc4_key(&digest);
    let cryptoapi_40 = &cryptoapi_full[..5];

    for key in [&digest[..], &cryptoapi_full[..], cryptoapi_40] {
        let plain = rc4_apply(key, ciphertext);
        if looks_like_xdf_xml(&plain) {
            return Ok(plain);
        }
    }

    Err(XdfError::Encrypted(
        "Decryption failed: invalid XDF password or unrecognized container cipher".to_string(),
    ))
}

/// Alias matching [`decrypt_legacy_rc4_xdf`] for password-protected `.xdf` blobs.
pub fn decrypt_password_protected_xdf(raw: &[u8], password: &str) -> Result<Vec<u8>, XdfError> {
    decrypt_legacy_rc4_xdf(raw, password)
}

/// Builds a password-protected XDF container (`05 22 97 00` + `0x108` header + MD5/RC4 ciphertext) for tests.
pub fn encrypt_password_protected_xdf_for_test(xml: &[u8], password: &str) -> Vec<u8> {
    let mut out = vec![0u8; LEGACY_XDF_PAYLOAD_OFFSET];
    out[..4].copy_from_slice(&ENCRYPTED_XDF_MAGIC);
    let key: [u8; 16] = Md5::digest(password.as_bytes()).into();
    let cipher = rc4_apply(&key, xml);
    out.extend_from_slice(&cipher);
    out
}
