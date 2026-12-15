//! The model a network runs: the WESL module that says what a neuron and a synapse do (see
//! `shaders/api.wesl`), compiled together with the framework's shaders into one WGSL module.
//!
//! The built-in model is `shaders/model.wesl`; `--model FILE` puts another file in its place.
//! Set-up files (`--setup FILE`, when a file is created) change the records the model made:
//! see `shaders/setup.wesl`. A model may edit any synapse with `change`: see
//! `shaders/changing.wesl`; and add synapses of its neurons' own with `connect`: see
//! `shaders/connecting.wesl`.
//!
//! Its modules:
//!
//! - `compile`: the model, the set-up files and the framework's shaders as one WGSL module.
//! - `generated`: the modules written here: the calls of the set-up files, of `change` and of
//!   `connect`.
//! - `declared`: what a model's source declares, and the hashes a file keeps.

mod compile;
mod declared;
mod generated;

pub use compile::Model;
#[cfg(test)]
pub use compile::SetupSource;
