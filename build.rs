//! Compiles `shaders/graph.wesl` and the modules it imports into one WGSL file,
//! `$OUT_DIR/graph.wgsl`, which `chunk_processor.rs` embeds with `include_str!`. WGSL has no
//! imports; WESL is WGSL plus `import package::module::item;`.

use wesl::{ModulePath, Wesl};

fn main() {
    let root: ModulePath = "package::graph"
        .parse()
        .expect("a literal, valid module path");
    // Panics with the WESL error, pointing into the .wesl source, when compilation fails. Also
    // emits `rerun-if-changed` for every shader it reads.
    Wesl::new("shaders").build_artifact(&root, "graph");
}
