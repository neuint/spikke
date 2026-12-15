//! Creating and opening a graph file: the advisory lock that keeps two runs off one file, and
//! the header checked before anything else is read.

use std::fs::{File, OpenOptions};
use std::os::unix::fs::FileExt;
use std::path::Path;

use rustix::fs::{self, FlockOperation};
use rustix::io::Errno;

use crate::domain::format::{HEADER_BYTES, Header, Shape, Status};
use crate::engine::graph_file::file::GraphFile;
use crate::engine::graph_file::section::Section;
use crate::platform::error;

/// Absolute file offset of `offset` within `section` of the file of `shape` at `path`, checking
/// that `len` bytes fit.
pub(super) fn locate(
    path: &Path,
    shape: Shape,
    targets: u64,
    verb: &str,
    section: Section,
    offset: u64,
    len: usize,
) -> error::Result<u64> {
    let (start, size) = match section {
        Section::Nodes => (HEADER_BYTES, shape.node_section_bytes()),
        Section::Edges => (shape.edge_section_offset(), shape.edge_section_bytes()),
        Section::Inboxes => (shape.inbox_section_offset(), shape.inbox_section_bytes()),
        Section::Targets => (shape.target_section_offset(), targets),
    };
    let fits = offset
        .checked_add(len as u64)
        .is_some_and(|end| end <= size);
    if !fits {
        return Err(format!(
            "{verb} {} section of {} at offset {offset}: {len} bytes exceed the section length \
             {size}",
            section.label(),
            path.display()
        )
        .into());
    }
    Ok(start + offset)
}

/// Whether a run needs the file to itself (to write it) or only to read it.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Access {
    Read,
    Write,
}

/// Takes a non-blocking advisory lock on `file`: shared to read, exclusive to write. It is held
/// until the file is closed, so two spikke runs never work on the same file at once.
///
/// Filesystems without `flock` (some network mounts) are used without the lock.
fn lock(file: &File, path: &Path, access: Access) -> error::Result<()> {
    let operation = match access {
        Access::Read => FlockOperation::NonBlockingLockShared,
        Access::Write => FlockOperation::NonBlockingLockExclusive,
    };
    match fs::flock(file, operation) {
        Ok(()) => Ok(()),
        Err(Errno::WOULDBLOCK) => {
            Err(format!("{} is in use by another spikke run", path.display()).into())
        }
        Err(e) if e == Errno::NOLCK || e == Errno::NOTSUP || e == Errno::OPNOTSUPP => Ok(()),
        Err(e) => Err(format!("locking {}: {e}", path.display()).into()),
    }
}

/// Reads and validates the header of `file` against its current length.
fn read_header(file: &File, path: &Path) -> error::Result<Header> {
    let shown = path.display();
    let len = file
        .metadata()
        .map_err(|e| format!("reading metadata of {shown}: {e}"))?
        .len();
    let mut bytes = [0u8; HEADER_BYTES as usize];
    file.read_exact_at(&mut bytes, 0)
        .map_err(|e| format!("reading header of {shown}: {e}"))?;
    Header::decode(&bytes, len).map_err(|e| format!("{shown}: {e}").into())
}

impl GraphFile {
    /// Creates a new file of the full size for `shape` and a `synapseTarget` section of `targets`
    /// bytes, with status `Writing`.
    ///
    /// Fails if the path exists. A file that could not be fully set up is removed again.
    pub fn create_new(path: &Path, shape: Shape, targets: u64) -> error::Result<GraphFile> {
        let shown = path.display();
        let file = OpenOptions::new()
            .read(true)
            .write(true)
            .create_new(true)
            .open(path)
            .map_err(|e| format!("creating {shown}: {e}"))?;
        let header = Header {
            shape,
            status: Status::Writing,
            tick: 0,
            targets,
        };
        let setup = lock(&file, path, Access::Write)
            .map_err(|e| e.to_string())
            .and_then(|()| {
                file.write_all_at(&header.encode(), 0)
                    .map_err(|e| format!("writing header of {shown}: {e}"))
            })
            .and_then(|()| {
                file.set_len(header.file_len())
                    .map_err(|e| format!("setting length of {shown} to {}: {e}", header.file_len()))
            })
            .and_then(|()| {
                file.sync_data()
                    .map_err(|e| format!("syncing {shown}: {e}"))
            });
        if let Err(msg) = setup {
            drop(file);
            let _ = std::fs::remove_file(path);
            return Err(msg.into());
        }
        Ok(GraphFile {
            path: path.to_path_buf(),
            file,
            shape,
            tick: 0,
            targets,
        })
    }

    /// Opens an existing complete file for reading and writing, locked against other runs.
    pub fn open(path: &Path) -> error::Result<GraphFile> {
        let file = OpenOptions::new()
            .read(true)
            .write(true)
            .open(path)
            .map_err(|e| format!("opening {}: {e}", path.display()))?;
        // Locked before the header is read: another run's "being written" status isn't ours.
        lock(&file, path, Access::Write)?;
        let header = read_header(&file, path)?;
        Ok(GraphFile {
            path: path.to_path_buf(),
            file,
            shape: header.shape,
            tick: header.tick,
            targets: header.targets,
        })
    }

    /// Opens an existing file whose node records and inboxes are about to be replaced
    /// (`spikke sync`): complete, or left "being written" by a run that died. The header must
    /// still say what the file is; its edges are kept and must be whole, which a tick never
    /// changes.
    pub fn open_for_repair(path: &Path) -> error::Result<GraphFile> {
        let shown = path.display();
        let file = OpenOptions::new()
            .read(true)
            .write(true)
            .open(path)
            .map_err(|e| format!("opening {shown}: {e}"))?;
        lock(&file, path, Access::Write)?;
        let len = file
            .metadata()
            .map_err(|e| format!("reading metadata of {shown}: {e}"))?
            .len();
        let mut bytes = [0u8; HEADER_BYTES as usize];
        file.read_exact_at(&mut bytes, 0)
            .map_err(|e| format!("reading header of {shown}: {e}"))?;
        let header = Header::decode_any_status(&bytes, len).map_err(|e| format!("{shown}: {e}"))?;
        Ok(GraphFile {
            path: path.to_path_buf(),
            file,
            shape: header.shape,
            tick: header.tick,
            targets: header.targets,
        })
    }

    /// Opens an existing complete file for reading only, under a shared lock: other readers may
    /// hold it too, and it fails while a run has the file to itself.
    pub fn open_read_only(path: &Path) -> error::Result<GraphFile> {
        let file = File::open(path).map_err(|e| format!("opening {}: {e}", path.display()))?;
        lock(&file, path, Access::Read)?;
        let header = read_header(&file, path)?;
        Ok(GraphFile {
            path: path.to_path_buf(),
            file,
            shape: header.shape,
            tick: header.tick,
            targets: header.targets,
        })
    }

    /// Reads and validates the header of the file at `path` without opening it for writing.
    /// Fails if another run has the file locked.
    pub fn check_readable(path: &Path) -> error::Result<Shape> {
        let file = File::open(path).map_err(|e| format!("opening {}: {e}", path.display()))?;
        lock(&file, path, Access::Read)?;
        Ok(read_header(&file, path)?.shape)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    use std::fs;

    use crate::engine::graph_file::testing;

    #[test]
    fn create_new_writes_header_and_full_length() {
        let dir = tempfile::tempdir().expect("tempdir");
        let path = dir.path().join("g.bin");
        let s = testing::shape();
        let _file = GraphFile::create_new(&path, s, testing::targets_of(s)).expect("create");
        let bytes = fs::read(&path).expect("read");
        assert_eq!(bytes.len() as u64, s.fixed_len() + testing::targets_of(s));
        assert_eq!(bytes[12..16], 1u32.to_le_bytes());
    }

    #[test]
    fn create_new_refuses_existing_file() {
        let dir = tempfile::tempdir().expect("tempdir");
        let path = dir.path().join("g.bin");
        GraphFile::create_new(
            &path,
            testing::shape(),
            testing::targets_of(testing::shape()),
        )
        .expect("create");
        assert!(
            GraphFile::create_new(
                &path,
                testing::shape(),
                testing::targets_of(testing::shape())
            )
            .is_err()
        );
    }

    #[test]
    fn open_refuses_interrupted_file() {
        let dir = tempfile::tempdir().expect("tempdir");
        let path = dir.path().join("g.bin");
        drop(
            GraphFile::create_new(
                &path,
                testing::shape(),
                testing::targets_of(testing::shape()),
            )
            .expect("create"),
        );
        let err = GraphFile::open(&path).expect_err("must fail");
        assert!(
            err.to_string()
                .contains("interrupted while writing this file"),
            "{err}"
        );
    }

    #[test]
    fn open_error_names_path() {
        let dir = tempfile::tempdir().expect("tempdir");
        let err = GraphFile::open(&dir.path().join("missing.bin")).expect_err("must fail");
        assert!(err.to_string().contains("missing.bin"), "{err}");
    }
}
