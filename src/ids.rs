//! Content addressing and deterministic identity keys.

use sha2::{Digest, Sha256};
use std::io::Read;
use std::path::Path;

use crate::error::{Error, Result};

/// Lowercase hex SHA-256 of `bytes`.
pub fn sha256_hex(bytes: &[u8]) -> String {
    let mut hasher = Sha256::new();
    hasher.update(bytes);
    format!("{:x}", hasher.finalize())
}

/// SHA-256 of a file, read in bounded chunks so large artifacts can be hashed
/// without loading them into memory.
pub fn sha256_file(path: &Path) -> Result<(String, u64)> {
    let mut file = std::fs::File::open(path)
        .map_err(|e| Error::invalid(format!("cannot read artifact {}: {e}", path.display())))?;
    let mut hasher = Sha256::new();
    let mut buffer = vec![0u8; 256 * 1024];
    let mut total = 0u64;
    loop {
        let read = file.read(&mut buffer)?;
        if read == 0 {
            break;
        }
        hasher.update(&buffer[..read]);
        total += read as u64;
    }
    Ok((format!("{:x}", hasher.finalize()), total))
}

/// Deterministic 16-hex-digit identity for a record, derived from the fields
/// that make it the same record on re-ingestion.
pub fn identity_key(parts: &[&str]) -> String {
    let mut hasher = Sha256::new();
    for part in parts {
        hasher.update(part.as_bytes());
        hasher.update([0x1f]);
    }
    let digest = format!("{:x}", hasher.finalize());
    digest[..16].to_string()
}

/// Folds an identity into a comparison key that ignores case, whitespace runs,
/// path separators and common separator punctuation. Used only for duplicate
/// detection, never for storage.
pub fn normalize_identity(raw: &str) -> String {
    let mut out = String::with_capacity(raw.len());
    let mut last_sep = true;
    for ch in raw.chars().flat_map(char::to_lowercase) {
        let mapped = match ch {
            '\\' | '/' | ':' | '.' | '_' | '-' | ' ' | '\t' => ' ',
            other => other,
        };
        if mapped == ' ' {
            if !last_sep {
                out.push(' ');
            }
            last_sep = true;
        } else {
            out.push(mapped);
            last_sep = false;
        }
    }
    out.trim_end().to_string()
}

/// Shorten an arbitrary string into a display-safe identifier fragment.
pub fn id_fragment(raw: &str) -> String {
    let mut out: String = raw
        .chars()
        .map(|c| {
            if c.is_ascii_alphanumeric() {
                c.to_ascii_uppercase()
            } else {
                '-'
            }
        })
        .collect();
    while out.contains("--") {
        out = out.replace("--", "-");
    }
    out.trim_matches('-').chars().take(24).collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn identity_is_stable_and_order_sensitive() {
        assert_eq!(identity_key(&["a", "b"]), identity_key(&["a", "b"]));
        assert_ne!(identity_key(&["a", "b"]), identity_key(&["b", "a"]));
        assert_eq!(identity_key(&["a", "b"]).len(), 16);
    }

    #[test]
    fn normalization_folds_separators_and_case() {
        assert_eq!(
            normalize_identity("com.example.App/Foo_Bar"),
            normalize_identity("com.example.app foo bar")
        );
        assert_ne!(normalize_identity("app.one"), normalize_identity("app.two"));
    }

    #[test]
    fn fragments_are_identifier_safe() {
        assert_eq!(id_fragment("PDF Editing!"), "PDF-EDITING");
        assert_eq!(id_fragment("  "), "");
    }
}
