//! Who takes part in a run: the manifest that holds for each tick, and the link.

use std::sync::Arc;

use crate::domain::manifest::Manifest;
use crate::platform::hash;
use crate::platform::link::Link;

/// Who takes part in a run: its manifest, and the link that accepts exactly its replicas.
pub struct Members {
    pub(super) manifest: Arc<Manifest>,
    pub(super) hash: String,
    pub link: Link,
    /// The manifest the run went by before tick `manifest.from`, if this replica knows it:
    /// the ticks before are judged by it.
    previous: Option<Arc<Manifest>>,
}

impl Members {
    pub fn new(manifest: Manifest, link: Link, previous: Option<Arc<Manifest>>) -> Members {
        Members {
            hash: hash::hex(&manifest.hash()),
            manifest: Arc::new(manifest),
            link,
            previous,
        }
    }

    /// The manifest that holds for tick `tick`.
    pub fn manifest_at(&self, tick: u64) -> &Manifest {
        match &self.previous {
            Some(previous) if tick < self.manifest.from => previous,
            _ => &self.manifest,
        }
    }
}
