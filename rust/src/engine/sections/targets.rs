//! The `synapseTarget` section between a file and RAM: read and checked before a run plans,
//! and written back where it changed.

use std::ops::Range;

use crate::domain::synapse_target::SynapseTargets;
use crate::engine::graph_file::{GraphFile, Section};
use crate::engine::sections::slices::{self, IO_SLICE_BYTES, Transfer};
use crate::platform::error;
use crate::platform::interrupt::Interrupt;
use crate::platform::size;

/// Writes `targets`, the `synapseTarget` section of the new `file`, in slices of
/// [`IO_SLICE_BYTES`]. It comes first, so a Ctrl-C after the last chunk is written finds the
/// file whole.
pub fn write_targets(
    file: &mut GraphFile,
    targets: &SynapseTargets,
    interrupt: &Interrupt,
) -> error::Result<()> {
    let written = slices::write_slices(
        file,
        Section::Targets,
        0,
        targets.as_bytes(),
        IO_SLICE_BYTES,
        None,
        interrupt,
    )?;
    if written == Transfer::Stopped {
        return Err(format!("interrupted: {} was not created", file.path().display()).into());
    }
    Ok(())
}

/// Reads the `synapseTarget` section of `file` and checks it (`SynapseTargets::from_bytes`): a
/// damaged one is an error, before anything is written. `None` when a Ctrl-C stopped it,
/// between two slices. The section is read into room for `capacity` bytes, the most a run
/// plans for it (`plan::lists_bound`), so no barrier copies it to grow it; 0 for none.
pub fn read_targets(
    file: &GraphFile,
    capacity: u64,
    interrupt: &Interrupt,
) -> error::Result<Option<SynapseTargets>> {
    let mut bytes: Vec<u8> = Vec::with_capacity(size::to_usize(capacity.max(file.targets_len())));
    bytes.resize(size::to_usize(file.targets_len()), 0);
    let read = slices::read_slices(
        file,
        Section::Targets,
        0,
        &mut bytes,
        IO_SLICE_BYTES,
        None,
        interrupt,
    )?;
    if read == Transfer::Stopped {
        return Ok(None);
    }
    let targets = SynapseTargets::from_bytes(file.shape(), bytes).map_err(|err| {
        format!(
            "{}: its synapseTarget section is damaged: {err}",
            file.path().display()
        )
    })?;
    Ok(Some(targets))
}

/// Writes `targets` over the `synapseTarget` section of `file`, with the length the header and
/// the file take from it, if it changed since it was read or last written: else the file holds
/// it already, and nothing is written. Only while `file` is "being written". Not stopped by
/// Ctrl-C.
pub fn save_targets(file: &mut GraphFile, targets: &mut SynapseTargets) -> error::Result<()> {
    if !targets.is_changed() {
        return Ok(());
    }
    file.set_targets_len(targets.used_bytes())?;
    let mut at = 0u64;
    for slice in targets.as_bytes().chunks(IO_SLICE_BYTES) {
        file.write_at(Section::Targets, at, slice)?;
        at += slice.len() as u64;
    }
    targets.set_written();
    Ok(())
}

/// Writes the bytes `written` of `targets` (from [`move_lists`]) into the `synapseTarget` section
/// of `file`, overlapping and adjacent ranges in one write, and the length the header and the
/// file take from it when it changed: what a barrier changed, the whole section only when it
/// compacted it (the file is shorter then). Then the file holds the lists as they are. Only while
/// `file` is "being written". Not stopped by Ctrl-C.
pub fn write_list_changes(
    file: &mut GraphFile,
    targets: &mut SynapseTargets,
    written: &[Range<u64>],
) -> error::Result<()> {
    if written.is_empty() {
        return Ok(());
    }
    let used = targets.used_bytes();
    if used != file.targets_len() {
        file.set_targets_len(used)?;
    }
    let mut ranges: Vec<Range<u64>> = written.to_vec();
    ranges.sort_unstable_by_key(|range| range.start);
    let mut joined: Vec<Range<u64>> = Vec::with_capacity(ranges.len());
    for range in ranges {
        match joined.last_mut() {
            Some(last) if range.start <= last.end => last.end = last.end.max(range.end),
            _ => joined.push(range),
        }
    }
    let bytes = targets.as_bytes();
    for range in joined {
        let mut at = range.start;
        for slice in bytes[size::to_usize_range(&range)].chunks(IO_SLICE_BYTES) {
            file.write_at(Section::Targets, at, slice)?;
            at += slice.len() as u64;
        }
    }
    targets.set_written();
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    use std::fs;

    use crate::domain::synapse_target::{self, Moves, OwnMove};
    use crate::engine::testing;
    use crate::platform::size;

    /// `save_targets` writes nothing while the lists are as read, and a section that changed
    /// whole, with the longer length in the header and the file: `read_targets` gives it back.
    #[test]
    fn save_targets_writes_lists_that_changed() {
        let dir = tempfile::tempdir().expect("tempdir");
        let path = dir.path().join("g.bin");
        let shape = testing::shape();
        let mut created = SynapseTargets::new(shape);
        created.append(3, &shape.dimensions.position(7), 1);
        let mut file = GraphFile::create_new(&path, shape, created.used_bytes()).expect("create");
        let never = Interrupt::without_handler();
        file.write_at(Section::Targets, 0, created.as_bytes())
            .expect("write the section");
        let mut targets = read_targets(&file, 0, &never)
            .expect("read")
            .expect("not stopped");
        assert!(targets == created && !targets.is_changed());
        // Unchanged: not a byte is written, even over bytes that differ.
        file.write_at(Section::Targets, 0, &[0xFF; 8])
            .expect("write");
        save_targets(&mut file, &mut targets).expect("save");
        let mut first = [0u8; 8];
        file.read_at(Section::Targets, 0, &mut first).expect("read");
        assert_eq!(first, [0xFF; 8]);
        // Changed: the section is written whole, and grows the file.
        targets.append(3, &shape.dimensions.position(9), 0);
        save_targets(&mut file, &mut targets).expect("save");
        assert!(!targets.is_changed());
        assert_eq!(file.targets_len(), targets.used_bytes());
        let len = fs::metadata(&path).expect("metadata").len();
        assert_eq!(len, shape.fixed_len() + targets.used_bytes());
        let again = read_targets(&file, 0, &never)
            .expect("read")
            .expect("not stopped");
        assert!(again == targets, "the lists written");
    }

    /// What a barrier changed of the lists goes into the file, and only that: the file's lists
    /// are then the host's, with the longer length in the header and the file.
    #[test]
    fn write_list_changes_writes_what_moved() {
        let dir = tempfile::tempdir().expect("tempdir");
        let path = dir.path().join("g.bin");
        let shape = testing::shape();
        let mut targets = SynapseTargets::new(shape);
        let at = |index: u64| shape.dimensions.position(index);
        targets.append(3, &at(7), 1);
        targets.append(9, &at(8), 0);
        let mut file = GraphFile::create_new(&path, shape, targets.used_bytes()).expect("create");
        file.write_at(Section::Targets, 0, targets.as_bytes())
            .expect("write the section");
        targets.set_written();
        // Bytes no change names keep what the file holds, even where it isn't the host's.
        let heads = synapse_target::heads_bytes(shape.nodes);
        file.write_at(Section::Targets, 100, &[0xEE; 4])
            .expect("write");
        let edges = shape.edges_per_node;
        let moved = Moves::new(vec![OwnMove::new(7, 1, edges, 9)], Vec::new());
        let written = targets.apply_barrier(&moved, &[]).written(&targets);
        write_list_changes(&mut file, &mut targets, &written).expect("write");
        let entry = synapse_target::entry_bytes(shape.dimensions);
        assert!(!targets.is_changed());
        assert_eq!(file.targets_len(), heads + 3 * entry);
        let mut bytes = vec![0u8; size::to_usize(file.targets_len())];
        file.read_at(Section::Targets, 0, &mut bytes).expect("read");
        let mut expected = targets.as_bytes().to_vec();
        expected[100..104].copy_from_slice(&[0xEE; 4]);
        assert_eq!(bytes, expected);
        let len = fs::metadata(&path).expect("metadata").len();
        assert_eq!(len, shape.fixed_len() + targets.used_bytes());
        // Nothing written for no change.
        write_list_changes(&mut file, &mut targets, &[]).expect("write nothing");
    }

    /// A barrier that compacts the lists writes the whole section, and the file gets the
    /// shorter length: it then holds the host's lists, byte for byte.
    #[test]
    fn write_list_changes_writes_a_compacted_section_whole() {
        let dir = tempfile::tempdir().expect("tempdir");
        let path = dir.path().join("g.bin");
        let shape = testing::shape();
        let mut targets = SynapseTargets::new(shape);
        let at = |index: u64| shape.dimensions.position(index);
        targets.append(3, &at(7), 1);
        targets.append(9, &at(8), 0);
        let mut file = GraphFile::create_new(&path, shape, targets.used_bytes()).expect("create");
        file.write_at(Section::Targets, 0, targets.as_bytes())
            .expect("write the section");
        targets.set_written();
        let edges = shape.edges_per_node;
        let move_to = |source: u64, index: u32, destination: u64| {
            Moves::new(
                vec![OwnMove::new(source, index, edges, destination)],
                Vec::new(),
            )
        };
        let heads = synapse_target::heads_bytes(shape.nodes);
        let entry = synapse_target::entry_bytes(shape.dimensions);
        let barriers = [
            (move_to(7, 1, 9), heads + 3 * entry),
            (move_to(7, 1, 3), heads + 4 * entry),
            // Three holes outweigh the two entries in use.
            (move_to(8, 0, 3), heads + 2 * entry),
        ];
        for (change, length) in barriers {
            let written = targets.apply_barrier(&change, &[]).written(&targets);
            write_list_changes(&mut file, &mut targets, &written).expect("write");
            assert_eq!(file.targets_len(), length);
        }
        assert_eq!(targets.holes_bytes(), 0);
        let mut bytes = vec![0u8; size::to_usize(file.targets_len())];
        file.read_at(Section::Targets, 0, &mut bytes).expect("read");
        assert_eq!(bytes, targets.as_bytes());
        let len = fs::metadata(&path).expect("metadata").len();
        assert_eq!(len, shape.fixed_len() + heads + 2 * entry);
    }
}
