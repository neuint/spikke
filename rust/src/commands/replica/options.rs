//! How a process takes part in a run of replicas: the network file and which replica of it
//! this machine is, and the check that its file is the shard the network file gives it.

use std::fs;
use std::path::{Path, PathBuf};

use crate::domain::format::Shape;
use crate::domain::manifest::{Manifest, NetworkFile, Replica};
use crate::engine::network_file::{self, OwnReplica, Selection};
use crate::engine::options::Options;
use crate::platform::error;

/// How a process takes part in a run of replicas (`run NETWORK [FILE]`, `sync NETWORK [FILE]`).
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct ReplicaOptions {
    /// The run's network file.
    pub network: PathBuf,
    /// The shard file, when the command line names one in place of where the network file
    /// says.
    pub file: Option<PathBuf>,
    /// Which replica of the file this machine is (`--shard`, `--replica`, `--identity`).
    pub selection: Selection,
    /// `host:port` to listen on (`--listen`), in place of what the network file says.
    pub listen: Option<String>,
}

impl ReplicaOptions {
    /// Refuses what only a replica takes, for a network file that lists none, whose run is
    /// every shard in one process: a shard file, which replica this is, where it listens.
    pub fn check_one_process(&self) -> error::Result<()> {
        let selection = &self.selection;
        let named = selection.shard.is_some()
            || selection.replica.is_some()
            || selection.identity.is_some();
        if self.file.is_some() || named || self.listen.is_some() {
            return Err(format!(
                "{} lists no replicas, so it runs every shard in this process from the files \
                 beside it: FILE, --shard, --replica, --identity and --listen only apply to a \
                 replica (try --help)",
                self.network.display()
            )
            .into());
        }
        Ok(())
    }
}

/// The manifest a run went by before `manifest`, which takes over at a tick: the file beside
/// it without the `.next` its name ends with, where the other machines of the run have it too.
/// `None` when there is no such file: then every tick is judged by `manifest`.
pub(super) fn previous_manifest(path: &Path, manifest: &Manifest) -> Option<Manifest> {
    let before = path.to_str()?.strip_suffix(".next")?;
    if manifest.from == 0 {
        return None;
    }
    let text = fs::read_to_string(before).ok()?;
    let previous = NetworkFile::parse(&text).ok()?.manifest;
    previous.same_network(manifest).then_some(previous)
}

/// Reads the network file and finds in it the replica this machine is, with its key, its shard
/// file and what it runs with: `flags`, then what its entry says. Refuses a shard file that
/// isn't there, with the command that makes it.
pub(super) fn load(
    replica: &ReplicaOptions,
    flags: &Options,
) -> error::Result<(Manifest, OwnReplica)> {
    let on_disk = network_file::read(&replica.network)?;
    let own = on_disk.own_replica(
        &replica.selection,
        replica.file.as_deref(),
        replica.listen.as_deref(),
        flags,
    )?;
    if fs::symlink_metadata(&own.file).is_err() {
        return Err(format!(
            "{} is not there: it is the file of replica '{}', shard {} of {}. Create it with: \
             spikke create {} --replica {}",
            own.file.display(),
            own.replica.name,
            own.replica.shard,
            replica.network.display(),
            replica.network.display(),
            own.replica.name
        )
        .into());
    }
    Ok((on_disk.manifest().clone(), own))
}

/// Checks that the graph of `shape` in `path` is the shard the manifest gives the replica: of
/// its network, its space and its edges, and holding the nodes the manifest gives that shard.
pub(super) fn check_shard(
    path: &Path,
    shape: Shape,
    manifest: &Manifest,
    own: &Replica,
) -> error::Result<()> {
    let shown = path.display();
    if shape.network != manifest.network {
        return Err(format!(
            "{shown} is of network {:016x}, and the network file describes network {:016x}",
            shape.network, manifest.network
        )
        .into());
    }
    if shape.shard.count() != manifest.shards() || shape.shard.index() != own.shard {
        return Err(format!(
            "{shown} is shard {} and the network file makes '{}' a replica of shard {}/{}",
            shape.shard,
            own.name,
            own.shard,
            manifest.shards()
        )
        .into());
    }
    if shape.dimensions != manifest.dimensions || shape.edges_per_node != manifest.edges_per_node {
        return Err(format!(
            "{shown} is of a {} space with {} edge(s) per node, and the network file describes a {} \
             space with {}",
            shape.dimensions, shape.edges_per_node, manifest.dimensions, manifest.edges_per_node
        )
        .into());
    }
    let given = &manifest.ranges()[own.shard as usize];
    let held = shape.first_node..shape.first_node + shape.nodes;
    if held != *given {
        return Err(format!(
            "{shown} holds nodes {}..{} and the network file gives shard {} the nodes {}..{}: the \
             file was created for another split of the network",
            held.start, held.end, own.shard, given.start, given.end
        )
        .into());
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    use crate::domain::format::Shard;
    use crate::platform::hash;

    #[test]
    fn a_file_must_be_the_shard_the_manifest_describes() {
        let key = format!("ed25519:{}", hash::hex(&[1; 32]));
        let text = |shards: &str| {
            format!(
                "network: 9\nspace: 7x11x13\nedges: 3\nshards: {shards}\nreplicas:\n  \
                 - {{name: 0a, shard: 0, address: \"a:1\", key: \"{key}\"}}\n"
            )
        };
        let read = |text: String| NetworkFile::parse(&text).expect("a network file").manifest;
        let equal = read(text("1").replace("shards: 1", "shards: [{}]"));
        let own = equal.replica_named("0a").expect("0a").clone();
        let path = Path::new("p0.bin");
        let whole = equal.shape(0).expect("a shape");
        assert!(check_shard(path, whole, &equal, &own).is_ok());
        let refused = |shape: Shape, manifest: &Manifest| {
            check_shard(path, shape, manifest, &own)
                .unwrap_err()
                .to_string()
        };
        // A file of the equal split against a file that gives shard 0 another size.
        let sized = format!(
            "network: 9\nspace: 7x11x13\nedges: 3\nshards: [{{neurons: 900}}, {{}}, {{}}]\n\
             replicas:\n{}",
            ["0a", "1a", "2a"]
                .iter()
                .enumerate()
                .map(|(k, name)| format!(
                    "  - {{name: {name}, shard: {k}, address: \"a:{k}\", key: \"ed25519:{}\"}}\n",
                    hash::hex(&[k as u8 + 1; 32])
                ))
                .collect::<String>()
        );
        let sized = read(sized);
        let third = Shard::try_new(0, 3).expect("a shard");
        let part = Shape::try_new_shard(sized.dimensions, 3, third, 9).expect("a shape");
        let err = refused(part, &sized);
        assert!(err.contains("0..333") && err.contains("0..900"), "{err}");
        assert!(check_shard(path, sized.shape(0).expect("a shape"), &sized, &own).is_ok());
        // Another network, another shard count, other edges.
        let other = Shape::try_new_part(whole.dimensions, 3, whole.shard, 0..1001, 8);
        assert!(refused(other.expect("a shape"), &equal).contains("of network"));
        assert!(refused(whole, &sized).contains("is shard 0/1"));
        let edges = Shape::try_new_part(whole.dimensions, 4, whole.shard, 0..1001, 9);
        assert!(refused(edges.expect("a shape"), &equal).contains("edge(s) per node"));
    }
}
