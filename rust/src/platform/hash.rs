//! SHA-256, and a hash as hexadecimal text.

use aws_lc_rs::digest::{self, SHA256};

/// Bytes of a SHA-256.
pub const HASH_BYTES: usize = 32;

/// A SHA-256.
pub type Hash = [u8; HASH_BYTES];

/// SHA-256 of `parts`, one after the other.
#[must_use]
pub fn sha256(parts: &[&[u8]]) -> Hash {
    let mut context = digest::Context::new(&SHA256);
    for part in parts {
        context.update(part);
    }
    context
        .finish()
        .as_ref()
        .try_into()
        .expect("a SHA-256 is 32 bytes")
}

/// `hash` as hex.
#[must_use]
pub fn hex(hash: &[u8]) -> String {
    let mut text = String::with_capacity(2 * hash.len());
    for byte in hash {
        text.push_str(&format!("{byte:02x}"));
    }
    text
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn hashes_of_parts_and_hex() {
        let hash = sha256(&[b"a", b"b"]);
        assert_eq!(hash, sha256(&[b"ab"]));
        assert_eq!(hex(&hash).len(), 2 * HASH_BYTES);
        assert_eq!(hex(&[0x0F, 0xA0]), "0fa0");
    }
}
