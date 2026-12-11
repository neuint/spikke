//! Positioned reads and writes of a graph file's sections and status flag.
//!
//! Offsets passed to [`GraphFile::read_at`] and [`GraphFile::write_at`] are relative to the start
//! of a section. Unix only (`FileExt`).

use std::fs::{File, OpenOptions};
use std::os::unix::fs::FileExt;
use std::path::{Path, PathBuf};

use rustix::fs::{self, FlockOperation};
use rustix::io::Errno;

use crate::format::{HEADER_BYTES, Header, Shape, Status, TICK_OFFSET};
use crate::gpu;

/// Byte offset of the status field within the header.
const STATUS_OFFSET: u64 = 12;

/// One of the three data sections of a graph file.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Section {
    /// The node records.
    Nodes,
    /// The edge records.
    Edges,
    /// What the nodes were sent and haven't read yet: `channels` `i32` values per node.
    Inboxes,
}

impl Section {
    fn label(self) -> &'static str {
        match self {
            Section::Nodes => "node",
            Section::Edges => "edge",
            Section::Inboxes => "inbox",
        }
    }
}

/// An open graph file with a validated header.
#[derive(Debug)]
pub struct GraphFile {
    path: PathBuf,
    file: File,
    shape: Shape,
    /// Ticks run so far, as in the header.
    tick: u64,
}

/// Absolute file offset of `offset` within `section` of the file of `shape` at `path`, checking
/// that `len` bytes fit.
fn locate(
    path: &Path,
    shape: Shape,
    verb: &str,
    section: Section,
    offset: u64,
    len: usize,
) -> gpu::Result<u64> {
    let (start, size) = match section {
        Section::Nodes => (HEADER_BYTES, shape.node_section_bytes()),
        Section::Edges => (shape.edge_section_offset(), shape.edge_section_bytes()),
        Section::Inboxes => (shape.inbox_section_offset(), shape.inbox_section_bytes()),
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
fn lock(file: &File, path: &Path, access: Access) -> gpu::Result<()> {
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
fn read_header(file: &File, path: &Path) -> gpu::Result<Header> {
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
    /// Creates a new file of the full size for `shape`, with status `Writing`.
    ///
    /// Fails if the path exists. A file that could not be fully set up is removed again.
    pub fn create_new(path: &Path, shape: Shape) -> gpu::Result<GraphFile> {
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
        };
        let setup = lock(&file, path, Access::Write)
            .map_err(|e| e.to_string())
            .and_then(|()| {
                file.write_all_at(&header.encode(), 0)
                    .map_err(|e| format!("writing header of {shown}: {e}"))
            })
            .and_then(|()| {
                file.set_len(shape.file_len())
                    .map_err(|e| format!("setting length of {shown} to {}: {e}", shape.file_len()))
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
        })
    }

    /// Opens an existing complete file for reading and writing, locked against other runs.
    pub fn open(path: &Path) -> gpu::Result<GraphFile> {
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
        })
    }

    /// Opens an existing file whose node records and inboxes are about to be replaced
    /// (`spikke sync`): complete, or left "being written" by a run that died. The header must
    /// still say what the file is; its edges are kept and must be whole, which a tick never
    /// changes.
    pub fn open_for_repair(path: &Path) -> gpu::Result<GraphFile> {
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
        })
    }

    /// Opens an existing complete file for reading only, under a shared lock: other readers may
    /// hold it too, and it fails while a run has the file to itself.
    pub fn open_read_only(path: &Path) -> gpu::Result<GraphFile> {
        let file = File::open(path).map_err(|e| format!("opening {}: {e}", path.display()))?;
        lock(&file, path, Access::Read)?;
        let header = read_header(&file, path)?;
        Ok(GraphFile {
            path: path.to_path_buf(),
            file,
            shape: header.shape,
            tick: header.tick,
        })
    }

    /// Reads and validates the header of the file at `path` without opening it for writing.
    /// Fails if another run has the file locked.
    pub fn check_readable(path: &Path) -> gpu::Result<Shape> {
        let file = File::open(path).map_err(|e| format!("opening {}: {e}", path.display()))?;
        lock(&file, path, Access::Read)?;
        Ok(read_header(&file, path)?.shape)
    }

    /// Graph dimensions from the header.
    #[must_use]
    pub fn shape(&self) -> Shape {
        self.shape
    }

    /// Ticks run so far.
    #[must_use]
    pub fn tick(&self) -> u64 {
        self.tick
    }

    /// Records in the header that `tick` ticks have run. Not synced: [`GraphFile::sync`] and the
    /// status change that follow a run's writes carry it to disk.
    pub fn set_tick(&mut self, tick: u64) -> gpu::Result<()> {
        self.file
            .write_all_at(&tick.to_le_bytes(), TICK_OFFSET as u64)
            .map_err(|e| format!("writing the tick count of {}: {e}", self.path.display()))?;
        self.tick = tick;
        Ok(())
    }

    /// Path the file was opened with.
    #[must_use]
    pub fn path(&self) -> &Path {
        &self.path
    }

    /// Rewrites the status field in the header and flushes it to disk.
    pub fn set_status(&mut self, status: Status) -> gpu::Result<()> {
        let shown = self.path.display();
        let bytes = Header {
            shape: self.shape,
            status,
            tick: self.tick,
        }
        .encode();
        self.file
            .write_all_at(&bytes[12..16], STATUS_OFFSET)
            .map_err(|e| format!("writing status of {shown}: {e}"))?;
        self.file
            .sync_data()
            .map_err(|e| format!("syncing {shown}: {e}"))?;
        Ok(())
    }

    /// Absolute file offset of `offset` within `section`, checking that `len` bytes fit.
    fn locate(&self, verb: &str, section: Section, offset: u64, len: usize) -> gpu::Result<u64> {
        locate(&self.path, self.shape, verb, section, offset, len)
    }

    /// Fills `buf` from `offset` bytes into `section`.
    pub fn read_at(&self, section: Section, offset: u64, buf: &mut [u8]) -> gpu::Result<()> {
        let at = self.locate("reading", section, offset, buf.len())?;
        self.file.read_exact_at(buf, at).map_err(|e| {
            format!(
                "reading {} section of {} at offset {offset}: {e}",
                section.label(),
                self.path.display()
            )
        })?;
        Ok(())
    }

    /// Writes `buf` at `offset` bytes into `section`; never extends the file.
    pub fn write_at(&mut self, section: Section, offset: u64, buf: &[u8]) -> gpu::Result<()> {
        let at = self.locate("writing", section, offset, buf.len())?;
        self.file.write_all_at(buf, at).map_err(|e| {
            format!(
                "writing {} section of {} at offset {offset}: {e}",
                section.label(),
                self.path.display()
            )
        })?;
        Ok(())
    }

    /// Flushes data and metadata to disk.
    pub fn sync(&self) -> gpu::Result<()> {
        self.file
            .sync_all()
            .map_err(|e| format!("syncing {}: {e}", self.path.display()))?;
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::format::{Dimensions, Shape};
    use std::fs;

    fn shape() -> Shape {
        Shape::try_new(Dimensions::try_new(&[7, 11, 13]).unwrap(), 3).expect("valid shape")
    }

    #[test]
    fn create_new_writes_header_and_full_length() {
        let dir = tempfile::tempdir().expect("tempdir");
        let path = dir.path().join("g.bin");
        let s = shape();
        let _file = GraphFile::create_new(&path, s).expect("create");
        let bytes = fs::read(&path).expect("read");
        assert_eq!(bytes.len() as u64, s.file_len());
        assert_eq!(bytes[12..16], 1u32.to_le_bytes());
    }

    #[test]
    fn create_new_refuses_existing_file() {
        let dir = tempfile::tempdir().expect("tempdir");
        let path = dir.path().join("g.bin");
        GraphFile::create_new(&path, shape()).expect("create");
        assert!(GraphFile::create_new(&path, shape()).is_err());
    }

    #[test]
    fn status_complete_then_open_round_trips_sections() {
        let dir = tempfile::tempdir().expect("tempdir");
        let path = dir.path().join("g.bin");
        let s = shape();
        let mut file = GraphFile::create_new(&path, s).expect("create");
        file.write_at(Section::Nodes, 12, &[1; 12]).expect("nodes");
        file.write_at(Section::Edges, 14, &[2; 14]).expect("edges");
        // The last four bytes of the file: the last node's inbox.
        let last = s.inbox_section_bytes() - 4;
        file.write_at(Section::Inboxes, last, &[3; 4])
            .expect("inboxes");
        file.set_tick(41).expect("tick");
        file.set_status(Status::Complete).expect("status");
        drop(file);
        let bytes = fs::read(&path).expect("read");
        assert_eq!(bytes[bytes.len() - 4..], [3; 4]);
        assert_eq!(bytes[80..88], 41u64.to_le_bytes());

        assert_eq!(GraphFile::check_readable(&path).expect("check"), s);
        let file = GraphFile::open(&path).expect("open");
        assert_eq!(file.shape(), s);
        assert_eq!(file.path(), path.as_path());
        assert_eq!(file.tick(), 41);
        let mut buf = [0u8; 4];
        file.read_at(Section::Inboxes, last, &mut buf)
            .expect("read");
        assert_eq!(buf, [3; 4]);
        assert!(file.read_at(Section::Inboxes, last + 1, &mut buf).is_err());
        let mut buf = [0u8; 12];
        file.read_at(Section::Nodes, 12, &mut buf).expect("read");
        assert_eq!(buf, [1; 12]);
        let mut buf = [0u8; 14];
        file.read_at(Section::Edges, 14, &mut buf).expect("read");
        assert_eq!(buf, [2; 14]);
        file.sync().expect("sync");
    }

    #[test]
    fn open_refuses_interrupted_file() {
        let dir = tempfile::tempdir().expect("tempdir");
        let path = dir.path().join("g.bin");
        drop(GraphFile::create_new(&path, shape()).expect("create"));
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

    #[test]
    fn write_past_section_end_is_an_error() {
        let dir = tempfile::tempdir().expect("tempdir");
        let path = dir.path().join("g.bin");
        let s = shape();
        let mut file = GraphFile::create_new(&path, s).expect("create");
        let err = file
            .write_at(Section::Nodes, s.node_section_bytes() - 4, &[0; 8])
            .expect_err("must fail");
        assert!(err.to_string().contains("g.bin"), "{err}");
        let mut buf = [0u8; 8];
        assert!(
            file.read_at(Section::Edges, s.edge_section_bytes() - 4, &mut buf)
                .is_err()
        );
        assert_eq!(fs::metadata(&path).expect("meta").len(), s.file_len());
    }
}
