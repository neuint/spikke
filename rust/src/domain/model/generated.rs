//! The modules written here for a model: the one that calls its set-up files in order, and
//! those that call its `change` and `connect`.

use std::fmt::Write as _;

use crate::domain::model::compile::SetupSource;
use crate::domain::model::declared;
use crate::platform::error;

/// The `setup` module of a file created with `setups`: each of its two functions passes the
/// record through those of the set-up files that declare it, in their order.
pub(super) fn setup_module(setups: &[SetupSource]) -> error::Result<String> {
    let mut module = String::from(
        "import package::core::structs::{Neuron, NeuronContext, Synapse, SynapseContext};\n",
    );
    let mut bodies = [String::new(), String::new()];
    for (k, setup) in setups.iter().enumerate() {
        let mut found = false;
        for (body, function) in bodies.iter_mut().zip(["setupNeuron", "setupSynapse"]) {
            if declared::declares(&setup.source, function) {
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

/// The `changing` module of a model that declares `change` and `CHANGES = changes`: the model's
/// `change`, and its `CHANGES` as the host read it, so the shader and the host size the edit
/// outbox alike.
pub(super) fn changing_module(changes: u32) -> String {
    format!(
        "import package::core::structs::{{NeuronContext, NeuronInfo, SynapseChange}};\nimport \
         package::model::change as modelChange;\n\nconst CHANGES: u32 = {changes}u;\n\nfn \
         change(info: NeuronInfo, output: u32, context: NeuronContext, k: u32) -> SynapseChange \
         {{\n    return modelChange(info, output, context, k);\n}}\n"
    )
}

/// The `connecting` module of a model that declares `connect`: the model's, with `CONNECTS` set,
/// so the shader calls it and the host reads what it asks for.
pub(super) const CONNECTING_MODULE: &str = "import package::core::structs::{Connection, NeuronContext, \
                                 NeuronInfo};\nimport package::model::connect as \
                                 modelConnect;\n\nconst CONNECTS: bool = true;\n\nfn \
                                 connect(info: NeuronInfo, output: u32, context: NeuronContext) \
                                 -> Connection {\n    return modelConnect(info, output, \
                                 context);\n}\n";

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn set_up_files_are_chained_in_their_order() {
        let neurons = SetupSource {
            name: "a.wesl".into(),
            source:
                "import package::core::structs::{Neuron, NeuronContext};\nfn setupNeuron(neuron: \
                     Neuron, context: NeuronContext) -> Neuron { return Neuron(neuron.version + \
                     1u, neuron.info); }"
                    .into(),
        };
        let both = SetupSource {
            name: "b.wesl".into(),
            source: "import package::core::structs::{Neuron, NeuronContext, Synapse, \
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
}
