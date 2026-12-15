//! What a replica's entry of a network file says of its own machine: where its shard file and
//! its key are, where it listens and what it runs with. Nothing here is what replicas must
//! agree on.

use crate::domain::manifest::reading;
use crate::domain::manifest::yaml::Entry;
use crate::platform::error;
use crate::platform::link;
use crate::platform::size;

/// What a replica's machine runs with, where its entry says: a flag of the command line wins.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Own {
    /// Its shard file: a path, from the folder of the network file.
    pub file: Option<String>,
    /// The file of its key pair: a path like `file`. Only the machine that is this replica has
    /// it.
    pub identity: Option<String>,
    /// `host:port` it listens on, when that isn't the address the others reach it at.
    pub listen: Option<String>,
    /// Part of the adapter line `spikke info` prints, to pick that adapter.
    pub adapter: Option<String>,
    /// Host memory to use, in bytes.
    pub ram_budget: Option<u64>,
    /// GPU memory per chunk, in bytes.
    pub gpu_budget: Option<u64>,
}

impl Own {
    /// What the `entries` of a replica say of its machine.
    pub(super) fn read(entries: &[Entry]) -> error::Result<Own> {
        Ok(Own {
            file: said(entries, "file")?,
            identity: said(entries, "identity")?,
            listen: listen(entries)?,
            adapter: said(entries, "adapter")?,
            ram_budget: budget(entries, "ram-budget")?,
            gpu_budget: budget(entries, "gpu-budget")?,
        })
    }
}

/// The value of `key`, if the replica has it.
fn said(entries: &[Entry], key: &str) -> error::Result<Option<String>> {
    reading::find(entries, key)
        .map(|entry| reading::filled(entry).map(str::to_string))
        .transpose()
}

/// Where the replica listens, if its entry says: `HOST:PORT`.
fn listen(entries: &[Entry]) -> error::Result<Option<String>> {
    let Some(entry) = reading::find(entries, "listen") else {
        return Ok(None);
    };
    let written = reading::text(entry)?;
    if !link::is_address(written) {
        return Err(format!(
            "line {}: listen is HOST:PORT, like 0.0.0.0:7701, got '{written}'",
            entry.line
        )
        .into());
    }
    Ok(Some(written.to_string()))
}

/// The size under `key`, as a flag takes it (`48G`), if the replica has it.
fn budget(entries: &[Entry], key: &str) -> error::Result<Option<u64>> {
    let Some(entry) = reading::find(entries, key) else {
        return Ok(None);
    };
    let bytes = size::parse(reading::text(entry)?)
        .map_err(|e| format!("line {}: {key}: {e}", entry.line))?;
    Ok(Some(bytes))
}
