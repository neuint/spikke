//! `spikke key new|show FILE`: a machine's key pair.

use std::path::Path;

use crate::platform::error;
use crate::platform::identity::Identity;

/// What `spikke key` does.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum KeyAction {
    /// Make a new key pair in a new file.
    New,
    /// Print the public key of an existing file.
    Show,
}

/// Makes a key pair in `path`, or reads the one there, and prints its public key: the line the
/// other machines put in their peers files.
pub fn key(action: KeyAction, path: &Path) -> error::Result<()> {
    let identity = match action {
        KeyAction::New => Identity::create(path)?,
        KeyAction::Show => Identity::load(path)?,
    };
    if action == KeyAction::New {
        println!(
            "wrote {}: keep it secret, it is this machine's identity",
            path.display()
        );
    }
    println!("{}", identity.public_key());
    Ok(())
}
