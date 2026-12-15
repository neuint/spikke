//! Keeps `src/` in the shape CLAUDE.md describes ("Code organization"): the layers import only
//! from those below them, no file is longer than 300 lines, a folder's `mod.rs` is its
//! contents page, and nothing but `mod.rs` and `main.rs` declares what a folder holds.
//!
//! It reads the sources as text; nothing here runs spikke.

use std::fs;
use std::path::{Path, PathBuf};

/// The layers of `src/`, the lowest first: a file may name `crate::<layer>` only of its own
/// layer and of those before it.
const LAYERS: [&str; 5] = ["platform", "domain", "engine", "commands", "app"];

/// The most lines a source file may have.
const MAX_LINES: usize = 300;

fn source_files(dir: &Path, out: &mut Vec<PathBuf>) {
    let entries =
        fs::read_dir(dir).unwrap_or_else(|err| panic!("reading {}: {err}", dir.display()));
    for entry in entries {
        let path = entry.expect("a directory entry").path();
        if path.is_dir() {
            source_files(&path, out);
        } else if path.extension().is_some_and(|extension| extension == "rs") {
            out.push(path);
        }
    }
}

/// Every source file of the crate with its path under `src/` and its text.
fn sources() -> Vec<(String, String)> {
    let root = Path::new(env!("CARGO_MANIFEST_DIR")).join("src");
    let mut paths = Vec::new();
    source_files(&root, &mut paths);
    paths.sort();
    let mut out = Vec::new();
    for path in paths {
        let name = path
            .strip_prefix(&root)
            .expect("a path under src")
            .to_string_lossy()
            .replace('\\', "/");
        let text = fs::read_to_string(&path).expect("a source file");
        out.push((name, text));
    }
    out
}

/// The rank of the layer `name` is in or names, if it is one.
fn rank(name: &str) -> Option<usize> {
    LAYERS.iter().position(|layer| *layer == name)
}

#[test]
fn no_source_file_is_longer_than_300_lines() {
    let long: Vec<String> = sources()
        .iter()
        .filter(|(_, text)| text.lines().count() > MAX_LINES)
        .map(|(name, text)| format!("{name}: {} lines", text.lines().count()))
        .collect();
    assert!(
        long.is_empty(),
        "split these by what they do (at most {MAX_LINES} lines a file): {long:#?}"
    );
}

#[test]
fn every_file_is_in_a_layer() {
    let stray: Vec<String> = sources()
        .into_iter()
        .map(|(name, _)| name)
        .filter(|name| name != "main.rs")
        .filter(|name| rank(name.split('/').next().unwrap_or_default()).is_none())
        .collect();
    assert!(
        stray.is_empty(),
        "these belong in one of the layers {LAYERS:?}: {stray:#?}"
    );
}

#[test]
fn a_layer_names_only_itself_and_the_layers_below() {
    let mut upward = Vec::new();
    for (name, text) in sources() {
        let Some(own) = rank(name.split('/').next().unwrap_or_default()) else {
            continue;
        };
        for (index, line) in text.lines().enumerate() {
            // A comment may point anywhere: only code is held to the rule.
            let code = line.split("//").next().unwrap_or_default();
            for (at, _) in code.match_indices("crate::") {
                let named: String = code[at + "crate::".len()..]
                    .chars()
                    .take_while(|c| c.is_ascii_alphanumeric() || *c == '_')
                    .collect();
                if rank(&named).is_some_and(|other| other > own) {
                    upward.push(format!("{name}:{}: crate::{named}", index + 1));
                }
            }
        }
    }
    assert!(
        upward.is_empty(),
        "a layer may not name one above it ({LAYERS:?}, the lowest first): {upward:#?}"
    );
}

#[test]
fn a_folder_says_what_each_of_its_files_is_for() {
    let mut missing = Vec::new();
    for (name, text) in sources() {
        if !name.ends_with("mod.rs") {
            continue;
        }
        let doc: String = text
            .lines()
            .take_while(|line| line.starts_with("//!"))
            .collect::<Vec<&str>>()
            .join("\n");
        for line in text.lines() {
            let declared = line
                .strip_prefix("pub mod ")
                .or_else(|| line.strip_prefix("mod "))
                .and_then(|rest| rest.strip_suffix(';'));
            let Some(module) = declared else { continue };
            if module == "testing" || module.ends_with("_tests") {
                continue;
            }
            if !doc.contains(&format!("`{module}`")) {
                missing.push(format!("{name}: `{module}`"));
            }
        }
    }
    assert!(
        missing.is_empty(),
        "a folder's mod.rs names each of its modules in its `//!` text, with what it is for: \
         {missing:#?}"
    );
}

#[test]
fn a_mod_rs_holds_only_declarations_and_re_exports() {
    let mut logic = Vec::new();
    for (name, text) in sources() {
        if !name.ends_with("mod.rs") {
            continue;
        }
        for (index, line) in text.lines().enumerate() {
            let line = line.trim();
            let allowed = line.is_empty()
                || line.starts_with("//")
                || line.starts_with("#[cfg(test)]")
                || line.starts_with("mod ")
                || line.starts_with("pub mod ")
                || line.starts_with("pub use ")
                || line.starts_with("pub(crate) use ")
                || line.starts_with("pub(super) use ")
                // A re-export that rustfmt broke over lines.
                || line.ends_with(',')
                || line.ends_with('{')
                || line == "};";
            if !allowed {
                logic.push(format!("{name}:{}: {line}", index + 1));
            }
        }
    }
    assert!(
        logic.is_empty(),
        "a mod.rs is a folder's contents page; put this in a leaf module: {logic:#?}"
    );
}
