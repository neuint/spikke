//! Tests of `encode`.

use super::*;

use crate::commands::replica::batch::decode;
use crate::commands::replica::batch::records::BatchRecords;
use crate::commands::replica::batch::testing;
use crate::domain::format::Shard;

#[test]
fn batches_are_summed_sorted_and_local_to_the_receiving_shard() {
    // A 10 × 10 space in four equal shards; the batches are those of shard 1.
    let ranges: Vec<Range<u64>> = vec![0..25, 25..50, 50..75, 75..100];
    assert_eq!(ranges[1], Shard::try_new(1, 4).unwrap().nodes(100));
    let signal = |to, channel, amount| Sent {
        to,
        channel,
        amount,
    };
    let sent = [
        signal(80, 0, 5),
        signal(3, 1, 2),
        signal(80, 0, -7),
        signal(76, 0, 1),
        signal(3, 0, 9),
        signal(74, 0, i32::MAX),
        signal(74, 0, 1),
    ];
    let batches =
        testing::batches_of_changes(&sent, Vec::new(), &[], &[], &ranges).expect("batches");
    let records: Vec<Vec<(u32, u32, i32)>> = batches
        .iter()
        .map(|batch| {
            decode::records_of(batch)
                .expect("whole records")
                .signals
                .iter()
                .map(|r| (r.node, r.channel, r.amount))
                .collect()
        })
        .collect();
    assert_eq!(records[0], [(3, 0, 9), (3, 1, 2)]);
    assert!(records[1].is_empty());
    assert_eq!(records[2], [(24, 0, i32::MIN)]);
    assert_eq!(records[3], [(1, 0, 1), (5, 0, -2)]);
    // The order the GPU sent them in doesn't show.
    let mut reversed = sent;
    reversed.reverse();
    assert_eq!(
        testing::batches_of_changes(&reversed, Vec::new(), &[], &[], &ranges).expect("batches"),
        batches
    );
    assert!(
        testing::batches_of_changes(&[signal(100, 0, 1)], Vec::new(), &[], &[], &ranges).is_err()
    );
    assert!(decode::records_of(&[0u8; 13]).is_none());
}

#[test]
fn batches_carry_edits_in_order() {
    let ranges = [0..25, 25..50, 50..75, 75..100];
    let signal = |to, channel, amount| Sent {
        to,
        channel,
        amount,
    };
    let edit = |source, index, requester, k, info, destination| Edit {
        source,
        index,
        requester,
        k,
        info,
        destination,
    };
    let sent = [signal(80, 0, 5), signal(3, 1, 2), signal(80, 0, 1)];
    let edits = [
        edit(80, 1, 3, 0, Some([1, 2, 3, 4, 5]), None),
        edit(80, 0, 9, 1, None, Some(42)),
        edit(10, 2, 60, 0, Some([9; 5]), None),
        edit(80, 0, 9, 0, Some([0; 5]), Some(u64::from(u32::MAX) + 7)),
        edit(30, 0, 30, 1, None, None),
    ];
    let batches =
        testing::batches_of_changes(&sent, edits.to_vec(), &[], &[], &ranges).expect("batches");
    // The signals and the edits in any order give the same bytes.
    let mut sent_backwards = sent;
    sent_backwards.reverse();
    let mut edits_jumbled = edits.to_vec();
    edits_jumbled.reverse();
    edits_jumbled.swap(0, 3);
    let again = testing::batches_of_changes(&sent_backwards, edits_jumbled, &[], &[], &ranges)
        .expect("batches");
    assert_eq!(again, batches);
    // Each section starts with its count, also when it is empty.
    assert_eq!(batches[2], EMPTY_BATCH);
    assert_eq!(batches[1].len(), EMPTY_BATCH.len() + EDIT_RECORD_BYTES);
    assert_eq!(batches[1][..4], [0; 4]);
    assert_eq!(batches[1][4..8], 1u32.to_le_bytes());
    let records: Vec<BatchRecords> = batches
        .iter()
        .map(|batch| decode::records_of(batch).expect("whole records"))
        .collect();
    let signals = |shard: usize| -> Vec<(u32, u32, i32)> {
        let records = &records[shard].signals;
        records
            .iter()
            .map(|r| (r.node, r.channel, r.amount))
            .collect()
    };
    assert_eq!(signals(0), [(3, 1, 2)]);
    assert!(signals(1).is_empty() && signals(2).is_empty());
    assert_eq!(signals(3), [(5, 0, 6)]);
    assert_eq!(records[0].edits, [edits[2].clone()]);
    assert_eq!(records[1].edits, [edits[4].clone()]);
    assert!(records[2].edits.is_empty());
    // In the order they are applied in: by synapse, then by who asked.
    assert_eq!(
        records[3].edits,
        [edits[3].clone(), edits[1].clone(), edits[0].clone()]
    );
    // An edit to a node of no shard has no batch to go in.
    let away = edit(100, 0, 0, 0, None, None);
    assert!(testing::batches_of_changes(&[], vec![away], &[], &[], &ranges).is_err());
    // Bytes that aren't the four sections whole are no batch.
    let whole = &batches[3];
    assert!(decode::records_of(&whole[..whole.len() - 1]).is_none());
    assert!(decode::records_of(&[whole.as_slice(), &[0]].concat()).is_none());
    assert!(decode::records_of(&[]).is_none());
    // Nor is an edit with flags it can't have, or a value it doesn't set.
    // The last edit record, before the two empty sections of lists.
    let flags = whole.len() - 8 - EDIT_RECORD_BYTES + 24;
    let mut odd = whole.clone();
    odd[flags] = 4;
    assert!(decode::records_of(&odd).is_none());
    let mut odd = whole.clone();
    odd[flags] = 2;
    assert!(
        decode::records_of(&odd).is_none(),
        "info bytes it doesn't set"
    );
}

#[test]
fn batches_carry_list_changes() {
    let ranges = [0..25, 25..50, 50..75, 75..100];
    let change = |source, index, by, destination| DestinationChange {
        source,
        index,
        by,
        destination,
    };
    // A tick of shard 1: its synapses' own results, and the destinations its neurons set.
    let destinations = [
        change(30, 1, None, 99),
        change(80, 0, Some((26, 1)), 3),
        change(30, 1, Some((40, 0)), 7),
        change(26, 0, None, 60),
    ];
    let connect = |source, to| Connect { source, to };
    let connects = [
        connect(40, 80),
        connect(26, 3),
        connect(30, 77),
        connect(26, 80),
    ];
    let batches = testing::batches_of_changes(&[], Vec::new(), &destinations, &connects, &ranges)
        .expect("batches");
    let records: Vec<BatchRecords> = batches
        .iter()
        .map(|batch| decode::records_of(batch).expect("whole records"))
        .collect();
    // Every shard gets every change of destination, in the order they apply in.
    let mut sorted = destinations.to_vec();
    sorted.sort_unstable();
    for (shard, records) in records.iter().enumerate() {
        assert_eq!(records.destinations, sorted, "shard {shard}");
        assert!(records.signals.is_empty() && records.edits.is_empty());
    }
    // A synapse to add goes to the shard of its target only, by source and then target.
    assert_eq!(records[0].connects, [connect(26, 3)]);
    assert!(records[1].connects.is_empty() && records[2].connects.is_empty());
    assert_eq!(
        records[3].connects,
        [connect(26, 80), connect(30, 77), connect(40, 80)]
    );
    // The four sections, each with its count.
    assert_eq!(EMPTY_BATCH.len(), 4 * 4);
    assert_eq!(
        batches[2].len(),
        EMPTY_BATCH.len() + 4 * DESTINATION_RECORD_BYTES
    );
    assert_eq!(
        batches[3].len(),
        EMPTY_BATCH.len() + 4 * DESTINATION_RECORD_BYTES + 3 * CONNECT_RECORD_BYTES
    );
    assert_eq!(batches[2][8..12], 4u32.to_le_bytes());
    // The same changes in any order give the same bytes.
    let mut jumbled = destinations.to_vec();
    jumbled.reverse();
    let mut connects_jumbled = connects.to_vec();
    connects_jumbled.reverse();
    let again = testing::batches_of_changes(&[], Vec::new(), &jumbled, &connects_jumbled, &ranges)
        .expect("batches");
    assert_eq!(again, batches);
    let empty = testing::batches_of_changes(&[], Vec::new(), &[], &[], &ranges).expect("batches");
    assert!(empty.iter().all(|batch| batch[..] == EMPTY_BATCH));
    // A synapse to add whose target is in no shard has no batch to go in.
    assert!(
        testing::batches_of_changes(&[], Vec::new(), &[], &[connect(1, 100)], &ranges).is_err()
    );
}
