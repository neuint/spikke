//! A recording of a run: something of a range of nodes after every tick, appended to a file of
//! its own. `--record FILE` keeps the 17-byte node records, `--record-outputs FILE` the outputs
//! (what the model's `neuron` returned in the tick, a u32 each).
//!
//! The file is a 48-byte header and then one frame per tick: the records of the nodes of the
//! range, in node order. All numbers are little-endian.
//!
//! | Bytes  | Holds                                              |
//! |--------|----------------------------------------------------|
//! | 0..8   | `spikkrec`                                         |
//! | 8..12  | version of this layout, 1                          |
//! | 12..16 | bytes of a record: 17 (node records), 4 (outputs)   |
//! | 16..24 | the network id                                     |
//! | 24..32 | the first node of the range, in the whole network  |
//! | 32..40 | nodes in the range                                 |
//! | 40..48 | the tick count the first frame was taken at        |

use std::fs::{File, OpenOptions};
use std::io::{BufWriter, Write};
use std::ops::Range;
use std::path::{Path, PathBuf};

use crate::platform::error;

/// The first bytes of a recording.
pub const MAGIC: &[u8; 8] = b"spikkrec";
/// The version of the layout above.
pub const VERSION: u32 = 1;
/// Bytes of the header.
pub const HEADER_BYTES: usize = 48;

/// A recording being written.
pub struct Recorder {
    path: PathBuf,
    file: BufWriter<File>,
    range: Range<u64>,
    /// Bytes of what is kept of one node.
    record_bytes: u64,
    /// The node the next record of the current frame is of.
    next: u64,
    frames: u64,
}

impl Recorder {
    /// Creates the recording at `path` of `record_bytes` bytes for each of the nodes `range` of
    /// network `network`, from a run that starts at tick count `first_tick`. A file that is
    /// already there is never replaced.
    pub fn create(
        path: &Path,
        network: u64,
        range: Range<u64>,
        first_tick: u64,
        record_bytes: u64,
    ) -> error::Result<Recorder> {
        let shown = path.display();
        let file = OpenOptions::new()
            .write(true)
            .create_new(true)
            .open(path)
            .map_err(|e| format!("creating the recording {shown}: {e}"))?;
        let mut header = [0u8; HEADER_BYTES];
        header[0..8].copy_from_slice(MAGIC);
        header[8..12].copy_from_slice(&VERSION.to_le_bytes());
        header[12..16].copy_from_slice(&(record_bytes as u32).to_le_bytes());
        header[16..24].copy_from_slice(&network.to_le_bytes());
        header[24..32].copy_from_slice(&range.start.to_le_bytes());
        header[32..40].copy_from_slice(&(range.end - range.start).to_le_bytes());
        header[40..48].copy_from_slice(&(first_tick + 1).to_le_bytes());
        let mut file = BufWriter::new(file);
        file.write_all(&header)
            .map_err(|e| format!("writing {shown}: {e}"))?;
        Ok(Recorder {
            path: path.to_path_buf(),
            file,
            next: range.start,
            range,
            record_bytes,
            frames: 0,
        })
    }

    /// Adds to the current frame what `records`, the records from node `first_node` of the
    /// network on, hold of the range. A tick's records are given in node order, in any pieces.
    pub fn records(&mut self, first_node: u64, records: &[u8]) -> error::Result<()> {
        let size = self.record_bytes;
        let end = first_node + records.len() as u64 / size;
        let from = self.next.max(first_node);
        let to = self.range.end.min(end);
        if from >= to {
            return Ok(());
        }
        if from != self.next {
            return Err(format!(
                "recording {}: nodes {}..{from} of a tick were never given",
                self.path.display(),
                self.next
            )
            .into());
        }
        let bytes = ((from - first_node) * size) as usize..((to - first_node) * size) as usize;
        self.file
            .write_all(&records[bytes])
            .map_err(|e| format!("writing {}: {e}", self.path.display()))?;
        self.next = to;
        Ok(())
    }

    /// Makes `first_tick` the tick count the run starts at, for a run that learns it after it
    /// created the recording: the first frame is then of tick count `first_tick + 1`. Only
    /// before the first frame.
    pub fn set_first_tick(&mut self, first_tick: u64) -> error::Result<()> {
        use std::io::{Seek, SeekFrom};
        assert!(
            self.frames == 0 && self.next == self.range.start,
            "the first tick of a recording is set before its first frame"
        );
        let shown = self.path.display();
        let written = self
            .file
            .seek(SeekFrom::Start(40))
            .and_then(|_| self.file.write_all(&(first_tick + 1).to_le_bytes()));
        written.map_err(|e| format!("writing {shown}: {e}"))?;
        Ok(())
    }

    /// Ends the frame of a tick: every node of the range must have been given.
    pub fn end_tick(&mut self) -> error::Result<()> {
        if self.next != self.range.end {
            return Err(format!(
                "recording {}: nodes {}..{} of a tick were never given",
                self.path.display(),
                self.next,
                self.range.end
            )
            .into());
        }
        self.next = self.range.start;
        self.frames += 1;
        Ok(())
    }

    /// Writes what is still in memory and syncs the file. Returns the frames written.
    pub fn finish(mut self) -> error::Result<u64> {
        let shown = self.path.display();
        self.file
            .flush()
            .map_err(|e| format!("writing {shown}: {e}"))?;
        self.file
            .get_ref()
            .sync_all()
            .map_err(|e| format!("syncing {shown}: {e}"))?;
        Ok(self.frames)
    }
}

/// Parses the `FIRST..END` of `--record-nodes`: nodes `FIRST` up to, not including, `END`.
pub fn parse_range(text: &str) -> Result<Range<u64>, String> {
    let bad = || format!("--record-nodes takes FIRST..END (such as 0..100), got '{text}'");
    let (first, end) = text.split_once("..").ok_or_else(bad)?;
    let first: u64 = first.parse().map_err(|_| bad())?;
    let end: u64 = end.parse().map_err(|_| bad())?;
    if first >= end {
        return Err(format!("--record-nodes {text} holds no node"));
    }
    Ok(first..end)
}

#[cfg(test)]
mod tests {
    use super::*;

    use std::fs;

    use crate::domain::format::NODE_BYTES;

    #[test]
    fn frames_hold_the_range_whatever_the_pieces() {
        let dir = tempfile::tempdir().expect("a temporary directory");
        let path = dir.path().join("r.rec");
        let mut recorder = Recorder::create(&path, 0xAB, 3..7, 10, NODE_BYTES).expect("created");
        // Ten nodes, each record filled with its node's number, in pieces of 4, 4 and 2.
        let records: Vec<u8> = (0..10u8)
            .flat_map(|node| [node; NODE_BYTES as usize])
            .collect();
        for _ in 0..2 {
            let mut first = 0u64;
            for piece in records.chunks(4 * NODE_BYTES as usize) {
                recorder.records(first, piece).expect("in order");
                first += 4;
            }
            recorder.end_tick().expect("a whole frame");
        }
        assert_eq!(recorder.finish().expect("written"), 2);
        let bytes = fs::read(&path).expect("read");
        assert_eq!(&bytes[0..8], MAGIC);
        assert_eq!(bytes[24..32], 3u64.to_le_bytes());
        assert_eq!(bytes[32..40], 4u64.to_le_bytes());
        assert_eq!(bytes[40..48], 11u64.to_le_bytes());
        let frame = 4 * NODE_BYTES as usize;
        assert_eq!(bytes.len(), HEADER_BYTES + 2 * frame);
        let firsts: Vec<u8> = bytes[HEADER_BYTES..]
            .chunks(NODE_BYTES as usize)
            .map(|record| record[0])
            .collect();
        assert_eq!(firsts, [3, 4, 5, 6, 3, 4, 5, 6]);
        assert!(
            Recorder::create(&path, 0, 0..1, 0, NODE_BYTES).is_err(),
            "never replaced"
        );
    }

    #[test]
    fn a_frame_with_a_gap_is_an_error() {
        let dir = tempfile::tempdir().expect("a temporary directory");
        let mut recorder =
            Recorder::create(&dir.path().join("r.rec"), 0, 0..8, 0, NODE_BYTES).expect("created");
        let records = vec![0u8; 4 * NODE_BYTES as usize];
        recorder
            .records(4, &records)
            .expect_err("nodes 0..4 are missing");
        recorder.records(0, &records).expect("the first half");
        recorder.end_tick().expect_err("nodes 4..8 are missing");
    }

    #[test]
    fn parses_ranges() {
        assert_eq!(parse_range("0..100"), Ok(0..100));
        assert!(parse_range("5..5").is_err());
        assert!(parse_range("5").is_err());
        assert!(parse_range("a..9").is_err());
    }
}
