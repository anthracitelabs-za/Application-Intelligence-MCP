//! RFC 8785 (JSON Canonicalization Scheme) canonical JSON and SHA-256.
//!
//! The upstream identity of an imported fact is a hash of that fact's semantic
//! content, so importing it means reproducing the exact bytes the producer
//! hashed. `serde_json` sorts object keys when it serializes a `BTreeMap`, but
//! it does not canonicalize numbers or strings the way RFC 8785 does, so this
//! module builds the string itself and never delegates to a serializer.
//!
//! Only values that survive a JSON round-trip are accepted: non-finite floating
//! point numbers have no RFC 8785 representation and are rejected rather than
//! coerced into something the producer would not have hashed.

use std::fmt::Write as _;

use serde_json::Value;
use sha2::{Digest as _, Sha256};

use crate::error::{Error, Result};

/// Serializes `value` in RFC 8785 canonical form.
pub fn canonical_json(value: &Value) -> Result<String> {
    let mut out = String::new();
    write_value(&mut out, value)?;
    Ok(out)
}

/// SHA-256 over the RFC 8785 canonical form of `value`, lowercase hex.
pub fn canonical_sha256(value: &Value) -> Result<String> {
    let canonical = canonical_json(value)?;
    let mut hasher = Sha256::new();
    hasher.update(canonical.as_bytes());
    Ok(format!("{:x}", hasher.finalize()))
}

fn write_value(out: &mut String, value: &Value) -> Result<()> {
    match value {
        Value::Null => out.push_str("null"),
        Value::Bool(true) => out.push_str("true"),
        Value::Bool(false) => out.push_str("false"),
        Value::Number(number) => write_number(out, number)?,
        Value::String(text) => write_string(out, text),
        Value::Array(items) => {
            out.push('[');
            for (position, item) in items.iter().enumerate() {
                if position > 0 {
                    out.push(',');
                }
                write_value(out, item)?;
            }
            out.push(']');
        }
        Value::Object(map) => {
            // RFC 8785 3.2.3: sort by the UTF-16 code units of each key.
            let mut entries: Vec<(&String, &Value)> = map.iter().collect();
            entries.sort_by(|(left, _), (right, _)| left.encode_utf16().cmp(right.encode_utf16()));
            out.push('{');
            for (position, (key, item)) in entries.into_iter().enumerate() {
                if position > 0 {
                    out.push(',');
                }
                write_string(out, key);
                out.push(':');
                write_value(out, item)?;
            }
            out.push('}');
        }
    }
    Ok(())
}

/// RFC 8785 3.2.2.3 number serialization. Integers print exactly; a float that is
/// mathematically an integer prints as one, because RFC 8785 has a single form
/// per value and `1.0` and `1` are the same number.
fn write_number(out: &mut String, number: &serde_json::Number) -> Result<()> {
    if let Some(integer) = number.as_i64() {
        let _ = write!(out, "{integer}");
        return Ok(());
    }
    if let Some(integer) = number.as_u64() {
        let _ = write!(out, "{integer}");
        return Ok(());
    }
    let float = number
        .as_f64()
        .ok_or_else(|| Error::invalid("canonical JSON: unrepresentable number"))?;
    if !float.is_finite() {
        return Err(Error::invalid(
            "canonical JSON: NaN and Infinity have no canonical form",
        ));
    }
    if float == float.trunc() && float.abs() < 1e21 {
        let _ = write!(out, "{}", float as i128);
        return Ok(());
    }
    let Some(shortest) = serde_json::Number::from_f64(float) else {
        return Err(Error::invalid("canonical JSON: unrepresentable number"));
    };
    out.push_str(&shortest.to_string());
    Ok(())
}

/// RFC 8785 3.2.2.2 string serialization: escape only what must be escaped, with
/// the two-character forms preferred and every other control character as
/// `\u00XX`.
fn write_string(out: &mut String, text: &str) {
    out.push('"');
    for character in text.chars() {
        match character {
            '"' => out.push_str("\\\""),
            '\\' => out.push_str("\\\\"),
            '\u{08}' => out.push_str("\\b"),
            '\u{0c}' => out.push_str("\\f"),
            '\n' => out.push_str("\\n"),
            '\r' => out.push_str("\\r"),
            '\t' => out.push_str("\\t"),
            control if (control as u32) < 0x20 => {
                let _ = write!(out, "\\u{:04x}", control as u32);
            }
            other => out.push(other),
        }
    }
    out.push('"');
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    #[test]
    fn keys_are_sorted_and_whitespace_is_absent() {
        let value = json!({"b": 1, "a": [true, null], "c": {"z": "x", "y": 2}});
        assert_eq!(
            canonical_json(&value).unwrap(),
            r#"{"a":[true,null],"b":1,"c":{"y":2,"z":"x"}}"#
        );
    }

    #[test]
    fn strings_escape_only_what_must_be_escaped() {
        let value = json!("a\"b\\c\nd\u{1}é");
        assert_eq!(
            canonical_json(&value).unwrap(),
            "\"a\\\"b\\\\c\\nd\\u0001é\""
        );
    }

    #[test]
    fn integers_print_without_a_fractional_part() {
        assert_eq!(canonical_json(&json!(1.0)).unwrap(), "1");
        assert_eq!(canonical_json(&json!(-17)).unwrap(), "-17");
    }
}
