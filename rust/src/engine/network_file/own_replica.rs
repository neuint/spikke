//! Which replica of a network file this machine is, and what it runs with.

use std::path::{Path, PathBuf};

use crate::domain::manifest::Replica;
use crate::engine::network_file::on_disk::OnDisk;
use crate::engine::network_file::selection::Selection;
use crate::engine::options::Options;
use crate::platform::error;
use crate::platform::identity::Identity;

/// The replica a machine is in a run, with what is its own.
pub struct OwnReplica {
    /// The replica, as the network file lists it.
    pub replica: Replica,
    /// Its key pair: the one whose public key the file lists for it.
    pub identity: Identity,
    /// Its shard file.
    pub file: PathBuf,
    /// `host:port` to listen on, when it isn't the replica's address.
    pub listen: Option<String>,
    /// What it runs with: the flags, then what its entry says, and the file's model.
    pub options: Options,
}

impl OnDisk {
    /// The replica this machine is: the one whose key `selection`'s identity proves, else the
    /// one it names, else the only replica of its shard. `file` and `listen` are what the
    /// command line gives in place of the entry's `file` and `listen`, and `flags` come before
    /// its adapter and budgets. The key file is the command line's, else the entry's
    /// `identity`, and must hold the key the file lists for the replica. An error starts with
    /// the network file's path.
    pub fn own_replica(
        &self,
        selection: &Selection,
        file: Option<&Path>,
        listen: Option<&str>,
        flags: &Options,
    ) -> error::Result<OwnReplica> {
        let shown = self.path().display();
        let manifest = self.manifest();
        if manifest.replicas.is_empty() {
            return Err(format!(
                "{shown} lists no replicas: a run needs the replicas of every shard, under \
                 'replicas'"
            )
            .into());
        }
        let given = match &selection.identity {
            Some(path) => Some((path.clone(), Identity::load(path)?)),
            None => None,
        };
        let key = given.as_ref().map(|(_, identity)| identity.public_key());
        if let (Some(key), Some((path, _))) = (&key, &given)
            && manifest.replica_with(key).is_none()
        {
            return Err(format!(
                "{shown} lists no replica with the key of {} ({key})",
                path.display()
            )
            .into());
        }
        let found = manifest
            .find_replica(key.as_ref(), selection.replica.as_deref(), selection.shard)
            .map_err(|e| format!("{shown}: {e}"))?;
        let Some(replica) = found else {
            return Err(self.unsaid(selection.shard).into());
        };
        let own = self.file().own(&replica.name);
        let (key_file, identity) = match given {
            Some(given) => given,
            None => {
                let written = own.and_then(|own| own.identity.as_deref()).ok_or_else(|| {
                    format!(
                        "{shown} gives replica '{}' no identity, the file of its key pair: add \
                         it to the replica's entry, or pass --identity FILE",
                        replica.name
                    )
                })?;
                let path = self.resolve(written);
                let identity = Identity::load(&path)?;
                (path, identity)
            }
        };
        if identity.public_key() != replica.key {
            return Err(format!(
                "{shown}: {} holds the key {}, and replica '{}' is listed with {}",
                key_file.display(),
                identity.public_key(),
                replica.name,
                replica.key
            )
            .into());
        }
        // A run applies no set-up file: they made the records, once.
        let mut options = self.options(Some(replica), flags);
        options.setups.clear();
        Ok(OwnReplica {
            replica: replica.clone(),
            identity,
            file: self.shard_file(replica.shard, Some(replica), file),
            listen: listen
                .map(str::to_string)
                .or_else(|| own.and_then(|own| own.listen.clone())),
            options,
        })
    }

    /// What to say when nothing names one replica: `shard` was given and has several, or
    /// nothing was given.
    fn unsaid(&self, shard: Option<u32>) -> String {
        let shown = self.path().display();
        match shard {
            Some(shard) => {
                let names: Vec<&str> = self
                    .manifest()
                    .group(shard)
                    .map(|replica| replica.name.as_str())
                    .collect();
                format!(
                    "{shown} lists {} replicas of shard {shard} ({}): say which one this \
                     machine is with --replica NAME or --identity FILE",
                    names.len(),
                    names.join(", ")
                )
            }
            None => format!(
                "which replica of {shown} is this machine? Say it with --shard K, --replica \
                 NAME or --identity FILE"
            ),
        }
    }
}

#[cfg(test)]
mod tests;
