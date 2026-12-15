//! Sliced reads and writes of a section, with a progress bar, stopping before a slice on
//! Ctrl-C.

use crate::engine::graph_file::{GraphFile, Section};
use crate::platform::error;
use crate::platform::interrupt::Interrupt;
use crate::platform::progress::Progress;

/// Host-side reads and writes inside a chunk go in slices of this many bytes (64 MiB), so the
/// progress bars move and Ctrl-C is noticed at least once per slice. Slices are read into and
/// written from the chunk buffers, so they cost no extra memory.
pub const IO_SLICE_BYTES: usize = 64 << 20;

/// Whether a sliced read or write went through or stopped on Ctrl-C.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Transfer {
    Complete,
    Stopped,
}

/// Fills `buf` from `offset` bytes into `section`, `slice_bytes` at a time, advancing `bar` per
/// slice and stopping before a slice if Ctrl-C was pressed.
pub fn read_slices(
    file: &GraphFile,
    section: Section,
    offset: u64,
    buf: &mut [u8],
    slice_bytes: usize,
    bar: Option<&Progress>,
    interrupt: &Interrupt,
) -> error::Result<Transfer> {
    let mut at = offset;
    for slice in buf.chunks_mut(slice_bytes) {
        if interrupt.is_set() {
            return Ok(Transfer::Stopped);
        }
        file.read_at(section, at, slice)?;
        at += slice.len() as u64;
        if let Some(bar) = bar {
            bar.advance(slice.len() as u64);
        }
    }
    Ok(Transfer::Complete)
}

/// Writes `buf` at `offset` bytes into `section`, `slice_bytes` at a time, advancing `bar` per
/// slice and stopping before a slice if Ctrl-C was pressed.
pub(super) fn write_slices(
    file: &mut GraphFile,
    section: Section,
    offset: u64,
    buf: &[u8],
    slice_bytes: usize,
    bar: Option<&Progress>,
    interrupt: &Interrupt,
) -> error::Result<Transfer> {
    let mut at = offset;
    for slice in buf.chunks(slice_bytes) {
        if interrupt.is_set() {
            return Ok(Transfer::Stopped);
        }
        file.write_at(section, at, slice)?;
        at += slice.len() as u64;
        if let Some(bar) = bar {
            bar.advance(slice.len() as u64);
        }
    }
    Ok(Transfer::Complete)
}

#[cfg(test)]
mod tests {
    use super::*;

    use std::fs;

    use crate::engine::testing::{self, HEADER};
    use crate::platform::progress::Phase;
    use crate::platform::size;

    #[test]
    fn sliced_reads_and_writes_cover_every_byte() {
        let dir = tempfile::tempdir().expect("tempdir");
        let path = dir.path().join("g.bin");
        let shape = testing::shape();
        let mut file = GraphFile::create_new(
            &path,
            shape,
            crate::domain::synapse_target::heads_bytes(shape.nodes),
        )
        .expect("create");
        let interrupt = Interrupt::without_handler();
        let bar = Progress::start(Phase::Writing, 23);
        let data = testing::pattern(23, 3);

        // 23 bytes in slices of 5: four whole slices and a 3-byte tail.
        let written = write_slices(
            &mut file,
            Section::Edges,
            12,
            &data,
            5,
            Some(&bar),
            &interrupt,
        );
        assert_eq!(written.expect("write"), Transfer::Complete);
        let mut back = vec![0u8; 23];
        let read = read_slices(&file, Section::Edges, 12, &mut back, 7, None, &interrupt);
        assert_eq!(read.expect("read"), Transfer::Complete);

        assert_eq!(back, data);
        let bytes = fs::read(&path).expect("read file");
        let at = size::to_usize(shape.edge_section_offset()) + 12;
        assert!(bytes[at..at + 23] == data[..], "slices landed elsewhere");
        assert!(
            bytes[at - 1] == 0 && bytes[at + 23] == 0,
            "wrote past the range"
        );
    }

    #[test]
    fn sliced_transfer_stops_before_a_slice_on_ctrl_c() {
        let dir = tempfile::tempdir().expect("tempdir");
        let path = dir.path().join("g.bin");
        let shape = testing::shape();
        let mut file = GraphFile::create_new(
            &path,
            shape,
            crate::domain::synapse_target::heads_bytes(shape.nodes),
        )
        .expect("create");
        let interrupt = Interrupt::without_handler();
        interrupt.set_for_test();
        let bar = Progress::start(Phase::Writing, 23);

        let bar = Some(&bar);
        let written = write_slices(&mut file, Section::Nodes, 0, &[1; 23], 5, bar, &interrupt);
        assert_eq!(written.expect("write"), Transfer::Stopped);
        let mut back = vec![0u8; 23];
        let read = read_slices(&file, Section::Nodes, 0, &mut back, 5, None, &interrupt);
        assert_eq!(read.expect("read"), Transfer::Stopped);
        let bytes = fs::read(&path).expect("read file");
        assert!(
            bytes[HEADER..HEADER + 23].iter().all(|&b| b == 0),
            "a slice was written"
        );
    }
}
