//! Compiles `shaders/graph.wesl` and the modules it imports into one WGSL file,
//! `$OUT_DIR/graph.wgsl`, which `chunk_processor.rs` embeds with `include_str!`. WGSL has no
//! imports; WESL is WGSL plus `import package::module::item;`.
//!
//! Also compiles `shaders/navigate_test.wesl`, the test entry points `shader_tests.rs` runs, into
//! `$OUT_DIR/navigate_test.wgsl`.

use wesl::{ModulePath, Wesl};

fn main() {
    let compiler = Wesl::new("shaders");
    for (module, artifact) in [
        ("package::graph", "graph"),
        ("package::navigate_test", "navigate_test"),
    ] {
        let root: ModulePath = module.parse().expect("a literal, valid module path");
        // Panics with the WESL error, pointing into the .wesl source, when compilation fails.
        // Also emits `rerun-if-changed` for every shader it reads.
        compiler.build_artifact(&root, artifact);
    }
}
