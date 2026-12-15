//! Tests of `planner`.

use super::*;

use crate::domain::plan::testing;

#[test]
fn the_lists_shrink_the_budgets() {
    // The site's planner repeats this case (`site/src/model/model.test.ts`). A line of 1000
    // nodes × 3 edges of 8 bytes: 77 GPU bytes per node of a small chunk, 41 bytes per node
    // and 41 000 for the file; two copies of a chunk in the ram tier, three in the file tier.
    let line = testing::shape(&[1000], 3);
    let (gpu, ram) = (77 * 400, 41_000 + 400 * 2 * 41);
    let got = testing::plan(
        line,
        testing::edits(0),
        &testing::none(),
        &testing::radeon(),
        &testing::budgets(gpu, ram),
    )
    .unwrap();
    assert_eq!((got.tier, got.chunk_nodes), (Tier::Ram, 400), "{got:?}");
    // A list of one entry of 14 bytes for each node: a section of 8 + 8000 + 14 000 bytes,
    // kept whole in RAM with room for it to double. The GPU holds the view of a chunk of 400,
    // 8 + 3200 + 5600 bytes, and as much again: with both budgets larger by those, the
    // chunks are the same.
    let lists = testing::uniform(1000, 14);
    assert_eq!(lists.section_bytes(), 22_008);
    let (views, reserved) = (2 * 8808, 2 * 22_008);
    let more = testing::budgets(gpu + views, ram + reserved);
    let got = testing::plan(line, testing::edits(0), &lists, &testing::radeon(), &more).unwrap();
    assert_eq!(
        got,
        Plan {
            tier: Tier::Ram,
            chunk_nodes: 400,
            chunk_count: 3,
            view_capacity: views,
        }
    );
    // A byte less of the GPU budget, and the chunk and its view are a step smaller.
    let less = testing::budgets(gpu + views - 1, ram + reserved);
    let got = testing::plan(line, testing::edits(0), &lists, &testing::radeon(), &less).unwrap();
    assert_eq!(
        (got.chunk_nodes, got.view_capacity),
        (396, 2 * (8 + 22 * 396))
    );
    // The section once is not enough RAM.
    let once = testing::budgets(gpu + views, ram + 22_008);
    let got = testing::plan(line, testing::edits(0), &lists, &testing::radeon(), &once).unwrap();
    assert_eq!(got.tier, Tier::File, "{got:?}");
    // With only the GPU budget larger, the RAM budget less the reserve holds chunks of 242
    // nodes of the file tier, three copies of 41 bytes each, rounded down to 240.
    let got = testing::plan(
        line,
        testing::edits(0),
        &lists,
        &testing::radeon(),
        &testing::budgets(gpu + views, ram),
    )
    .unwrap();
    assert_eq!(
        got,
        Plan {
            tier: Tier::File,
            chunk_nodes: 240,
            chunk_count: 5,
            view_capacity: 2 * (8 + 22 * 240),
        }
    );
    // A reserve past the RAM budget is refused, naming the section.
    let err = testing::plan(
        line,
        testing::edits(0),
        &lists,
        &testing::radeon(),
        &testing::budgets(gpu, reserved - 1),
    )
    .unwrap_err();
    assert_eq!(
        err.to_string(),
        "the synapseTarget section, room for it to double and what a barrier holds of it, \
         kept in RAM for the run, need 44016 bytes of host memory, more than the RAM budget \
         of 44015 (pass --ram-budget, or split the network into shards with --shard)"
    );
    // A GPU budget without room for one node and the view of its list, doubled, names them.
    let one = 2 * (8 + 8 + 14);
    let err = testing::plan(
        line,
        testing::edits(0),
        &lists,
        &testing::radeon(),
        &testing::budgets(one + 76, ram),
    )
    .unwrap_err();
    assert_eq!(
        err.to_string(),
        "the incoming lists of one node and room for them to double, on the GPU with its \
         chunk, and one node need 60 + 77 bytes, more than the GPU budget of 136 (pass \
         --gpu-budget)"
    );
    let got = testing::plan(
        line,
        testing::edits(0),
        &lists,
        &testing::radeon(),
        &testing::budgets(one + 77, ram),
    )
    .unwrap();
    assert_eq!(got.chunk_nodes, 1, "{got:?}");
    // A reserve that leaves no RAM for one node names it too.
    let err = testing::plan(
        line,
        testing::edits(0),
        &lists,
        &testing::radeon(),
        &testing::budgets(gpu, reserved),
    )
    .unwrap_err();
    assert_eq!(
        err.to_string(),
        "the synapseTarget section, room for it to double and what a barrier holds of it, \
         kept for the run, and one node need 44016 + 123 bytes of host memory, more than the \
         RAM budget of 44016 (pass --ram-budget)"
    );
    let err = testing::plan(
        line,
        testing::edits(1),
        &lists,
        &testing::radeon(),
        &testing::budgets(gpu, reserved),
    )
    .unwrap_err();
    assert!(
        err.to_string().contains("need 44016 + 48000 + 123 bytes"),
        "{err}"
    );
}
