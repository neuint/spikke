//! The values of flags: one value a flag, and counts.

use crate::platform::error;

/// The value of the option `flag`, which may be given once and needs a value (`what`).
pub(super) fn once<'a>(
    flag: &str,
    seen: bool,
    value: Option<&'a String>,
    what: &str,
) -> error::Result<&'a String> {
    if seen {
        return Err(format!("{flag} given more than once (try --help)").into());
    }
    value
        .filter(|value| !value.trim().is_empty())
        .ok_or_else(|| format!("{flag} needs a {what} (try --help)").into())
}

pub(super) fn parse_count(name: &str, text: &str) -> error::Result<u64> {
    match text.parse::<u64>() {
        Ok(count) if count > 0 => Ok(count),
        _ => Err(format!("{name} must be a whole number of at least 1, got '{text}'").into()),
    }
}
