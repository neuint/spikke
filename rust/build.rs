//! Compiles `shaders/core/graph.wesl` and the modules it imports into one WGSL file,
//! `$OUT_DIR/graph.wgsl`, which `engine/chunk_processor` embeds with `include_str!`. WGSL has no
//! imports; WESL is WGSL plus `import package::module::item;`, where the module path is the file's
//! path under `shaders/` (`package::core::structs` is `shaders/core/structs.wesl`).
//!
//! Also compiles `shaders/core/navigate_test.wesl`, the test entry points `engine/shader_tests`
//! runs, into `$OUT_DIR/navigate_test.wgsl`.
//!
//! Also writes `$OUT_DIR/web_assets.rs`: the files of the web application's production build
//! (`../web/build`, made by `npm run build` in `web/`), for `commands/monitor/web_assets.rs` to
//! embed. Without a build the list is empty and `spikke monitor` serves a page that says how to
//! make one.

use std::env;
use std::fmt::Write as _;
use std::fs;
use std::path::{Path, PathBuf};

use wesl::{ModulePath, Wesl};

/// The web application's production build, relative to this crate.
const WEB_BUILD: &str = "../web/build";

fn main() {
    let compiler = Wesl::new("shaders");
    for (module, artifact) in [
        ("package::core::graph", "graph"),
        ("package::core::navigate_test", "navigate_test"),
    ] {
        let root: ModulePath = module.parse().expect("a literal, valid module path");
        // Panics with the WESL error, pointing into the .wesl source, when compilation fails.
        // Also emits `rerun-if-changed` for every shader it reads.
        compiler.build_artifact(&root, artifact);
    }
    embed_web_build();
}

/// Writes the list of `(served path, bytes)` pairs of every file under [`WEB_BUILD`].
fn embed_web_build() {
    // Cargo rescans the whole folder; when it doesn't exist yet, its appearance is a change too.
    println!("cargo:rerun-if-changed={WEB_BUILD}");
    let root = Path::new(WEB_BUILD);
    let mut files: Vec<PathBuf> = Vec::new();
    collect_files(root, &mut files);
    files.sort();

    let mut source = String::from("pub static ASSETS: &[(&str, &[u8])] = &[\n");
    for file in &files {
        let served = file
            .strip_prefix(root)
            .expect("collected under the root")
            .to_str()
            .expect("the web build uses UTF-8 file names")
            .replace('\\', "/");
        let absolute = fs::canonicalize(file).expect("a file that was just listed");
        writeln!(source, "    ({served:?}, include_bytes!({absolute:?})),")
            .expect("writing to a String can't fail");
    }
    source.push_str("];\n");

    let out = PathBuf::from(env::var_os("OUT_DIR").expect("cargo sets OUT_DIR"));
    fs::write(out.join("web_assets.rs"), source).expect("writing into OUT_DIR");
}

/// Adds every file under `folder` to `files`; a folder that can't be read adds nothing.
fn collect_files(folder: &Path, files: &mut Vec<PathBuf>) {
    let Ok(entries) = fs::read_dir(folder) else {
        return;
    };
    for entry in entries.flatten() {
        let path = entry.path();
        if path.is_dir() {
            collect_files(&path, files);
        } else {
            files.push(path);
        }
    }
}
