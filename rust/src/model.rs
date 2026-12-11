//! The model a network runs: the WESL module that says what a neuron and a synapse do (see
//! `shaders/api.wesl`), compiled together with the framework's shaders into one WGSL module.
//!
//! The built-in model is `shaders/model.wesl`; `--model FILE` puts another file in its place.

use std::fs;
use std::path::Path;

use wesl::{ModulePath, VirtualResolver, Wesl};

use crate::format::MAX_CHANNELS;
use crate::gpu;

/// The framework's shader modules, by module name. `model` is added per run.
const MODULES: [(&str, &str); 7] = [
    ("constants", include_str!("../shaders/constants.wesl")),
    ("structs", include_str!("../shaders/structs.wesl")),
    ("bindings", include_str!("../shaders/bindings.wesl")),
    ("navigate", include_str!("../shaders/navigate.wesl")),
    ("api", include_str!("../shaders/api.wesl")),
    ("learning", include_str!("../shaders/learning.wesl")),
    ("graph", include_str!("../shaders/graph.wesl")),
];

/// The `learning` module of a model that has a `learn` function: it passes the calls on.
const LEARNING: &str = "\
import package::structs::{NeuronInfo, SynapseContext, SynapseInfo};
import package::model::learn as learnOfModel;

const LEARNS: bool = true;

fn learn(info: SynapseInfo, neuron: NeuronInfo, output: u32, context: SynapseContext) -> SynapseInfo {
    return learnOfModel(info, neuron, output, context);
}
";

/// The built-in model: leaky integrate-and-fire neurons wired at random.
const BUILT_IN: &str = include_str!("../shaders/model.wesl");

/// The line of the compiled shader that says how many dimensions the space uses: what
/// `shaders/constants.wesl` declares, under the name the compiler gives it.
const DIMENSIONS_LINE: &str = "DIMENSIONS_COUNT: u32 = 5u;";

/// A compiled model.
#[derive(Clone, Debug)]
pub struct Model {
    /// The whole compute shader in WGSL: the framework and the model.
    pub wgsl: String,
    /// Inbox values per neuron: the model's `CHANNELS`.
    pub channels: u32,
    /// Hash of the model's source, kept in the files it creates.
    pub hash: u64,
    /// Whether the model has a `learn` function: its ticks change the synapses too.
    pub learns: bool,
}

impl Model {
    /// The model in `path`, or the built-in one.
    pub fn load(path: Option<&Path>) -> gpu::Result<Model> {
        let Some(path) = path else {
            return Model::from_source(BUILT_IN, "the built-in model");
        };
        let shown = path.display().to_string();
        let source = fs::read_to_string(path).map_err(|e| format!("reading model {shown}: {e}"))?;
        Model::from_source(&source, &shown)
    }

    /// The whole compute shader for a space that uses `dimensions` dimensions: positions, the
    /// buffers that hold them and the synapse records are that many coordinates long.
    pub fn wgsl_for(&self, dimensions: u64) -> gpu::Result<String> {
        let Some(at) = self.wgsl.find(DIMENSIONS_LINE) else {
            return Err("the compiled shader doesn't declare its number of dimensions".into());
        };
        let line = format!("DIMENSIONS_COUNT: u32 = {dimensions}u;");
        let (before, after) = self.wgsl.split_at(at);
        Ok(format!("{before}{line}{}", &after[DIMENSIONS_LINE.len()..]))
    }

    /// Compiles `source` as the `model` module; `name` is what errors call it.
    pub fn from_source(source: &str, name: &str) -> gpu::Result<Model> {
        let channels = channels(source).map_err(|err| format!("{name}: {err}"))?;
        let mut resolver = VirtualResolver::new();
        let learns = declares_learn(source);
        for (module, text) in MODULES {
            let text = if learns && module == "learning" {
                LEARNING
            } else {
                text
            };
            resolver.add_module(module_path(module), text.into());
        }
        resolver.add_module(module_path("model"), source.into());
        let mut compiler = Wesl::new("").set_custom_resolver(resolver);
        compiler.use_sourcemap(true);
        let compiled = compiler
            .compile(&module_path("graph"))
            .map_err(|err| format!("{name} doesn't compile:\n{err}"))?;
        Ok(Model {
            wgsl: compiled.to_string(),
            channels,
            hash: hash(source.as_bytes()),
            learns,
        })
    }
}

fn module_path(module: &str) -> ModulePath {
    format!("package::{module}")
        .parse()
        .expect("module names are literals of this file")
}

/// The value of `const CHANNELS: u32 = N;` in a model's source. The host needs it before the
/// shader runs, so it must be written as a plain number.
fn channels(source: &str) -> Result<u32, String> {
    const HOW: &str = "a model declares its inbox values per neuron as `const CHANNELS: u32 = N;`";
    for line in source.lines() {
        let code = line.split("//").next().unwrap_or_default().trim();
        let Some(rest) = code.strip_prefix("const CHANNELS") else {
            continue;
        };
        let Some((_, value)) = rest.split_once('=') else {
            continue;
        };
        let digits = value.trim().trim_end_matches(';').trim_end_matches('u');
        return match digits.parse::<u32>() {
            Ok(count) if (1..=MAX_CHANNELS).contains(&count) => Ok(count),
            Ok(count) => Err(format!(
                "CHANNELS is {count}; it must be 1 to {MAX_CHANNELS}"
            )),
            Err(_) => Err(format!(
                "{HOW}, with N a plain number, not `{}`",
                value.trim()
            )),
        };
    }
    Err(HOW.to_string())
}

/// Whether a model's source declares a function named `learn`.
fn declares_learn(source: &str) -> bool {
    source.lines().any(|line| {
        let code = line.split("//").next().unwrap_or_default().trim();
        code.strip_prefix("fn")
            .filter(|rest| rest.starts_with(char::is_whitespace))
            .is_some_and(|rest| {
                let name = rest.trim_start().strip_prefix("learn").unwrap_or("x");
                name.trim_start().starts_with('(')
            })
    })
}

/// FNV-1a, 64 bits: tells two model sources apart. Not a defence against a forged model.
fn hash(bytes: &[u8]) -> u64 {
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
    fn a_model_that_does_not_compile_is_an_error_naming_it() {
        let source = "const CHANNELS: u32 = 1u;\nfn neuron() -> u32 { return nothing; }";
        let err = Model::from_source(source, "bad.wesl").expect_err("must fail");
        assert!(err.to_string().contains("bad.wesl"), "{err}");
    }

    #[test]
    fn a_learn_function_is_found_in_the_source() {
        assert!(declares_learn(
            "fn learn(info: SynapseInfo) -> SynapseInfo {"
        ));
        assert!(declares_learn("  fn  learn (\n"));
        assert!(!declares_learn("// fn learn(info: SynapseInfo)"));
        assert!(!declares_learn(
            "fn learner(a: u32) {}\nfn relearn(a: u32) {}"
        ));
        assert!(!Model::load(None).expect("built-in model").learns);
    }

    #[test]
    fn different_sources_hash_differently() {
        assert_ne!(hash(b"a"), hash(b"b"));
        assert_eq!(hash(b""), 0xcbf2_9ce4_8422_2325);
    }
}
