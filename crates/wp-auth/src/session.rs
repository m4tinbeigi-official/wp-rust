//! WordPress Session Cookies & Nonces (`wp-includes/session.php` & `pluggable.php`).

use std::time::{SystemTime, UNIX_EPOCH};

use hmac::{Hmac, Mac};
use sha2::Sha256;

type HmacSha256 = Hmac<Sha256>;

pub const SESSION_COOKIE_NAME: &str = "wp_rust_session";

/// Manages HMAC-SHA256 signed session tokens and WordPress-style nonces.
#[derive(Debug, Clone)]
pub struct SessionManager {
    secret: Vec<u8>,
}

impl SessionManager {
    pub fn new(secret: impl Into<Vec<u8>>) -> Self {
        let mut key = secret.into();
        if key.is_empty() {
            key = b"wp-rust-default-dev-key-change-in-production".to_vec();
        }
        Self { secret: key }
    }

    fn sign(&self, payload: &str) -> String {
        let mut mac = HmacSha256::new_from_slice(&self.secret).expect("HMAC accepts any key size");
        mac.update(payload.as_bytes());
        hex::encode(mac.finalize().into_bytes())
    }

    /// Issue a signed session cookie value: `user_id|exp_unix|signature`.
    pub fn create_session_token(&self, user_id: i64, ttl_secs: u64) -> String {
        let now = unix_now();
        let exp = now + ttl_secs;
        let payload = format!("{user_id}|{exp}");
        let sig = self.sign(&payload);
        format!("{payload}|{sig}")
    }

    /// Verify a session cookie token and return the authenticated `user_id`.
    pub fn verify_session_token(&self, token: &str) -> Option<i64> {
        let mut parts = token.split('|');
        let uid_str = parts.next()?;
        let exp_str = parts.next()?;
        let sig = parts.next()?;
        if parts.next().is_some() {
            return None;
        }

        let user_id: i64 = uid_str.parse().ok()?;
        let exp: u64 = exp_str.parse().ok()?;
        if exp < unix_now() {
            return None;
        }

        let payload = format!("{uid_str}|{exp_str}");
        let expected = self.sign(&payload);
        if constant_time_eq(sig.as_bytes(), expected.as_bytes()) {
            Some(user_id)
        } else {
            None
        }
    }

    /// Equivalent to `wp_create_nonce($action)` (12-hour tick window).
    pub fn create_nonce(&self, user_id: i64, action: &str) -> String {
        let tick = unix_now() / 43_200;
        let payload = format!("{tick}|{action}|{user_id}");
        let sig = self.sign(&payload);
        sig[..10].to_string()
    }

    /// Equivalent to `wp_verify_nonce($nonce, $action)` (accepts current or previous 12h tick).
    pub fn verify_nonce(&self, nonce: &str, user_id: i64, action: &str) -> bool {
        let tick = unix_now() / 43_200;
        for candidate_tick in [tick, tick.saturating_sub(1)] {
            let payload = format!("{candidate_tick}|{action}|{user_id}");
            let sig = self.sign(&payload);
            if constant_time_eq(nonce.as_bytes(), sig[..10].as_bytes()) {
                return true;
            }
        }
        false
    }
}

fn unix_now() -> u64 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map(|d| d.as_secs())
        .unwrap_or(0)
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
    fn creates_and_verifies_session_and_nonce() {
        let mgr = SessionManager::new(b"test-secret".to_vec());
        let token = mgr.create_session_token(42, 3600);
        assert_eq!(mgr.verify_session_token(&token), Some(42));
        assert_eq!(mgr.verify_session_token("tampered|9999999999|deadbeef"), None);

        let nonce = mgr.create_nonce(42, "publish_post");
        assert!(mgr.verify_nonce(&nonce, 42, "publish_post"));
        assert!(!mgr.verify_nonce(&nonce, 42, "delete_post"));
    }
}
