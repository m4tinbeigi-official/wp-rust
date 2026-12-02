//! WordPress Metadata API (`wp-includes/meta.php`) + PHP `unserialize` helper.

use serde_json::{Map, Value};
use wp_db::{SqlValue, WpDb};

use crate::CoreError;

/// Fetch all values for a post meta key (`get_post_meta($post_id, $key, false)`).
pub async fn get_post_meta(db: &WpDb, post_id: i64, key: &str) -> Result<Vec<String>, CoreError> {
    let table = db.table("postmeta")?;
    let sql = format!("SELECT meta_value FROM {table} WHERE post_id = ?1 AND meta_key = ?2");
    let rows = db
        .query_rows(
            sql,
            vec![SqlValue::Int(post_id), SqlValue::Text(key.to_string())],
        )
        .await?;
    Ok(rows
        .into_iter()
        .filter_map(|mut r| r.pop().map(SqlValue::into_string_lossy))
        .collect())
}

/// Update (or insert if missing) a post meta key (`update_post_meta`).
pub async fn update_post_meta(
    db: &WpDb,
    post_id: i64,
    key: &str,
    value: &str,
) -> Result<(), CoreError> {
    let table = db.table("postmeta")?;
    let existing = get_post_meta(db, post_id, key).await?;
    if existing.is_empty() {
        let sql = format!(
            "INSERT INTO {table} (post_id, meta_key, meta_value) VALUES (?1, ?2, ?3)"
        );
        db.execute(
            sql,
            vec![
                SqlValue::Int(post_id),
                SqlValue::Text(key.to_string()),
                SqlValue::Text(value.to_string()),
            ],
        )
        .await?;
    } else {
        let sql = format!(
            "UPDATE {table} SET meta_value = ?1 WHERE post_id = ?2 AND meta_key = ?3"
        );
        db.execute(
            sql,
            vec![
                SqlValue::Text(value.to_string()),
                SqlValue::Int(post_id),
                SqlValue::Text(key.to_string()),
            ],
        )
        .await?;
    }
    Ok(())
}

/// Delete all rows matching `post_id` and `meta_key` (`delete_post_meta`).
pub async fn delete_post_meta(db: &WpDb, post_id: i64, key: &str) -> Result<bool, CoreError> {
    let table = db.table("postmeta")?;
    let sql = format!("DELETE FROM {table} WHERE post_id = ?1 AND meta_key = ?2");
    let res = db
        .execute(
            sql,
            vec![SqlValue::Int(post_id), SqlValue::Text(key.to_string())],
        )
        .await?;
    Ok(res.rows_affected > 0)
}

/// Best-effort parser for PHP-serialized values stored in `wp_options` / `wp_postmeta`.
/// Returns `Value::String` unchanged if the input is not PHP-serialized.
pub fn maybe_unserialize_php(input: &str) -> Value {
    let bytes = input.as_bytes();
    if let Some((val, rest)) = parse_php_value(bytes) {
        if rest.is_empty() {
            return val;
        }
    }
    Value::String(input.to_string())
}

fn parse_php_value(input: &[u8]) -> Option<(Value, &[u8])> {
    if input.starts_with(b"N;") {
        return Some((Value::Null, &input[2..]));
    }
    if input.starts_with(b"b:1;") {
        return Some((Value::Bool(true), &input[4..]));
    }
    if input.starts_with(b"b:0;") {
        return Some((Value::Bool(false), &input[4..]));
    }
    if let Some(rest) = input.strip_prefix(b"i:") {
        let semi = rest.iter().position(|&b| b == b';')?;
        let num_str = std::str::from_utf8(&rest[..semi]).ok()?;
        let num: i64 = num_str.parse().ok()?;
        return Some((Value::Number(num.into()), &rest[semi + 1..]));
    }
    if let Some(rest) = input.strip_prefix(b"s:") {
        let colon = rest.iter().position(|&b| b == b':')?;
        let len: usize = std::str::from_utf8(&rest[..colon]).ok()?.parse().ok()?;
        let after_colon = &rest[colon + 1..];
        let quoted = after_colon.strip_prefix(b"\"")?;
        if quoted.len() < len + 2 {
            return None;
        }
        let s = std::str::from_utf8(&quoted[..len]).ok()?.to_string();
        let tail = quoted[len..].strip_prefix(b"\";")?;
        return Some((Value::String(s), tail));
    }
    if let Some(rest) = input.strip_prefix(b"a:") {
        let colon = rest.iter().position(|&b| b == b':')?;
        let count: usize = std::str::from_utf8(&rest[..colon]).ok()?.parse().ok()?;
        let mut cur = rest[colon + 1..].strip_prefix(b"{")?;
        let mut map = Map::new();
        for _ in 0..count {
            let (k, after_k) = parse_php_value(cur)?;
            let (v, after_v) = parse_php_value(after_k)?;
            let key_str = match k {
                Value::String(s) => s,
                Value::Number(n) => n.to_string(),
                other => other.to_string(),
            };
            map.insert(key_str, v);
            cur = after_v;
        }
        let tail = cur.strip_prefix(b"}")?;
        return Some((Value::Object(map), tail));
    }
    None
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn unserializes_php_array() {
        let raw = r#"a:2:{s:4:"role";s:13:"administrator";s:5:"level";i:10;}"#;
        let parsed = maybe_unserialize_php(raw);
        assert_eq!(parsed["role"], "administrator");
        assert_eq!(parsed["level"], 10);
    }

    #[test]
    fn returns_plain_string_unchanged() {
        assert_eq!(maybe_unserialize_php("hello world"), "hello world");
    }
}
