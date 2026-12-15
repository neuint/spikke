//! Tests of `planner`.

use super::*;

use crate::domain::plan::testing::{self, GIB, MIB};

#[test]
fn small_graph_fits_gpu() {
    let got = testing::plan(
        testing::shape(&[1000], 3),
        testing::edits(0),
        &testing::none(),
        &testing::radeon(),
        &testing::budgets(3 * GIB, 8 * GIB),
    )
    .unwrap();
    assert_eq!(
        got,
        Plan {
            tier: Tier::Gpu,
            chunk_nodes: 1000,
            chunk_count: 1,
            view_capacity: 0,
        }
    );
}

#[test]
fn odd_node_count_in_one_chunk() {
    let got = testing::plan(
        testing::shape(&[7, 11, 13], 3),
        testing::edits(0),
        &testing::none(),
        &testing::radeon(),
        &testing::budgets(3 * GIB, 8 * GIB),
    )
    .unwrap();
    assert_eq!(
        got,
        Plan {
            tier: Tier::Gpu,
            chunk_nodes: 1001,
            chunk_count: 1,
            view_capacity: 0,
        }
    );
}

#[test]
fn odd_node_count_fits_exactly_in_gpu_budget() {
    let got = testing::plan(
        testing::shape(&[7, 11, 13], 3),
        testing::edits(0),
        &testing::none(),
        &testing::radeon(),
        &testing::budgets(1001 * 101, 8 * GIB),
    )
    .unwrap();
    assert_eq!(
        got,
        Plan {
            tier: Tier::Gpu,
            chunk_nodes: 1001,
            chunk_count: 1,
            view_capacity: 0,
        }
    );
}

#[test]
fn ram_tier_rounds_chunk_down_to_multiple_of_4() {
    // (500 MiB - 16 MiB of staging) / 77 bytes per node = 6_591_049 nodes, rounded down to
    // 6_591_048.
    let got = testing::plan(
        testing::shape(&[10_000, 5_000, 1, 1, 2], 3),
        testing::edits(0),
        &testing::none(),
        &testing::radeon(),
        &testing::budgets(500 * MIB, 8 * GIB),
    )
    .unwrap();
    assert_eq!(
        got,
        Plan {
            tier: Tier::Ram,
            chunk_nodes: 6_591_048,
            chunk_count: 16,
            view_capacity: 0,
        }
    );
}

#[test]
fn shared_memory_counts_gpu_buffers_against_ram() {
    let space = testing::shape(&[10_000, 5_700, 1, 1, 2], 3);
    let got = testing::plan(
        space,
        testing::edits(0),
        &testing::none(),
        &testing::radeon(),
        &testing::budgets(512 * MIB, 8 * GIB),
    )
    .unwrap();
    assert_eq!(got.tier, Tier::Ram);
    let limits = GpuLimits::new(3_221_225_472, 3_221_225_472, true);
    let got = testing::plan(
        space,
        testing::edits(0),
        &testing::none(),
        &limits,
        &testing::budgets(512 * MIB, 8 * GIB),
    )
    .unwrap();
    assert_eq!(
        got,
        Plan {
            tier: Tier::File,
            chunk_nodes: 6_754_460,
            chunk_count: 17,
            view_capacity: 0,
        }
    );
}

#[test]
fn file_tier_when_data_exceeds_ram() {
    let got = testing::plan(
        testing::shape(&[1000, 1000, 500, 1, 2], 3),
        testing::edits(0),
        &testing::none(),
        &testing::radeon(),
        &testing::budgets(512 * MIB, 8 * GIB),
    )
    .unwrap();
    assert_eq!(
        got,
        Plan {
            tier: Tier::File,
            chunk_nodes: 6_754_460,
            chunk_count: 149,
            view_capacity: 0,
        }
    );
}

#[test]
fn exact_multiple_of_chunk() {
    let got = testing::plan(
        testing::shape(&[1000, 1000, 1, 1, 2], 3),
        testing::edits(0),
        &testing::none(),
        &testing::radeon(),
        &testing::budgets(77_000_000 + 16 * MIB, 8 * GIB),
    )
    .unwrap();
    assert_eq!(
        got,
        Plan {
            tier: Tier::Ram,
            chunk_nodes: 1_000_000,
            chunk_count: 2,
            view_capacity: 0,
        }
    );
}

#[test]
fn single_node_chunks_when_only_one_fits() {
    // 2 GB of edges per node, and 1 GB for the list of those a tick changes.
    let got = testing::plan(
        testing::shape(&[5], 250_000_000),
        testing::edits(0),
        &testing::none(),
        &testing::radeon(),
        &testing::budgets(3 * GIB, 8 * GIB),
    )
    .unwrap();
    assert_eq!(
        got,
        Plan {
            tier: Tier::File,
            chunk_nodes: 1,
            chunk_count: 5,
            view_capacity: 0,
        }
    );
}

#[test]
fn cap_below_alignment_is_kept() {
    let got = testing::plan(
        testing::shape(&[10], 3),
        testing::edits(0),
        &testing::none(),
        &testing::radeon(),
        &testing::budgets(3 * 77, 8 * GIB),
    )
    .unwrap();
    assert_eq!(
        got,
        Plan {
            tier: Tier::Ram,
            chunk_nodes: 3,
            chunk_count: 4,
            view_capacity: 0,
        }
    );
}

#[test]
fn rejects_node_larger_than_per_buffer_limit() {
    let err = testing::plan(
        testing::shape(&[1], 500_000_000),
        testing::edits(0),
        &testing::none(),
        &testing::radeon(),
        &testing::budgets(3 * GIB, 8 * GIB),
    )
    .unwrap_err()
    .to_string();
    assert!(err.contains("per-buffer limit"), "{err}");
}

#[test]
fn huge_edge_count_does_not_overflow() {
    let err = testing::plan(
        testing::shape(&[1], 1_000_000_000_000_000_000),
        testing::edits(0),
        &testing::none(),
        &testing::radeon(),
        &testing::budgets(3 * GIB, 8 * GIB),
    )
    .unwrap_err()
    .to_string();
    assert!(err.contains("per-buffer limit"), "{err}");
}

#[test]
fn rejects_node_larger_than_gpu_budget() {
    let err = testing::plan(
        testing::shape(&[1], 3),
        testing::edits(0),
        &testing::none(),
        &testing::radeon(),
        &testing::budgets(10, 8 * GIB),
    )
    .unwrap_err()
    .to_string();
    assert!(err.contains("GPU budget"), "{err}");
}

#[test]
fn rejects_node_larger_than_ram_budget() {
    let err = testing::plan(
        testing::shape(&[1], 3),
        testing::edits(0),
        &testing::none(),
        &testing::radeon(),
        &testing::budgets(3 * GIB, 100),
    )
    .unwrap_err()
    .to_string();
    assert!(err.contains("RAM budget"), "{err}");
    assert!(err.contains("(pass --ram-budget)"), "{err}");
}

#[test]
fn chunks_cover_all_nodes() {
    let shape = testing::shape(&[7, 11, 13], 3);
    let plan = Plan {
        tier: Tier::Ram,
        chunk_nodes: 60,
        chunk_count: 17,
        view_capacity: 0,
    };
    let ranges: Vec<_> = plan.chunks(shape).collect();
    assert_eq!(ranges.len(), 17);
    assert_eq!(ranges[0], 0..60);
    assert_eq!(ranges[16], 960..1001);
    for pair in ranges.windows(2) {
        assert_eq!(pair[0].end, pair[1].start);
    }
}
