//! What a run of one file starts with: the model the file was created with, the GPU and the
//! plan.

use std::path::Path;

use crate::domain::format::Shape;
use crate::domain::model::Model;
use crate::domain::plan::{self, Asks, Budgets, Plan};
use crate::domain::synapse_target::ListSizes;
use crate::engine::options::Options;
use crate::engine::planning::budgets;
use crate::engine::planning::one_file;
use crate::engine::report;
use crate::platform::error;
use crate::platform::gpu::Gpu;

/// The GPU and the plan for one run.
pub struct Setup {
    pub gpu: Gpu,
    pub budgets: Budgets,
    pub plan: Plan,
    /// The most bytes the section of the lists may take in the run (see [`section_cap`]).
    pub section_cap: u64,
    pub model: Model,
}

impl Setup {
    /// Resolves the budgets on `gpu` and plans the chunks for `shape`, which `model` runs, with
    /// the lists `lists` and barriers `barrier` (see [`plan_file`]).
    pub fn try_new(
        gpu: Gpu,
        shape: Shape,
        model: Model,
        lists: &ListSizes,
        barrier: &plan::Barrier,
        options: &Options,
    ) -> error::Result<Setup> {
        let limits = gpu.plan_limits();
        let asks = Asks::from(&model);
        let (plan, budgets) = one_file::plan_file(shape, asks, lists, barrier, &limits, options)?;
        Ok(Setup {
            gpu,
            budgets,
            plan,
            section_cap: budgets::section_cap(lists.section_bytes()),
            model,
        })
    }

    /// Prints the GPU, the graph size, the model with the `tick` the network is at, and the
    /// chosen tier and chunking.
    pub fn print(&self, path: &Path, shape: Shape, options: &Options, tick: u64) {
        println!("Using {}", self.gpu.describe());
        report::print_graph(path, shape);
        report::print_model(shape, options, tick);
        report::print_plan(&self.plan, &self.budgets, shape);
    }
}

/// Loads the model named in `options` and checks that it is the one the graph in `path`, of
/// `shape`, was created with.
pub fn load_model_of(path: &Path, shape: Shape, options: &Options) -> error::Result<Model> {
    let model = Model::load(options.model.as_deref())?;
    if model.hash == shape.model && model.channels == shape.channels {
        return Ok(model);
    }
    let given = match &options.model {
        Some(model) => format!("{} is another one", model.display()),
        None => "the built-in model is another one: pass its file with --model, or name it under \
                 model in the network file"
            .to_string(),
    };
    Err(format!(
        "{} was created with the model {:016x} ({} inbox values per node); {given} ({:016x}, {})",
        path.display(),
        shape.model,
        shape.channels,
        model.hash,
        model.channels
    )
    .into())
}
