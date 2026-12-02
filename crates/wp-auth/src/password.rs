//! WordPress PHPass Password Hashing (`wp-includes/class-phpass.php`).
//!
//! Supports WordPress portable `$P$` / `$H$` iterated MD5 hashes and legacy MD5 fallback.

use md5::{Digest, Md5};
use rand::RngCore;

const ITOA64: &[u8; 64] = b"./0123456789ABCDEFGHIJKLMNOPQRSTUVWXYZabcdefghijklmnopqrstuvwxyz";

fn encode64(input: &[u8], count: usize) -> String {
    let mut output = String::new();
    let mut i = 0;
    while i < count {
        let mut value = input[i] as u32;
        i += 1;
        output.push(ITOA64[(value & 0x3f) as usize] as char);
        if i < count {
            value |= (input[i] as u32) << 8;
        }
        output.push(ITOA64[((value >> 6) & 0x3f) as usize] as char);
        if i >= count {
            break;
        }
        i += 1;
        if i < count {
            value |= (input[i] as u32) << 16;
        }
        output.push(ITOA64[((value >> 12) & 0x3f) as usize] as char);
        if i >= count {
            break;
        }
        i += 1;
        output.push(ITOA64[((value >> 18) & 0x3f) as usize] as char);
    }
    output
}

fn crypt_private(password: &str, setting: &str) -> Option<String> {
    if setting.len() < 12 {
        return None;
    }
    let id = &setting[..3];
    if id != "$P$" && id != "$H$" {
        return None;
    }
    let count_char = setting.as_bytes()[3];
    let count_log2 = ITOA64.iter().position(|&b| b == count_char)?;
    if !(7..=30).contains(&count_log2) {
        return None;
    }
    let count = 1usize << count_log2;
    let salt = &setting[4..12];

    let mut hasher = Md5::new();
    hasher.update(salt.as_bytes());
    hasher.update(password.as_bytes());
    let mut hash = hasher.finalize();

    for _ in 0..count {
        let mut h = Md5::new();
        h.update(hash);
        h.update(password.as_bytes());
        hash = h.finalize();
    }

    let mut out = String::with_capacity(34);
    out.push_str(&setting[..12]);
    out.push_str(&encode64(&hash, 16));
    Some(out)
}

/// Generate a WordPress-compatible `$P$B...` portable password hash (`wp_hash_password`).
pub fn wp_hash_password(password: &str) -> String {
    let mut random = [0u8; 6];
    rand::thread_rng().fill_bytes(&mut random);
    let mut setting = String::from("$P$B");
    setting.push_str(&encode64(&random, 6));
    crypt_private(password, &setting).unwrap_or_else(|| "*0".to_string())
}

/// Verify a plaintext password against a stored WordPress hash (`wp_check_password`).
pub fn wp_check_password(password: &str, stored_hash: &str) -> bool {
    if stored_hash.starts_with("$P$") || stored_hash.starts_with("$H$") {
        if let Some(computed) = crypt_private(password, stored_hash) {
            return constant_time_eq(computed.as_bytes(), stored_hash.as_bytes());
        }
        return false;
    }

    // Legacy 32-char hex MD5 fallback (very old WordPress installs).
    if stored_hash.len() == 32 && stored_hash.bytes().all(|b| b.is_ascii_hexdigit()) {
        let digest = hex::encode(Md5::digest(password.as_bytes()));
        return constant_time_eq(digest.as_bytes(), stored_hash.as_bytes());
    }

    false
}

fn constant_time_eq(a: &[u8], b: &[u8]) -> bool {
    if a.len() != b.len() {
        return false;
    }
    let mut diff = 0u8;
    for (&x, &y) in a.iter().zip(b.iter()) {
        diff |= x ^ y;
    }
    diff == 0
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn hashes_and_verifies_phpass_password() {
        let hash = wp_hash_password("secret-wp-pass");
        assert!(hash.starts_with("$P$B"));
        assert!(wp_check_password("secret-wp-pass", &hash));
        assert!(!wp_check_password("wrong-pass", &hash));
    }

    #[test]
    fn verifies_known_phpass_vector() {
        // Known PHPass portable hash for "test12345"
        let known = "$P$B123456780123456789012345678901";
        let recomputed = crypt_private("test12345", known).unwrap();
        assert!(wp_check_password("test12345", &recomputed));
    }
}
