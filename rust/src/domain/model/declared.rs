//! What a model's source declares (`CHANNELS`, `CHANGES`, `connect`), and the hashes of the
//! sources a file keeps.

use crate::domain::format::MAX_CHANNELS;
use crate::domain::model::compile::SetupSource;
use crate::domain::model::imports;

/// The most edits of synapses a neuron may ask for in a tick: a model's largest `CHANGES`.
pub const MAX_CHANGES: u32 = 16;

/// Tells one list of set-up files from another: 0 for none, otherwise a hash over the hash of
/// each source in order.
pub(super) fn setup_hash(setups: &[SetupSource]) -> u64 {
    if setups.is_empty() {
        return 0;
    }
    let mut bytes: Vec<u8> = Vec::new();
    for setup in setups {
        bytes.extend_from_slice(&imports::source_hash(&setup.source).to_le_bytes());
    }
    hash(&bytes).max(1)
}

/// The value of `const CHANNELS: u32 = N;` in a model's source. The host needs it before the
/// shader runs, so it must be written as a plain number.
pub(super) fn channels(source: &str) -> Result<u32, String> {
    const HOW: &str = "a model declares its inbox values per neuron as `const CHANNELS: u32 = N;`";
    match constant(source, "CHANNELS") {
        Some(Ok(count)) if (1..=MAX_CHANNELS).contains(&count) => Ok(count),
        Some(Ok(count)) => Err(format!(
            "CHANNELS is {count}; it must be 1 to {MAX_CHANNELS}"
        )),
        Some(Err(value)) => Err(format!("{HOW}, with N a plain number, not `{value}`")),
        None => Err(HOW.to_string()),
    }
}

/// The edits of synapses a neuron of the model may ask for in a tick: the value of `const
/// CHANGES: u32 = N;` in a source that declares `fn change`, 0 in one that doesn't.
pub(super) fn changes(source: &str) -> Result<u32, String> {
    let how = format!(
        "a model with `fn change` declares the edits a neuron may ask for in a tick as `const \
         CHANGES: u32 = N;`, N from 1 to {MAX_CHANGES}"
    );
    let declared = constant(source, "CHANGES");
    if !declares(source, "change") {
        return match declared {
            None | Some(Ok(0)) => Ok(0),
            Some(_) => Err(
                "the model declares CHANGES but no `fn change(info: NeuronInfo, output: u32, \
                 context: NeuronContext, k: u32) -> SynapseChange`"
                    .to_string(),
            ),
        };
    }
    match declared {
        Some(Ok(count)) if (1..=MAX_CHANGES).contains(&count) => Ok(count),
        Some(Ok(count)) => Err(format!("CHANGES is {count}: {how}")),
        Some(Err(value)) => Err(format!("{how}, with N a plain number, not `{value}`")),
        None => Err(how),
    }
}

/// The value of `const NAME ... = N;` in a source, if it declares `NAME`: the number, or the
/// text it has in place of a plain one.
fn constant(source: &str, name: &str) -> Option<Result<u32, String>> {
    for line in source.lines() {
        let code = line.split("//").next().unwrap_or_default().trim();
        let Some(rest) = code
            .strip_prefix("const")
            .filter(|rest| rest.starts_with(char::is_whitespace))
            .and_then(|rest| rest.trim_start().strip_prefix(name))
            .filter(|rest| rest.starts_with([' ', '\t', ':', '=']))
        else {
            continue;
        };
        let Some((_, value)) = rest.split_once('=') else {
            continue;
        };
        let digits = value.trim().trim_end_matches(';').trim_end_matches('u');
        return Some(digits.parse::<u32>().map_err(|_| value.trim().to_string()));
    }
    None
}

/// Whether a WESL source declares a function named `function`.
pub(super) fn declares(source: &str, function: &str) -> bool {
    source.lines().any(|line| {
        let code = line.split("//").next().unwrap_or_default().trim();
        code.strip_prefix("fn")
            .filter(|rest| rest.starts_with(char::is_whitespace))
            .is_some_and(|rest| {
                let name = rest.trim_start().strip_prefix(function).unwrap_or("x");
                name.trim_start().starts_with('(')
            })
    })
}

/// FNV-1a, 64 bits: tells two model sources apart (hash a source with `imports::source_hash`). Not a defence against a forged model.
pub(super) fn hash(bytes: &[u8]) -> u64 {
    let mut hash: u64 = 0xcbf2_9ce4_8422_2325;
    for &byte in bytes {
        hash ^= u64::from(byte);
        hash = hash.wrapping_mul(0x0000_0100_0000_01b3);
    }
    hash
}

#[cfg(test)]
mod tests {
    use super::*;

    use crate::domain::model::compile::Model;

    #[test]
    fn built_in_model_compiles_with_both_entry_points() {
        let model = Model::load(None).expect("built-in model");
        assert_eq!(model.channels, 1);
        assert!(model.wgsl.contains("fn create("), "no create entry point");
        assert!(model.wgsl.contains("fn tick("), "no tick entry point");
    }

    #[test]
    fn channels_are_read_from_the_source() {
        assert_eq!(channels("const CHANNELS: u32 = 3u;"), Ok(3));
        assert_eq!(channels("  const CHANNELS : u32 = 16; // most"), Ok(16));
        assert_eq!(
            channels("// const CHANNELS: u32 = 9u;\nconst CHANNELS: u32 = 2u;"),
            Ok(2)
        );
        for bad in [
            "",
            "const CHANNELS: u32 = 0u;",
            "const CHANNELS: u32 = 17u;",
            "const CHANNELS: u32 = A + 1u;",
        ] {
            assert!(channels(bad).is_err(), "{bad:?} should fail");
        }
    }

    #[test]
    fn changes_are_read_from_a_model_that_declares_change() {
        let change = "fn change(info: NeuronInfo, output: u32, context: NeuronContext, k: u32) \
                      -> SynapseChange {";
        assert_eq!(changes(""), Ok(0));
        assert_eq!(changes("const CHANGES: u32 = 0u;"), Ok(0));
        assert_eq!(
            changes(&format!("const CHANGES: u32 = 2u;\n{change}")),
            Ok(2)
        );
        assert_eq!(
            changes(&format!("const CHANGES : u32 = 16;\n{change}")),
            Ok(16)
        );
        // CHANNELS and a longer name aren't CHANGES.
        let others = format!("const CHANNELS: u32 = 3u;\nconst CHANGESX: u32 = 3u;\n{change}");
        for bad in [
            others.as_str(),
            &format!("const CHANGES: u32 = 0u;\n{change}"),
            &format!("const CHANGES: u32 = 17u;\n{change}"),
            &format!("const CHANGES: u32 = A;\n{change}"),
        ] {
            let err = changes(bad).expect_err(bad);
            assert!(err.contains("`const CHANGES: u32 = N;`"), "{err}");
        }
        let err = changes("const CHANGES: u32 = 2u;").expect_err("no change");
        assert!(err.contains("no `fn change"), "{err}");

        let nudge = include_str!(concat!(
            env!("CARGO_MANIFEST_DIR"),
            "/tests/models/nudge.wesl"
        ));
        let model = Model::from_source(nudge, "nudge").expect("nudge model");
        assert_eq!(model.changes, 2);
        // The compiler names an item after its module.
        assert!(
            model.wgsl.contains("fn package_model_change("),
            "the model's change isn't in the shader"
        );
        assert_eq!(Model::load(None).expect("built-in model").changes, 0);
    }

    #[test]
    fn different_sources_hash_differently() {
        assert_ne!(hash(b"a"), hash(b"b"));
        assert_eq!(hash(b""), 0xcbf2_9ce4_8422_2325);
    }
}
