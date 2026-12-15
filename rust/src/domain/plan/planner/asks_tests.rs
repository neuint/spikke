//! Tests of `planner`.

use super::*;

use crate::domain::format::Dimensions;
use crate::domain::plan::testing::{self, GIB};

#[test]
fn a_shard_leaves_room_for_its_outbox() {
    use crate::domain::format::Shard;
    // 1000 nodes × 3 edges of 8 bytes: 41 bytes per node, and 3 × 12 for the edges a tick
    // changes; a shard's outbox adds 3 × 20.
    let dimensions = Dimensions::try_new(&[2000]).unwrap();
    let half = Shape::try_new_shard(dimensions, 3, Shard::try_new(0, 2).unwrap(), 1).unwrap();
    let whole = testing::shape(&[1000], 3);
    let tight = testing::budgets(77 * 400, 8 * GIB);
    assert_eq!(
        testing::plan(
            whole,
            testing::edits(0),
            &testing::none(),
            &testing::radeon(),
            &tight
        )
        .unwrap()
        .chunk_nodes,
        400
    );
    // 77 × 400 / 137 = 224.8, rounded down to a multiple of 4.
    assert_eq!(
        testing::plan(
            half,
            testing::edits(0),
            &testing::none(),
            &testing::radeon(),
            &tight
        )
        .unwrap()
        .chunk_nodes,
        224
    );
    let err = testing::plan(
        half,
        testing::edits(0),
        &testing::none(),
        &testing::radeon(),
        &testing::budgets(136, 8 * GIB),
    )
    .unwrap_err();
    assert!(
        err.to_string().contains("one node needs 137 bytes"),
        "{err}"
    );
}

#[test]
fn a_model_that_edits_leaves_room_for_its_edits() {
    // A line of 1000 nodes × 3 edges takes 77 bytes per node of a small chunk (see
    // `a_shard_leaves_room_for_its_outbox`); an edit record of a line is 8 words, and a
    // model with CHANGES = 2 adds two of them, 64 bytes, per node.
    let line = testing::shape(&[1000], 3);
    let tight = testing::budgets(141 * 400, 8 * GIB);
    assert_eq!(
        testing::plan(
            line,
            testing::edits(2),
            &testing::none(),
            &testing::radeon(),
            &tight
        )
        .unwrap()
        .chunk_nodes,
        400
    );
    let less = testing::budgets(141 * 400 - 1, 8 * GIB);
    assert_eq!(
        testing::plan(
            line,
            testing::edits(2),
            &testing::none(),
            &testing::radeon(),
            &less
        )
        .unwrap()
        .chunk_nodes,
        396
    );
    assert_eq!(
        testing::plan(
            line,
            testing::edits(0),
            &testing::none(),
            &testing::radeon(),
            &tight
        )
        .unwrap()
        .chunk_nodes,
        732
    );
    let err = testing::plan(
        line,
        testing::edits(2),
        &testing::none(),
        &testing::radeon(),
        &testing::budgets(140, 8 * GIB),
    )
    .unwrap_err();
    assert!(
        err.to_string().contains("one node needs 141 bytes"),
        "{err}"
    );
    // The edit outbox is one buffer: the binding cap bounds it like the edges.
    let small = GpuLimits::new(64 * 100, 3 * GIB, false);
    let got = testing::plan(
        line,
        testing::edits(16),
        &testing::none(),
        &small,
        &testing::budgets(3 * GIB, 8 * GIB),
    )
    .unwrap();
    assert_eq!(got.chunk_nodes, 12, "{got:?}");
}

#[test]
fn a_model_that_connects_leaves_room_for_its_connects() {
    // A line of 1000 nodes × 3 edges takes 77 bytes per node of a small chunk (see
    // `a_shard_leaves_room_for_its_outbox`); a connect record of a line is 2 words, the
    // destination's coordinate and the node that asked, so a model with `connect` adds 8
    // bytes per node.
    let line = testing::shape(&[1000], 3);
    let connects = Asks {
        changes: 0,
        connects: true,
    };
    let tight = testing::budgets(85 * 400, 8 * GIB);
    assert_eq!(
        testing::plan(line, connects, &testing::none(), &testing::radeon(), &tight)
            .unwrap()
            .chunk_nodes,
        400
    );
    let less = testing::budgets(85 * 400 - 1, 8 * GIB);
    assert_eq!(
        testing::plan(line, connects, &testing::none(), &testing::radeon(), &less)
            .unwrap()
            .chunk_nodes,
        396
    );
    // 85 × 400 / 77 = 441.6, rounded down to a multiple of 4.
    assert_eq!(
        testing::plan(
            line,
            testing::edits(0),
            &testing::none(),
            &testing::radeon(),
            &tight
        )
        .unwrap()
        .chunk_nodes,
        440
    );
    let err = testing::plan(
        line,
        connects,
        &testing::none(),
        &testing::radeon(),
        &testing::budgets(84, 8 * GIB),
    )
    .unwrap_err();
    assert!(err.to_string().contains("one node needs 85 bytes"), "{err}");
    // With both, the edit outbox and the connect outbox: 77 + 32 + 8 bytes per node.
    let both = Asks {
        changes: 1,
        connects: true,
    };
    let err = testing::plan(
        line,
        both,
        &testing::none(),
        &testing::radeon(),
        &testing::budgets(116, 8 * GIB),
    )
    .unwrap_err();
    assert!(
        err.to_string().contains("one node needs 117 bytes"),
        "{err}"
    );
}

#[test]
fn a_chunk_leaves_room_for_the_edges_a_tick_changes() {
    // 3 edges of 12 bytes: 17 + 36 bytes per node and an index of 4 bytes for each edge;
    // a small chunk's staging buffer holds a record for each of its edges, 3 words each.
    let space = testing::shape(&[7, 11, 13], 3);
    let got = testing::plan(
        space,
        testing::edits(0),
        &testing::none(),
        &testing::radeon(),
        &testing::budgets(101 * 60, 8 * GIB),
    )
    .unwrap();
    assert_eq!(got.chunk_nodes, 60);
    let got = testing::plan(
        space,
        testing::edits(0),
        &testing::none(),
        &testing::radeon(),
        &testing::budgets(101 * 60 - 1, 8 * GIB),
    )
    .unwrap();
    assert_eq!(got.chunk_nodes, 56);
    // An even number of dimensions (two) gives a record of 10 bytes, padded to 12.
    let plane = testing::shape(&[30, 30], 2);
    let got = testing::plan(
        plane,
        testing::edits(0),
        &testing::none(),
        &testing::radeon(),
        &testing::budgets((17 + 2 * 10 + 2 * 16) * 8, 8 * GIB),
    )
    .unwrap();
    assert_eq!(got.chunk_nodes, 8);
}
