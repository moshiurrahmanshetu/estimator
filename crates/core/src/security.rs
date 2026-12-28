//! Password hashing, token generation and hashing, recovery keys.
//!
//! Everything here is pure computation — no I/O — so both the Axum server and
//! the Tauri commands share identical security behaviour. Secrets (passwords,
//! session tokens, recovery keys) must never be logged.

use argon2::password_hash::rand_core::{OsRng, RngCore};
use argon2::password_hash::{PasswordHash, PasswordHasher, PasswordVerifier, SaltString};
use argon2::Argon2;
use base64::{engine::general_purpose::URL_SAFE_NO_PAD, Engine as _};
use sha2::{Digest, Sha256};

/// Hash a password with Argon2id. Returns the PHC string for storage.
pub fn hash_password(password: &str) -> Result<String, String> {
    let salt = SaltString::generate(&mut OsRng);
    Argon2::default()
        .hash_password(password.as_bytes(), &salt)
        .map(|h| h.to_string())
        .map_err(|e| format!("password hashing failed: {e}"))
}

/// Verify a password against a stored Argon2id PHC string.
/// Returns `false` for malformed hashes instead of erroring.
pub fn verify_password(hash: &str, password: &str) -> bool {
    let parsed = match PasswordHash::new(hash) {
        Ok(p) => p,
        Err(_) => return false,
    };
    Argon2::default()
        .verify_password(password.as_bytes(), &parsed)
        .is_ok()
}

/// Generate a random session token (256 bits, base64url, no padding).
pub fn generate_session_token() -> String {
    let mut bytes = [0u8; 32];
    OsRng.fill_bytes(&mut bytes);
    URL_SAFE_NO_PAD.encode(bytes)
}

/// SHA-256 hex digest of a session token — what gets stored server-side.
pub fn hash_session_token(token: &str) -> String {
    hex_lower(&Sha256::digest(token.as_bytes()))
}

/// Generate a CSRF synchronizer token (128 bits, base64url).
pub fn generate_csrf_token() -> String {
    let mut bytes = [0u8; 16];
    OsRng.fill_bytes(&mut bytes);
    URL_SAFE_NO_PAD.encode(bytes)
}

/// Generate a recovery key: 20 random bytes rendered as 4 groups of 5
/// uppercase hex-ish characters using an unambiguous alphabet.
pub fn generate_recovery_key() -> String {
    const ALPHABET: &[u8; 32] = b"0123456789ABCDEFGHJKMNPQRSTVWXYZ";
    let mut bytes = [0u8; 20];
    OsRng.fill_bytes(&mut bytes);
    let mut out = String::with_capacity(23);
    for (i, b) in bytes.iter().enumerate() {
        if i == 5 || i == 10 || i == 15 {
            out.push('-');
        }
        out.push(ALPHABET[(*b as usize) % ALPHABET.len()] as char);
    }
    out
}

/// Normalize user-entered recovery keys: trim, uppercase, strip spaces/dashes.
pub fn normalize_recovery_key(key: &str) -> String {
    key.chars()
        .filter(|c| !c.is_whitespace() && *c != '-')
        .map(|c| c.to_ascii_uppercase())
        .collect()
}

/// SHA-256 hex digest of a normalized recovery key — what gets stored.
/// Recovery keys have ~100 bits of entropy, so a fast hash is appropriate.
pub fn hash_recovery_key(key: &str) -> String {
    hex_lower(&Sha256::digest(normalize_recovery_key(key).as_bytes()))
}

/// Generate a UUIDv7 string for use as a primary key.
pub fn new_id() -> String {
    uuid::Uuid::now_v7().to_string()
}

/// Current UTC time as unix epoch seconds.
pub fn now_unix() -> i64 {
    std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map(|d| d.as_secs() as i64)
        .unwrap_or(0)
}

fn hex_lower(bytes: &[u8]) -> String {
    let mut s = String::with_capacity(bytes.len() * 2);
    for b in bytes {
        s.push_str(&format!("{b:02x}"));
    }
    s
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn password_hash_round_trip() {
        let hash = hash_password("correct horse battery staple").unwrap();
        assert!(hash.starts_with("$argon2"));
        assert!(verify_password(&hash, "correct horse battery staple"));
        assert!(!verify_password(&hash, "wrong password"));
        assert!(!verify_password("not-a-phc-string", "anything"));
    }

    #[test]
    fn session_tokens_are_unique_and_hashable() {
        let a = generate_session_token();
        let b = generate_session_token();
        assert_ne!(a, b);
        assert_eq!(a.len(), 43); // 32 bytes base64url no pad
        assert_eq!(hash_session_token(&a), hash_session_token(&a));
        assert_ne!(hash_session_token(&a), hash_session_token(&b));
    }

    #[test]
    fn recovery_key_format_and_normalization() {
        let key = generate_recovery_key();
        assert_eq!(key.len(), 23); // 20 chars + 3 dashes
        assert!(key.contains('-'));
        // Normalization makes entry forgiving.
        let messy = format!("  {}  ", key.to_lowercase().replace('-', " "));
        assert_eq!(hash_recovery_key(&messy), hash_recovery_key(&key));
        assert_ne!(
            hash_recovery_key(&key),
            hash_recovery_key(&generate_recovery_key())
        );
    }

    #[test]
    fn ids_are_uuidv7() {
        let id = new_id();
        assert_eq!(id.len(), 36);
        assert_eq!(id.chars().nth(14), Some('7'));
        assert_ne!(id, new_id());
    }
}
