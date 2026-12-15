//! Tests of `node_bytes`.

use super::*;

use crate::domain::plan::testing::{self, GIB, MIB};
use crate::domain::synapse_target::ListSizes;

#[test]
fn a_tick_of_edits_is_held_in_host_memory() {
    // The site's planner repeats this size (`EDIT_HOST_BYTES` in `site/src/model/plan.ts`).
    assert_eq!(EDIT_HOST_BYTES, 48, "what the site's planner counts");
    // A line of 1000 nodes × 3 edges of 8 bytes: 41 bytes per node, 41 000 for the file; two
    // copies of a chunk in the ram tier, three in the file tier. With CHANGES = 1 a tick's
    // edits take 1000 × 48 = 48 000 bytes of host memory, in every tier.
    let line = testing::shape(&[1000], 3);
    let gpu = 3 * GIB;
    let whole = 41_000 + 1000 * 2 * 41;
    assert_eq!(
        testing::plan(
            line,
            testing::edits(0),
            &testing::none(),
            &testing::radeon(),
            &testing::budgets(gpu, whole)
        )
        .unwrap()
        .tier,
        Tier::Gpu
    );
    let less = testing::plan(
        line,
        testing::edits(1),
        &testing::none(),
        &testing::radeon(),
        &testing::budgets(gpu, whole),
    )
    .unwrap();
    // 75 000 bytes left: three copies of 41 bytes for 609 nodes, rounded down.
    assert_eq!((less.tier, less.chunk_nodes), (Tier::File, 608), "{less:?}");
    let more = testing::plan(
        line,
        testing::edits(1),
        &testing::none(),
        &testing::radeon(),
        &testing::budgets(gpu, whole + 48_000),
    )
    .unwrap();
    assert_eq!(more.tier, Tier::Gpu, "{more:?}");

    // The file tier holds a tick's edits whole too: a budget that takes 4 nodes of the file
    // tier without edits refuses the run with them.
    let four = 4 * 3 * 41;
    let got = testing::plan(
        line,
        testing::edits(0),
        &testing::none(),
        &testing::radeon(),
        &testing::budgets(gpu, four),
    )
    .unwrap();
    assert_eq!((got.tier, got.chunk_nodes), (Tier::File, 4), "{got:?}");
    let err = testing::plan(
        line,
        testing::edits(1),
        &testing::none(),
        &testing::radeon(),
        &testing::budgets(gpu, four),
    )
    .unwrap_err();
    assert_eq!(
        err.to_string(),
        "a tick's edits of synapses (CHANGES = 1) and one node need 48000 + 123 bytes of host \
         memory, more than the RAM budget of 492 (pass --ram-budget)"
    );
    let got = testing::plan(
        line,
        testing::edits(1),
        &testing::none(),
        &testing::radeon(),
        &testing::budgets(gpu, four + 48_000),
    )
    .unwrap();
    assert_eq!((got.tier, got.chunk_nodes), (Tier::File, 4), "{got:?}");
    let err = testing::plan(
        line,
        testing::edits(2),
        &testing::none(),
        &testing::radeon(),
        &testing::budgets(gpu, four + 48_000),
    )
    .unwrap_err();
    assert!(err.to_string().contains("(CHANGES = 2)"), "{err}");
    assert!(err.to_string().contains("96000 + 123 bytes"), "{err}");
}

#[test]
fn a_tick_of_connects_is_held_in_host_memory() {
    // The site's planner repeats this size (`CONNECT_HOST_BYTES` in `site/src/model/plan.ts`):
    // a `Connect` of 16 bytes twice and a sorted `(source, index, record)` of 24.
    assert_eq!(CONNECT_HOST_BYTES, 56, "what the site's planner counts");
    // The line of `a_tick_of_edits_is_held_in_host_memory`: with `connect` a tick's synapses
    // to add take 1000 × 56 = 56 000 bytes of host memory, in every tier.
    let line = testing::shape(&[1000], 3);
    let connects = Asks {
        changes: 0,
        connects: true,
    };
    let gpu = 3 * GIB;
    let whole = 41_000 + 1000 * 2 * 41;
    let less = testing::plan(
        line,
        connects,
        &testing::none(),
        &testing::radeon(),
        &testing::budgets(gpu, whole),
    )
    .unwrap();
    // 67 000 bytes left: three copies of 41 bytes for 544 nodes, rounded down.
    assert_eq!((less.tier, less.chunk_nodes), (Tier::File, 544), "{less:?}");
    let more = testing::plan(
        line,
        connects,
        &testing::none(),
        &testing::radeon(),
        &testing::budgets(gpu, whole + 56_000),
    )
    .unwrap();
    assert_eq!(more.tier, Tier::Gpu, "{more:?}");

    let four = 4 * 3 * 41;
    let err = testing::plan(
        line,
        connects,
        &testing::none(),
        &testing::radeon(),
        &testing::budgets(gpu, four),
    )
    .unwrap_err();
    assert_eq!(
        err.to_string(),
        "a tick's synapses to add (connect) and one node need 56000 + 123 bytes of host \
         memory, more than the RAM budget of 492 (pass --ram-budget)"
    );
    let got = testing::plan(
        line,
        connects,
        &testing::none(),
        &testing::radeon(),
        &testing::budgets(gpu, four + 56_000),
    )
    .unwrap();
    assert_eq!((got.tier, got.chunk_nodes), (Tier::File, 4), "{got:?}");
    // With edits too, both are held.
    let both = Asks {
        changes: 1,
        connects: true,
    };
    let err = testing::plan(
        line,
        both,
        &testing::none(),
        &testing::radeon(),
        &testing::budgets(gpu, four + 56_000),
    )
    .unwrap_err();
    assert!(
        err.to_string().contains(
            "a tick's edits of synapses (CHANGES = 1), its synapses to add (connect) and one \
             node need 104000 + 123 bytes"
        ),
        "{err}"
    );
    let got = testing::plan(
        line,
        both,
        &testing::none(),
        &testing::radeon(),
        &testing::budgets(gpu, four + 104_000),
    )
    .unwrap();
    assert_eq!((got.tier, got.chunk_nodes), (Tier::File, 4), "{got:?}");
    // With the section, it is named too.
    let section = ListSizes::section_only(12_300);
    let err = testing::plan(
        line,
        connects,
        &section,
        &testing::radeon(),
        &testing::budgets(gpu, 24_600),
    )
    .unwrap_err();
    assert!(
        err.to_string().contains(
            "what a barrier holds of it, kept for the run, a tick's synapses to add \
             (connect) and one node need 24600 + 56000 + 123 bytes"
        ),
        "{err}"
    );
}

#[test]
fn the_staging_buffer_holds_whole_records_up_to_16_mib() {
    // 3 edges of 12 bytes, 3 words each.
    let space = testing::shape(&[7, 11, 13], 3);
    assert_eq!(staging_records(space, 60), 180);
    assert_eq!(staging_records(space, 1 << 30), (16 << 20) / 12);
    // Records of 10 bytes take 3 words: 8 nodes of 2 edges are 160 bytes, 13 records.
    let plane = testing::shape(&[30, 30], 2);
    assert_eq!(staging_records(plane, 8), 13);
    // At least one record, even where the chunk's edges are fewer bytes than a record.
    let one_edge = testing::shape(&[30, 30], 1);
    assert_eq!(staging_records(one_edge, 1), 1);
    // A large budget pays for the staging once: 16 MiB in whole records, and 17 + 36 + 12
    // bytes per node.
    let got = testing::plan(
        space,
        testing::edits(0),
        &testing::none(),
        &testing::radeon(),
        &testing::budgets(3 * GIB, 8 * GIB),
    )
    .unwrap();
    assert_eq!(got.chunk_nodes, 1001);
    let large = testing::shape(&[1000, 1000, 100], 3);
    let got = testing::plan(
        large,
        testing::edits(0),
        &testing::none(),
        &testing::radeon(),
        &testing::budgets(3 * GIB, 8 * GIB),
    )
    .unwrap();
    let staging = (16 * MIB) / 12 * 12;
    assert_eq!(got.chunk_nodes, (3 * GIB - staging) / 65 / 4 * 4);
}
