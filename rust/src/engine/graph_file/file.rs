//! An open graph file: its header's fields, positioned reads and writes of a section, the
//! status flag and fsync.

use std::fs::File;
use std::os::unix::fs::FileExt;
use std::path::{Path, PathBuf};

use crate::domain::format::{Header, Shape, Status, TARGETS_OFFSET, TICK_OFFSET};
use crate::engine::graph_file::open;
use crate::engine::graph_file::section::Section;
use crate::platform::error;

/// Byte offset of the status field within the header.
const STATUS_OFFSET: u64 = 12;

/// An open graph file with a validated header.
#[derive(Debug)]
pub struct GraphFile {
    pub(super) path: PathBuf,
    pub(super) file: File,
    pub(super) shape: Shape,
    /// Ticks run so far, as in the header.
    pub(super) tick: u64,
    /// Length of the `synapseTarget` section, as in the header.
    pub(super) targets: u64,
}

impl GraphFile {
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
    pub fn set_tick(&mut self, tick: u64) -> error::Result<()> {
        self.file
            .write_all_at(&tick.to_le_bytes(), TICK_OFFSET as u64)
            .map_err(|e| format!("writing the tick count of {}: {e}", self.path.display()))?;
        self.tick = tick;
        Ok(())
    }

    /// Length of the `synapseTarget` section from the header.
    #[must_use]
    pub fn targets_len(&self) -> u64 {
        self.targets
    }

    /// Length of the whole file the header implies: the fixed sections and the `synapseTarget`
    /// section.
    #[must_use]
    pub fn file_len(&self) -> u64 {
        self.shape.fixed_len() + self.targets
    }

    /// Records in the header that the `synapseTarget` section is `targets` bytes, and gives the
    /// file the length that implies. Not synced. Call it only while the status is "being
    /// written": a file whose header and length disagree is refused.
    pub fn set_targets_len(&mut self, targets: u64) -> error::Result<()> {
        let shown = self.path.display();
        let len: u64 = self.shape.fixed_len().saturating_add(targets);
        self.file
            .write_all_at(&targets.to_le_bytes(), TARGETS_OFFSET as u64)
            .map_err(|e| format!("writing the synapseTarget length of {shown}: {e}"))?;
        self.file
            .set_len(len)
            .map_err(|e| format!("setting length of {shown} to {len}: {e}"))?;
        self.targets = targets;
        Ok(())
    }

    /// Path the file was opened with.
    #[must_use]
    pub fn path(&self) -> &Path {
        &self.path
    }

    /// Rewrites the status field in the header and flushes it to disk.
    pub fn set_status(&mut self, status: Status) -> error::Result<()> {
        let shown = self.path.display();
        let bytes = Header {
            shape: self.shape,
            status,
            tick: self.tick,
            targets: self.targets,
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
    fn locate(&self, verb: &str, section: Section, offset: u64, len: usize) -> error::Result<u64> {
        open::locate(
            &self.path,
            self.shape,
            self.targets,
            verb,
            section,
            offset,
            len,
        )
    }

    /// Fills `buf` from `offset` bytes into `section`.
    pub fn read_at(&self, section: Section, offset: u64, buf: &mut [u8]) -> error::Result<()> {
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
    pub fn write_at(&mut self, section: Section, offset: u64, buf: &[u8]) -> error::Result<()> {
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
    pub fn sync(&self) -> error::Result<()> {
        self.file
            .sync_all()
            .map_err(|e| format!("syncing {}: {e}", self.path.display()))?;
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    use std::fs;

    use crate::engine::graph_file::testing;

    #[test]
    fn status_complete_then_open_round_trips_sections() {
        let dir = tempfile::tempdir().expect("tempdir");
        let path = dir.path().join("g.bin");
        let s = testing::shape();
        let mut file = GraphFile::create_new(&path, s, testing::targets_of(s)).expect("create");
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
        let inbox_end = s.fixed_len() as usize;
        assert_eq!(bytes[inbox_end - 4..inbox_end], [3; 4]);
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
    fn the_targets_section_is_the_last_and_changes_length() {
        let dir = tempfile::tempdir().expect("tempdir");
        let path = dir.path().join("g.bin");
        let s = testing::shape();
        let heads = testing::targets_of(s);
        let mut file = GraphFile::create_new(&path, s, heads).expect("create");
        assert_eq!(file.targets_len(), heads);
        file.write_at(Section::Targets, heads - 4, &[9; 4])
            .expect("last bytes of the section");
        assert!(file.write_at(Section::Targets, heads - 3, &[9; 4]).is_err());
        // Longer by two entries, then shorter again, as a run that adds and drops lists would.
        let longer = heads + 2 * crate::domain::synapse_target::entry_bytes(s.dimensions);
        file.set_targets_len(longer).expect("longer");
        assert_eq!(file.targets_len(), longer);
        assert_eq!(
            fs::metadata(&path).expect("meta").len(),
            s.fixed_len() + longer
        );
        file.write_at(Section::Targets, longer - 4, &[7; 4])
            .expect("in the new part");
        file.set_status(Status::Complete).expect("status");
        drop(file);
        let file = GraphFile::open(&path).expect("open");
        assert_eq!(file.targets_len(), longer);
        let mut buf = [0u8; 4];
        file.read_at(Section::Targets, longer - 4, &mut buf)
            .expect("read");
        assert_eq!(buf, [7; 4]);
        file.read_at(Section::Targets, heads - 4, &mut buf)
            .expect("read");
        assert_eq!(buf, [9; 4]);
    }

    #[test]
    fn write_past_section_end_is_an_error() {
        let dir = tempfile::tempdir().expect("tempdir");
        let path = dir.path().join("g.bin");
        let s = testing::shape();
        let mut file = GraphFile::create_new(&path, s, testing::targets_of(s)).expect("create");
        let err = file
            .write_at(Section::Nodes, s.node_section_bytes() - 4, &[0; 8])
            .expect_err("must fail");
        assert!(err.to_string().contains("g.bin"), "{err}");
        let mut buf = [0u8; 8];
        assert!(
            file.read_at(Section::Edges, s.edge_section_bytes() - 4, &mut buf)
                .is_err()
        );
        assert_eq!(
            fs::metadata(&path).expect("meta").len(),
            s.fixed_len() + testing::targets_of(s)
        );
    }
}
