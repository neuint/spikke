//! The records of a batch from its bytes; one that isn't four whole sections is refused.

use crate::commands::replica::batch::encode;
use crate::commands::replica::batch::records::{
    BY_EDIT, BatchRecords, CONNECT_RECORD_BYTES, DESTINATION_RECORD_BYTES, EDIT_RECORD_BYTES,
    SETS_DESTINATION, SETS_INFO, SIGNAL_RECORD_BYTES,
};
use crate::domain::edit::Edit;
use crate::domain::synapse_target::{Connect, DestinationChange};
use crate::engine::chunk_processor::Incoming;

/// The change of destination of a record. `None` if the record has flags it can't have, or a
/// synapse's own result names who asked: one change has one record.
fn decode_destination(record: &[u8; DESTINATION_RECORD_BYTES]) -> Option<DestinationChange> {
    let mut reader = Reader(record);
    let source = u64::from_le_bytes(reader.take()?);
    let index = u32::from_le_bytes(reader.take()?);
    let [flags] = reader.take::<1>()?;
    let requester = u64::from_le_bytes(reader.take()?);
    let k = u32::from_le_bytes(reader.take()?);
    let destination = u64::from_le_bytes(reader.take()?);
    let by = match flags {
        BY_EDIT => Some((requester, k)),
        0 if (requester, k) == (0, 0) => None,
        _ => return None,
    };
    Some(DestinationChange {
        source,
        index,
        by,
        destination,
    })
}

/// The edit of an edit record. `None` if the record has flags it can't have, or a value it
/// doesn't set isn't zeros: one edit has one record.
fn decode_edit(record: &[u8; EDIT_RECORD_BYTES]) -> Option<Edit> {
    let mut reader = Reader(record);
    let source = u64::from_le_bytes(reader.take()?);
    let index = u32::from_le_bytes(reader.take()?);
    let requester = u64::from_le_bytes(reader.take()?);
    let k = u32::from_le_bytes(reader.take()?);
    let [flags] = reader.take::<1>()?;
    let info: [u8; 5] = reader.take()?;
    let destination = u64::from_le_bytes(reader.take()?);
    if flags & !(SETS_INFO | SETS_DESTINATION) != 0 {
        return None;
    }
    let info = (flags & SETS_INFO != 0).then_some(info);
    let destination = (flags & SETS_DESTINATION != 0).then_some(destination);
    let edit = Edit {
        source,
        index,
        requester,
        k,
        info,
        destination,
    };
    let mut again: Vec<u8> = Vec::with_capacity(EDIT_RECORD_BYTES);
    encode::encode_edit(&edit, &mut again);
    (again == record).then_some(edit)
}

/// Reads fixed-size pieces off the front of a slice.
struct Reader<'a>(&'a [u8]);

impl Reader<'_> {
    fn take<const N: usize>(&mut self) -> Option<[u8; N]> {
        let (head, rest) = self.0.split_first_chunk::<N>()?;
        self.0 = rest;
        Some(*head)
    }

    /// The next `count` records of `size` bytes each.
    fn records(&mut self, count: u32, size: usize) -> Option<&[u8]> {
        let length = usize::try_from(count).ok()?.checked_mul(size)?;
        let (head, rest) = self.0.split_at_checked(length)?;
        self.0 = rest;
        Some(head)
    }
}

/// The records of a batch (see [`batches_of`]). `None` if the bytes aren't the four sections,
/// whole.
pub fn records_of(batch: &[u8]) -> Option<BatchRecords> {
    let mut reader = Reader(batch);
    let count = u32::from_le_bytes(reader.take()?);
    let signals = reader
        .records(count, SIGNAL_RECORD_BYTES)?
        .chunks_exact(SIGNAL_RECORD_BYTES)
        .map(|record| {
            let word =
                |at: usize| u32::from_le_bytes(record[at..at + 4].try_into().expect("4 bytes"));
            Incoming {
                node: word(0),
                channel: word(4),
                amount: word(8) as i32,
            }
        })
        .collect();
    let count = u32::from_le_bytes(reader.take()?);
    let mut edits: Vec<Edit> = Vec::new();
    for record in reader
        .records(count, EDIT_RECORD_BYTES)?
        .chunks_exact(EDIT_RECORD_BYTES)
    {
        edits.push(decode_edit(record.try_into().expect("a whole record"))?);
    }
    let count = u32::from_le_bytes(reader.take()?);
    let records = reader.records(count, DESTINATION_RECORD_BYTES)?;
    let mut destinations: Vec<DestinationChange> = Vec::with_capacity(count as usize);
    for record in records.chunks_exact(DESTINATION_RECORD_BYTES) {
        destinations.push(decode_destination(
            record.try_into().expect("a whole record"),
        )?);
    }
    let count = u32::from_le_bytes(reader.take()?);
    let connects: Vec<Connect> = reader
        .records(count, CONNECT_RECORD_BYTES)?
        .chunks_exact(CONNECT_RECORD_BYTES)
        .map(|record| {
            let word =
                |at: usize| u64::from_le_bytes(record[at..at + 8].try_into().expect("8 bytes"));
            Connect {
                source: word(0),
                to: word(8),
            }
        })
        .collect();
    reader.0.is_empty().then_some(BatchRecords {
        signals,
        edits,
        destinations,
        connects,
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    use crate::commands::replica::batch::taken;
    use crate::commands::replica::batch::testing::{self, EDGES};
    use crate::domain::format::{Dimensions, Shape, Shard};

    #[test]
    fn a_batch_with_a_truncated_or_odd_list_section_is_refused() {
        let ranges = [0..25, 25..50];
        let destinations = [
            DestinationChange {
                source: 30,
                index: 1,
                by: None,
                destination: 4,
            },
            DestinationChange {
                source: 3,
                index: 0,
                by: Some((27, 1)),
                destination: 40,
            },
        ];
        let connects = [Connect { source: 26, to: 10 }];
        let batches =
            testing::batches_of_changes(&[], Vec::new(), &destinations, &connects, &ranges)
                .expect("batches");
        let whole = &batches[0];
        assert!(records_of(whole).is_some());
        // Cut anywhere, or with a byte more, it is no batch.
        for cut in 0..whole.len() {
            assert!(records_of(&whole[..cut]).is_none(), "cut at {cut}");
        }
        assert!(records_of(&[whole.as_slice(), &[0]].concat()).is_none());
        // A count past the bytes there are, in either new section.
        let destinations_at = 8;
        let connects_at = destinations_at + 4 + 2 * DESTINATION_RECORD_BYTES;
        for at in [destinations_at, connects_at] {
            let mut odd = whole.clone();
            odd[at..at + 4].copy_from_slice(&u32::MAX.to_le_bytes());
            assert!(records_of(&odd).is_none(), "count at {at}");
        }
        // A change with flags it can't have, or a synapse's own result that names who asked.
        let first = destinations_at + 4;
        let flags = first + 12;
        let mut odd = whole.clone();
        odd[flags] = 2;
        assert!(records_of(&odd).is_none(), "flags");
        let mut odd = whole.clone();
        assert_eq!(odd[flags], 1, "the first change is the edit, by source");
        let own = first + DESTINATION_RECORD_BYTES;
        assert_eq!(odd[own + 12], 0, "the second is a synapse's own result");
        odd[own + 13] = 1;
        assert!(records_of(&odd).is_none(), "a requester of its own result");

        // What decodes is still checked against the shards before a barrier uses it.
        let shape = |index| {
            let dimensions = Dimensions::try_new(&[50]).unwrap();
            Shape::try_new_shard(dimensions, 2, Shard::try_new(index, 2).unwrap(), 3)
                .expect("shape")
        };
        let records = |batch: &[u8]| records_of(batch).expect("whole records");
        let taken = [(1, records(&batches[0]))];
        let (changes, added) =
            taken::list_changes(Vec::from(taken), shape(0), &ranges).expect("from the right shard");
        let changes: Vec<DestinationChange> = changes.in_order(EDGES).collect();
        assert_eq!(changes, [destinations[1], destinations[0]]);
        assert_eq!(added, connects);
        // From shard 0, these are changes it can't have made.
        let taken = [(0, records(&batches[0]))];
        assert!(taken::list_changes(Vec::from(taken), shape(0), &ranges).is_err());
        // A connect into another shard than the one that takes it.
        let taken = [(1, records(&batches[0]))];
        assert!(taken::list_changes(Vec::from(taken), shape(1), &ranges).is_err());
        // A synapse that doesn't exist, or a destination outside the space. A tick can't name
        // the first (an own result is the synapse's index in the space), so the record is
        // changed after.
        let one = |change: DestinationChange| {
            testing::batches_of_changes(&[], Vec::new(), &[change], &[], &ranges).expect("batches")
        };
        let mut no_synapse = one(destinations[0]).swap_remove(0);
        no_synapse[first + 8..first + 12].copy_from_slice(&2u32.to_le_bytes());
        let outside = one(DestinationChange {
            destination: 50,
            ..destinations[0]
        })
        .swap_remove(0);
        for bad in [no_synapse, outside] {
            let taken = [(1, records(&bad))];
            assert!(taken::list_changes(Vec::from(taken), shape(0), &ranges).is_err());
        }
    }
}
