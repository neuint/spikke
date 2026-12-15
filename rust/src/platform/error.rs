//! The result every fallible step of spikke returns: its error is a message for the user.

/// What a step that can fail returns. The error is whatever explains the failure: it is printed
/// and ends the command, and nothing matches on its type.
pub type Result<T> = std::result::Result<T, Box<dyn std::error::Error>>;
