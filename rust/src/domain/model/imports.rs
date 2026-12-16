//! The path a model and a set-up file import the framework by: `package::core::<module>`, as
//! its files are in `shaders/core/`, so an editor resolves the imports the way the compiler
//! does. A model's own modules (`package::model`, a set-up file's `package::setup0`, …) aren't
//! in that folder.

use crate::domain::model::compile::MODULES;
use crate::domain::model::declared;

/// What a framework module's path starts with in an import.
const CORE: &str = "package::core::";

/// Refuses a source that imports a framework module by its path of before `shaders/core/`
/// (`package::structs`), with what to write instead.
pub(super) fn check(source: &str) -> Result<(), String> {
    for (name, _) in MODULES {
        let old = format!("package::{name}");
        let named = source
            .match_indices(&old)
            .any(|(at, _)| ends_name(source, at + old.len()));
        if named {
            return Err(format!(
                "the framework's modules are in `core`: import `{CORE}{name}`, not `{old}`"
            ));
        }
    }
    Ok(())
}

/// The hash a file keeps of a model's or a set-up file's source: of the source with
/// `package::core::` read as `package::`, so that a model hashes as it did before its imports
/// named the folder, and the files created with it still run with it.
pub(super) fn source_hash(source: &str) -> u64 {
    declared::hash(source.replace(CORE, "package::").as_bytes())
}

/// Whether a module name ends at byte `at` of `source`: `package::setup` names `setup`, but
/// `package::setup0` doesn't.
fn ends_name(source: &str, at: usize) -> bool {
    !source[at..]
        .chars()
        .next()
        .is_some_and(|next| next.is_ascii_alphanumeric() || next == '_')
}

#[cfg(test)]
mod tests {
    use super::*;

    use crate::domain::model::compile::Model;

    #[test]
    fn the_built_in_model_keeps_the_hash_of_before_core() {
        // What files created with the built-in model kept before the framework moved into
        // `shaders/core/`: they must still run with it.
        let model = Model::load(None).expect("built-in model");
        assert_eq!(model.hash, 0xb5dc_63db_32c7_5f7e, "{:016x}", model.hash);
    }

    #[test]
    fn a_source_hashes_the_same_with_core_in_its_imports_or_without() {
        let new = "import package::core::api::random;\nconst CHANNELS: u32 = 1u;";
        let old = "import package::api::random;\nconst CHANNELS: u32 = 1u;";
        assert_eq!(source_hash(new), declared::hash(old.as_bytes()));
        assert_ne!(source_hash(new), source_hash("const CHANNELS: u32 = 1u;"));
    }

    #[test]
    fn an_import_of_the_old_path_is_refused_with_the_new_one() {
        let err = check("import package::structs::{NeuronContext};").expect_err("old path");
        assert!(err.contains("`package::core::structs`"), "{err}");
        let err = check("import package::navigate::positionAfter;").expect_err("old path");
        assert!(err.contains("`package::core::navigate`"), "{err}");
        for fine in [
            "import package::core::structs::{NeuronContext};",
            "import package::core::navigate::positionAfter;",
            "import package::setup0::setupNeuron as setupNeuron0;",
            "import package::model::change as modelChange;",
        ] {
            assert_eq!(check(fine), Ok(()), "{fine}");
        }
    }

    #[test]
    fn a_model_with_the_old_path_does_not_compile_and_says_why() {
        let source = include_str!(concat!(env!("CARGO_MANIFEST_DIR"), "/shaders/model.wesl"))
            .replace(CORE, "package::");
        let err = Model::from_source(&source, "old.wesl").expect_err("must fail");
        let err = err.to_string();
        assert!(err.starts_with("old.wesl: "), "{err}");
        assert!(err.contains("import `package::core::"), "{err}");
    }
}
