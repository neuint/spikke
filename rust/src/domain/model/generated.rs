//! The modules written here for a model: the one that calls its set-up files in order, and
//! those that call its `change` and `connect`.

use std::fmt::Write as _;

use crate::domain::model::compile::SetupSource;
use crate::domain::model::declared;
use crate::platform::error;

/// The `setup` module of a file created with `setups`: each of its two functions passes the
/// record through those of the set-up files that declare it, in their order.
pub(super) fn setup_module(setups: &[SetupSource]) -> error::Result<String> {
    let mut module =
        String::from("import package::core::structs::{Node, NodeContext, Edge, EdgeContext};\n");
    let mut bodies = [String::new(), String::new()];
    for (k, setup) in setups.iter().enumerate() {
        let mut found = false;
        for (body, function) in bodies.iter_mut().zip(["setupNode", "setupEdge"]) {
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
                "{}: a set-up file declares `fn setupNode(node: Node, context: \
                 NodeContext) -> Node`, `fn setupEdge(edge: Edge, context: \
                 EdgeContext) -> Edge`, or both",
                setup.name
            )
            .into());
        }
    }
    let [nodes, edges] = bodies;
    write!(
        module,
        "\nfn setupNode(node: Node, context: NodeContext) -> Node {{\n    var made = \
         node;\n{nodes}    return made;\n}}\n\nfn setupEdge(edge: Edge, context: \
         EdgeContext) -> Edge {{\n    var made = edge;\n{edges}    return made;\n}}\n"
    )
    .expect("writing to a String can't fail");
    Ok(module)
}

/// The `changing` module of a model that declares `change` and `CHANGES = changes`: the model's
/// `change`, and its `CHANGES` as the host read it, so the shader and the host size the edit
/// outbox alike.
pub(super) fn changing_module(changes: u32) -> String {
    format!(
        "import package::core::structs::{{NodeContext, NodeInfo, EdgeChange}};\nimport \
         package::model::change as modelChange;\n\nconst CHANGES: u32 = {changes}u;\n\nfn \
         change(info: NodeInfo, output: u32, context: NodeContext, k: u32) -> EdgeChange \
         {{\n    return modelChange(info, output, context, k);\n}}\n"
    )
}

/// The `connecting` module of a model that declares `connect`: the model's, with `CONNECTS` set,
/// so the shader calls it and the host reads what it asks for.
pub(super) const CONNECTING_MODULE: &str = "import package::core::structs::{Connection, NodeContext, \
                                 NodeInfo};\nimport package::model::connect as \
                                 modelConnect;\n\nconst CONNECTS: bool = true;\n\nfn \
                                 connect(info: NodeInfo, output: u32, context: NodeContext) \
                                 -> Connection {\n    return modelConnect(info, output, \
                                 context);\n}\n";

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn set_up_files_are_chained_in_their_order() {
        let nodes = SetupSource {
            name: "a.wesl".into(),
            source: "import package::core::structs::{Node, NodeContext};\nfn setupNode(node: \
                     Node, context: NodeContext) -> Node { return Node(node.version + \
                     1u, node.info); }"
                .into(),
        };
        let both = SetupSource {
            name: "b.wesl".into(),
            source: "import package::core::structs::{Node, NodeContext, Edge, \
                     EdgeContext};\nfn setupNode(node: Node, context: NodeContext) -> \
                     Node { return node; }\nfn setupEdge(edge: Edge, context: \
                     EdgeContext) -> Edge { return edge; }"
                .into(),
        };
        let module = setup_module(&[nodes, both]).expect("module");
        let first = module
            .find("made = setupNode0(made")
            .expect("the first file's call");
        let second = module
            .find("made = setupNode1(made")
            .expect("the second file's call");
        assert!(first < second, "{module}");
        assert!(module.contains("made = setupEdge1(made"), "{module}");
        assert!(!module.contains("setupEdge0"), "{module}");

        let empty = SetupSource {
            name: "none.wesl".into(),
            source: "// nothing".into(),
        };
        let err = setup_module(&[empty]).expect_err("must fail");
        assert!(err.to_string().contains("none.wesl"), "{err}");
    }
}
