//! A network file read from disk: what it says, and where the paths it names lead.

use std::fs;
use std::path::{Path, PathBuf};

use crate::domain::manifest::{Manifest, NetworkFile, Replica};
use crate::engine::options::Options;
use crate::platform::error;

/// What the name of a network file ends with while it waits to take over a run.
const NEXT: &str = ".next";

/// A network file and the path it was read from.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct OnDisk {
    file: NetworkFile,
    path: PathBuf,
}

/// Reads the network file at `path`. An error starts with the path.
pub fn read(path: &Path) -> error::Result<OnDisk> {
    let shown = path.display();
    let text = fs::read_to_string(path).map_err(|e| format!("{shown}: {e}"))?;
    let file = NetworkFile::parse(&text).map_err(|e| format!("{shown}: {e}"))?;
    Ok(OnDisk {
        file,
        path: path.to_path_buf(),
    })
}

impl OnDisk {
    /// Everything the file says.
    #[must_use]
    pub fn file(&self) -> &NetworkFile {
        &self.file
    }

    /// The network and its run.
    #[must_use]
    pub fn manifest(&self) -> &Manifest {
        &self.file.manifest
    }

    /// Where the file is.
    #[must_use]
    pub fn path(&self) -> &Path {
        &self.path
    }

    /// `written`, a path the file names, from the folder the file is in: the same file on
    /// every machine and from any working folder.
    #[must_use]
    pub fn resolve(&self, written: &str) -> PathBuf {
        match self.path.parent() {
            Some(folder) => folder.join(written),
            None => PathBuf::from(written),
        }
    }

    /// The shard file of `shard` when nothing names one: beside the network file, `net.1of3.bin`
    /// for `net.yaml` (and for `net.yaml.next`), or `net.bin` when the network is one shard.
    #[must_use]
    pub fn default_file(&self, shard: u32) -> PathBuf {
        let name = self.path.file_name().unwrap_or_default().to_string_lossy();
        let name = name.strip_suffix(NEXT).unwrap_or(&name);
        let stem = Path::new(name).file_stem().unwrap_or_default();
        let stem = stem.to_string_lossy();
        let shards = self.manifest().shards();
        if shards == 1 {
            self.resolve(&format!("{stem}.bin"))
        } else {
            self.resolve(&format!("{stem}.{shard}of{shards}.bin"))
        }
    }

    /// The file of `shard` on this machine: `given` on the command line, else the `file` of
    /// `replica`, else the default.
    #[must_use]
    pub fn shard_file(
        &self,
        shard: u32,
        replica: Option<&Replica>,
        given: Option<&Path>,
    ) -> PathBuf {
        if let Some(given) = given {
            return given.to_path_buf();
        }
        let own = replica.and_then(|replica| self.file.own(&replica.name));
        match own.and_then(|own| own.file.as_deref()) {
            Some(written) => self.resolve(written),
            None => self.default_file(shard),
        }
    }

    /// What this machine runs with: `flags` with the file's model and set-up files and, where
    /// no flag is given, the file's delay and the adapter and the budgets of `replica`.
    #[must_use]
    pub fn options(&self, replica: Option<&Replica>, flags: &Options) -> Options {
        let mut options = flags.clone();
        options.model = self.file.model.as_deref().map(|model| self.resolve(model));
        options.setups = self
            .file
            .setups
            .iter()
            .map(|setup| self.resolve(setup))
            .collect();
        options.delay = options.delay.or(self.file.delay);
        if let Some(own) = replica.and_then(|replica| self.file.own(&replica.name)) {
            options.adapter = options.adapter.or_else(|| own.adapter.clone());
            options.ram_budget = options.ram_budget.or(own.ram_budget);
            options.gpu_budget = options.gpu_budget.or(own.gpu_budget);
        }
        options
    }
}

#[cfg(test)]
mod tests;
