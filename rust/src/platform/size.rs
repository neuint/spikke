//! Sizes in memory: `u64` byte counts as `usize`, and a size as the user writes it.

use std::ops::Range;

use crate::platform::error;

/// Converts an in-memory size; `usize` is 64 bits on every supported target.
pub fn to_usize(bytes: u64) -> usize {
    usize::try_from(bytes).expect("usize is 64 bits on supported targets")
}

pub fn to_usize_range(range: &Range<u64>) -> Range<usize> {
    to_usize(range.start)..to_usize(range.end)
}

/// Parses a size: plain bytes, or a number with a `K`, `M` or `G` suffix (powers of 1024, case
/// insensitive). Zero, overflow and anything else are errors.
pub fn parse(text: &str) -> error::Result<u64> {
    let bad = || format!("size must be bytes or a number with K, M or G suffix, got '{text}'");
    let (digits, multiplier) = match text.chars().last().map(|c| c.to_ascii_uppercase()) {
        Some('K') => (&text[..text.len() - 1], 1u64 << 10),
        Some('M') => (&text[..text.len() - 1], 1 << 20),
        Some('G') => (&text[..text.len() - 1], 1 << 30),
        _ => (text, 1),
    };
    if digits.is_empty() || !digits.bytes().all(|b| b.is_ascii_digit()) {
        return Err(bad().into());
    }
    let value: u64 = digits.parse().map_err(|_| bad())?;
    match value.checked_mul(multiplier) {
        Some(bytes) if bytes > 0 => Ok(bytes),
        Some(_) => Err(format!("size must be at least 1 byte, got '{text}'").into()),
        None => Err(format!("size '{text}' is too large").into()),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn sizes() {
        assert_eq!(parse("512").unwrap(), 512);
        assert_eq!(parse("4K").unwrap(), 4096);
        assert_eq!(parse("16k").unwrap(), 16384);
        assert_eq!(parse("2M").unwrap(), 2_097_152);
        assert_eq!(parse("1G").unwrap(), 1_073_741_824);
        for bad in [
            "0",
            "0K",
            "G",
            "",
            "1T",
            "1.5G",
            "-1",
            "+1K",
            "99999999999G",
        ] {
            assert!(parse(bad).is_err(), "{bad:?} should fail");
        }
    }
}
