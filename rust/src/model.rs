//! The model a network runs: the WESL module that says what a neuron and a synapse do (see
//! `shaders/api.wesl`), compiled together with the framework's shaders into one WGSL module.
//!
//! The built-in model is `shaders/model.wesl`; `--model FILE` puts another file in its place.
//! Set-up files (`--setup FILE`, when a file is created) change the records the model made:
//! see `shaders/setup.wesl`.

use std::fmt::Write as _;
use std::fs;
use std::path::{Path, PathBuf};

use wesl::{ModulePath, VirtualResolver, Wesl};

use crate::format::MAX_CHANNELS;
use crate::gpu;

/// The framework's shader modules, by module name. `model` is added per run.
const MODULES: [(&str, &str); 8] = [
    ("constants", include_str!("../shaders/constants.wesl")),
    ("structs", include_str!("../shaders/structs.wesl")),
    ("bindings", include_str!("../shaders/bindings.wesl")),
    ("navigate", include_str!("../shaders/navigate.wesl")),
    ("api", include_str!("../shaders/api.wesl")),
    ("learning", include_str!("../shaders/learning.wesl")),
    ("setup", include_str!("../shaders/setup.wesl")),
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
    /// Hash of the sources of the set-up files the shader was compiled with, in their order; 0
    /// without any. Kept in the files it creates.
    pub setup: u64,
}

/// A set-up file: what errors call it, and its source.
pub struct SetupSource {
    pub name: String,
    pub source: String,
}

impl Model {
    /// The model in `path`, or the built-in one.
    pub fn load(path: Option<&Path>) -> gpu::Result<Model> {
        Model::load_with_setups(path, &[])
    }

    /// [`Model::load`], with the set-up files a new graph file is created with, in the order
    /// they are applied.
    pub fn load_with_setups(path: Option<&Path>, setups: &[PathBuf]) -> gpu::Result<Model> {
        let mut sources: Vec<SetupSource> = Vec::new();
        for setup in setups {
            let name = setup.display().to_string();
            let source =
                fs::read_to_string(setup).map_err(|e| format!("reading set-up {name}: {e}"))?;
            sources.push(SetupSource { name, source });
        }
        let Some(path) = path else {
            return Model::from_sources(BUILT_IN, "the built-in model", &sources);
        };
        let shown = path.display().to_string();
        let source = fs::read_to_string(path).map_err(|e| format!("reading model {shown}: {e}"))?;
        Model::from_sources(&source, &shown, &sources)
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
    #[cfg(test)]
    pub fn from_source(source: &str, name: &str) -> gpu::Result<Model> {
        Model::from_sources(source, name, &[])
    }

    /// Compiles `source` as the `model` module and `setups` as the modules `setup0`, `setup1`,
    /// …, called in that order by the `setup` module; `name` is what errors call the model.
    pub fn from_sources(source: &str, name: &str, setups: &[SetupSource]) -> gpu::Result<Model> {
        let channels = channels(source).map_err(|err| format!("{name}: {err}"))?;
        let mut resolver = VirtualResolver::new();
        let learns = declares(source, "learn");
        let chain = setup_module(setups)?;
        for (module, text) in MODULES {
            let text = match module {
                "learning" if learns => LEARNING,
                "setup" if !setups.is_empty() => &chain,
                _ => text,
            };
            resolver.add_module(module_path(module), text.into());
        }
        resolver.add_module(module_path("model"), source.into());
        for (k, setup) in setups.iter().enumerate() {
            resolver.add_module(module_path(&format!("setup{k}")), (&*setup.source).into());
        }
        let mut compiler = Wesl::new("").set_custom_resolver(resolver);
        compiler.use_sourcemap(true);
        let compiled = compiler.compile(&module_path("graph")).map_err(|err| {
            let mut names = name.to_string();
            for setup in setups {
                write!(names, ", {}", setup.name).expect("writing to a String can't fail");
            }
            let verb = if setups.is_empty() {
                "doesn't"
            } else {
                "don't"
            };
            format!("{names} {verb} compile:\n{err}")
        })?;
        Ok(Model {
            wgsl: compiled.to_string(),
            channels,
            hash: hash(source.as_bytes()),
            learns,
            setup: setup_hash(setups),
        })
    }
}

fn module_path(module: &str) -> ModulePath {
    format!("package::{module}")
        .parse()
        .expect("module names are literals of this file")
}

/// The `setup` module of a file created with `setups`: each of its two functions passes the
/// record through those of the set-up files that declare it, in their order.
fn setup_module(setups: &[SetupSource]) -> gpu::Result<String> {
    let mut module = String::from(
        "import package::structs::{Neuron, NeuronContext, Synapse, SynapseContext};\n",
    );
    let mut bodies = [String::new(), String::new()];
    for (k, setup) in setups.iter().enumerate() {
        let mut found = false;
        for (body, function) in bodies.iter_mut().zip(["setupNeuron", "setupSynapse"]) {
            if declares(&setup.source, function) {
                found = true;
                writeln!(
                    module,
                    "import package::setup{k}::{function} as {function}{k};"
                )
                .and_then(|()| writeln!(body, "    made = {function}{k}(made, context);"))
                .expect("writing to a String can't fail");
            }
        }
        if !found {
            return Err(format!(
                "{}: a set-up file declares `fn setupNeuron(neuron: Neuron, context: \
                 NeuronContext) -> Neuron`, `fn setupSynapse(synapse: Synapse, context: \
                 SynapseContext) -> Synapse`, or both",
                setup.name
            )
            .into());
        }
    }
    let [neurons, synapses] = bodies;
    write!(
        module,
        "\nfn setupNeuron(neuron: Neuron, context: NeuronContext) -> Neuron {{\n    var made = \
         neuron;\n{neurons}    return made;\n}}\n\nfn setupSynapse(synapse: Synapse, context: \
         SynapseContext) -> Synapse {{\n    var made = synapse;\n{synapses}    return made;\n}}\n"
    )
    .expect("writing to a String can't fail");
    Ok(module)
}

/// Tells one list of set-up files from another: 0 for none, otherwise a hash over the hash of
/// each source in order.
fn setup_hash(setups: &[SetupSource]) -> u64 {
    if setups.is_empty() {
        return 0;
    }
    let mut bytes: Vec<u8> = Vec::new();
    for setup in setups {
        bytes.extend_from_slice(&hash(setup.source.as_bytes()).to_le_bytes());
    }
    hash(&bytes).max(1)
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

/// Whether a WESL source declares a function named `function`.
fn declares(source: &str, function: &str) -> bool {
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
        assert!(declares(
            "fn learn(info: SynapseInfo) -> SynapseInfo {",
            "learn"
        ));
        assert!(declares("  fn  learn (\n", "learn"));
        assert!(!declares("// fn learn(info: SynapseInfo)", "learn"));
        assert!(!declares(
            "fn learner(a: u32) {}\nfn relearn(a: u32) {}",
            "learn"
        ));
        assert!(!Model::load(None).expect("built-in model").learns);
    }

    #[test]
    fn set_up_files_are_chained_in_their_order() {
        let neurons = SetupSource {
            name: "a.wesl".into(),
            source: "import package::structs::{Neuron, NeuronContext};\nfn setupNeuron(neuron: \
                     Neuron, context: NeuronContext) -> Neuron { return Neuron(neuron.version + \
                     1u, neuron.info); }"
                .into(),
        };
        let both = SetupSource {
            name: "b.wesl".into(),
            source: "import package::structs::{Neuron, NeuronContext, Synapse, \
                     SynapseContext};\nfn setupNeuron(neuron: Neuron, context: NeuronContext) -> \
                     Neuron { return neuron; }\nfn setupSynapse(synapse: Synapse, context: \
                     SynapseContext) -> Synapse { return synapse; }"
                .into(),
        };
        let module = setup_module(&[neurons, both]).expect("module");
        let first = module
            .find("made = setupNeuron0(made")
            .expect("the first file's call");
        let second = module
            .find("made = setupNeuron1(made")
            .expect("the second file's call");
        assert!(first < second, "{module}");
        assert!(module.contains("made = setupSynapse1(made"), "{module}");
        assert!(!module.contains("setupSynapse0"), "{module}");

        let empty = SetupSource {
            name: "none.wesl".into(),
            source: "// nothing".into(),
        };
        let err = setup_module(&[empty]).expect_err("must fail");
        assert!(err.to_string().contains("none.wesl"), "{err}");
    }

    #[test]
    fn a_model_with_set_up_files_compiles_and_hashes_them() {
        let setup = |source: &str| SetupSource {
            name: "s.wesl".into(),
            source: source.into(),
        };
        let one = "import package::structs::{Neuron, NeuronContext};\nfn setupNeuron(neuron: \
                   Neuron, context: NeuronContext) -> Neuron { return Neuron(2u, neuron.info); }";
        let other = one.replace("2u", "3u");
        let plain = Model::load(None).expect("built-in model");
        let with = Model::from_sources(BUILT_IN, "built-in", &[setup(one)]).expect("compiles");
        let with_other =
            Model::from_sources(BUILT_IN, "built-in", &[setup(&other)]).expect("compiles");
        assert_eq!(plain.setup, 0);
        assert_ne!(with.setup, 0);
        assert_ne!(with.setup, with_other.setup);
        assert_eq!(
            with.hash, plain.hash,
            "the model's own hash doesn't cover set-ups"
        );
        let err = Model::from_sources(BUILT_IN, "built-in", &[setup("fn setupNeuron() {}")])
            .expect_err("must fail");
        assert!(err.to_string().contains("s.wesl"), "{err}");
    }

    #[test]
    fn different_sources_hash_differently() {
        assert_ne!(hash(b"a"), hash(b"b"));
        assert_eq!(hash(b""), 0xcbf2_9ce4_8422_2325);
    }
}
