//! The model a network runs: the WESL module that says what a node and an edge do (see
//! `shaders/core/api.wesl`), compiled together with the framework's shaders into one WGSL module.
//!
//! The built-in model is `shaders/model.wesl`; `--model FILE` puts another file in its place.
//! Set-up files (`--setup FILE`, when a file is created) change the records the model made:
//! see `shaders/core/setup.wesl`. A model may edit any edge with `change`: see
//! `shaders/core/changing.wesl`; and add edges of its nodes' own with `connect`: see
//! `shaders/core/connecting.wesl`.
//!
//! Its modules:
//!
//! - `compile`: the model, the set-up files and the framework's shaders as one WGSL module.
//! - `generated`: the modules written here: the calls of the set-up files, of `change` and of
//!   `connect`.
//! - `declared`: what a model's source declares, and the hashes a file keeps.
//! - `imports`: the path the framework is imported by, `package::core::…`: the old one refused,
//!   and a source's hash, which sees neither it nor the names nodes and edges had before.

mod compile;
mod declared;
mod generated;
mod imports;

pub use compile::Model;
#[cfg(test)]
pub use compile::SetupSource;
