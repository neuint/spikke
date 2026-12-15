//! Compiling a model, the set-up files and the framework's shaders into the one WGSL module
//! a run gives the GPU.

use std::fmt::Write as _;
use std::fs;
use std::path::{Path, PathBuf};

use wesl::{ModulePath, VirtualResolver, Wesl};

use crate::domain::model::declared;
use crate::domain::model::generated::{self, CONNECTING_MODULE};
use crate::platform::error;

/// The framework's shader modules, by module name. `model` is added per run.
const MODULES: [(&str, &str); 9] = [
    (
        "constants",
        include_str!(concat!(
            env!("CARGO_MANIFEST_DIR"),
            "/shaders/constants.wesl"
        )),
    ),
    (
        "structs",
        include_str!(concat!(env!("CARGO_MANIFEST_DIR"), "/shaders/structs.wesl")),
    ),
    (
        "bindings",
        include_str!(concat!(
            env!("CARGO_MANIFEST_DIR"),
            "/shaders/bindings.wesl"
        )),
    ),
    (
        "navigate",
        include_str!(concat!(
            env!("CARGO_MANIFEST_DIR"),
            "/shaders/navigate.wesl"
        )),
    ),
    (
        "api",
        include_str!(concat!(env!("CARGO_MANIFEST_DIR"), "/shaders/api.wesl")),
    ),
    (
        "setup",
        include_str!(concat!(env!("CARGO_MANIFEST_DIR"), "/shaders/setup.wesl")),
    ),
    (
        "changing",
        include_str!(concat!(
            env!("CARGO_MANIFEST_DIR"),
            "/shaders/changing.wesl"
        )),
    ),
    (
        "connecting",
        include_str!(concat!(
            env!("CARGO_MANIFEST_DIR"),
            "/shaders/connecting.wesl"
        )),
    ),
    (
        "graph",
        include_str!(concat!(env!("CARGO_MANIFEST_DIR"), "/shaders/graph.wesl")),
    ),
];

/// The built-in model: leaky integrate-and-fire neurons wired at random.
const BUILT_IN: &str = include_str!(concat!(env!("CARGO_MANIFEST_DIR"), "/shaders/model.wesl"));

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
    /// Edits of synapses a neuron may ask for in a tick: the model's `CHANGES`, 0 without
    /// `change`.
    pub changes: u32,
    /// Whether a neuron may add a synapse of its own in a tick: the model declares `connect`.
    pub connects: bool,
    /// Hash of the model's source, kept in the files it creates.
    pub hash: u64,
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
    pub fn load(path: Option<&Path>) -> error::Result<Model> {
        Model::load_with_setups(path, &[])
    }

    /// [`Model::load`], with the set-up files a new graph file is created with, in the order
    /// they are applied.
    pub fn load_with_setups(path: Option<&Path>, setups: &[PathBuf]) -> error::Result<Model> {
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
    pub fn wgsl_for(&self, dimensions: u64) -> error::Result<String> {
        let Some(at) = self.wgsl.find(DIMENSIONS_LINE) else {
            return Err("the compiled shader doesn't declare its number of dimensions".into());
        };
        let line = format!("DIMENSIONS_COUNT: u32 = {dimensions}u;");
        let (before, after) = self.wgsl.split_at(at);
        Ok(format!("{before}{line}{}", &after[DIMENSIONS_LINE.len()..]))
    }

    /// Compiles `source` as the `model` module; `name` is what errors call it.
    #[cfg(test)]
    pub fn from_source(source: &str, name: &str) -> error::Result<Model> {
        Model::from_sources(source, name, &[])
    }

    /// Compiles `source` as the `model` module and `setups` as the modules `setup0`, `setup1`,
    /// …, called in that order by the `setup` module; `name` is what errors call the model.
    pub fn from_sources(source: &str, name: &str, setups: &[SetupSource]) -> error::Result<Model> {
        let channels = declared::channels(source).map_err(|err| format!("{name}: {err}"))?;
        let changes = declared::changes(source).map_err(|err| format!("{name}: {err}"))?;
        // A model of before `synapse` returned what the synapse becomes.
        if declared::declares(source, "learn") {
            return Err(format!(
                "{name}: `learn` is gone: return the synapse's new info from `synapse`"
            )
            .into());
        }
        let mut resolver = VirtualResolver::new();
        let chain = generated::setup_module(setups)?;
        let changing = generated::changing_module(changes);
        let connects = declared::declares(source, "connect");
        for (module, text) in MODULES {
            let text = match module {
                "setup" if !setups.is_empty() => &chain,
                "changing" if changes > 0 => &changing,
                "connecting" if connects => CONNECTING_MODULE,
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
            changes,
            connects,
            hash: declared::hash(source.as_bytes()),
            setup: declared::setup_hash(setups),
        })
    }
}

fn module_path(module: &str) -> ModulePath {
    format!("package::{module}")
        .parse()
        .expect("module names are literals of this file")
}

#[cfg(test)]
mod tests {
    use super::*;

    use crate::domain::model::declared;

    #[test]
    fn a_model_that_declares_connect_has_its_connect_called() {
        let grow = include_str!(concat!(
            env!("CARGO_MANIFEST_DIR"),
            "/tests/models/grow.wesl"
        ));
        let model = Model::from_source(grow, "grow").expect("grow model");
        assert!(model.connects);
        // The compiler names an item after its module: the framework's `connect` calls the
        // model's, and says it does.
        assert!(
            model.wgsl.contains("fn package_model_connect("),
            "the model's connect isn't in the shader"
        );
        assert!(
            model.wgsl.contains("CONNECTS: bool = true"),
            "the shader doesn't call connect"
        );
        let built_in = Model::load(None).expect("built-in model");
        assert!(!built_in.connects);
        assert!(!built_in.wgsl.contains("CONNECTS: bool = true"));
    }

    #[test]
    fn a_model_that_does_not_compile_is_an_error_naming_it() {
        let source = "const CHANNELS: u32 = 1u;\nfn neuron() -> u32 { return nothing; }";
        let err = Model::from_source(source, "bad.wesl").expect_err("must fail");
        assert!(err.to_string().contains("bad.wesl"), "{err}");
    }

    #[test]
    fn a_model_with_learn_is_refused() {
        assert!(declared::declares(
            "fn learn(info: SynapseInfo) -> SynapseInfo {",
            "learn"
        ));
        assert!(declared::declares("  fn  learn (\n", "learn"));
        assert!(!declared::declares(
            "// fn learn(info: SynapseInfo)",
            "learn"
        ));
        assert!(!declared::declares(
            "fn learner(a: u32) {}\nfn relearn(a: u32) {}",
            "learn"
        ));
        let source = format!(
            "{BUILT_IN}\nfn learn(info: SynapseInfo, neuron: NeuronInfo, output: u32, context: \
             SynapseContext) -> SynapseInfo {{ return info; }}\n"
        );
        let err = Model::from_source(&source, "old.wesl").expect_err("must fail");
        let err = err.to_string();
        assert!(err.contains("old.wesl"), "{err}");
        assert!(
            err.contains("`learn` is gone: return the synapse's new info from `synapse`"),
            "{err}"
        );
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
}
