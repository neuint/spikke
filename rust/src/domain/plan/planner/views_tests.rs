//! Tests of `planner`: the chunks and their views of the lists.

use super::*;

use crate::domain::plan::testing::{self, GIB};

#[test]
fn the_gpu_budget_holds_the_largest_view_not_the_section() {
    // The line of `the_lists_shrink_the_budgets`, with every synapse of the network in the
    // list of node 0: 600 entries of 14 bytes there, and none elsewhere. The view of any chunk
    // holds that list, and the heads of its own nodes only.
    let line = testing::shape(&[1000], 3);
    let mut list_bytes = vec![0u64; 1000];
    list_bytes[0] = 8400;
    let section = 8 + 8000 + 8400;
    let lists = ListSizes::from_list_bytes(&list_bytes, section);
    let ram = 8 * GIB;
    let views = 2 * (8 + 3200 + 8400);
    let got = testing::plan(
        line,
        testing::edits(0),
        &lists,
        &testing::radeon(),
        &testing::budgets(77 * 400 + views, ram),
    )
    .unwrap();
    assert_eq!(
        got,
        Plan {
            tier: Tier::Ram,
            chunk_nodes: 400,
            chunk_count: 3,
            view_capacity: views,
        }
    );
    assert!(views < 2 * section, "less than the section doubled");
    let less = testing::budgets(77 * 400 + views - 1, ram);
    let got = testing::plan(line, testing::edits(0), &lists, &testing::radeon(), &less).unwrap();
    assert_eq!(got.chunk_nodes, 396, "{got:?}");
    // One chunk of the whole file holds its view, the section compacted, doubled.
    let whole = 77 * 1000 + 2 * section;
    let got = testing::plan(
        line,
        testing::edits(0),
        &lists,
        &testing::radeon(),
        &testing::budgets(whole, ram),
    )
    .unwrap();
    assert_eq!(
        got,
        Plan {
            tier: Tier::Gpu,
            chunk_nodes: 1000,
            chunk_count: 1,
            view_capacity: 2 * section,
        }
    );
    let got = testing::plan(
        line,
        testing::edits(0),
        &lists,
        &testing::radeon(),
        &testing::budgets(whole - 1, ram),
    )
    .unwrap();
    assert_eq!((got.tier, got.chunk_nodes), (Tier::Ram, 996), "{got:?}");
}

#[test]
fn a_network_whose_lists_pass_a_binding_runs_in_chunks() {
    // A binding of 40 000 bytes, and the line of `the_lists_shrink_the_budgets` with three
    // entries of 14 bytes in every list: a section of 50 008 bytes, which one binding can't
    // hold. Chunks of 399 nodes have views of 8 + 3192 + 16 758 bytes, doubled 39 916; 396,
    // a multiple of 4, run.
    let line = testing::shape(&[1000], 3);
    let small = GpuLimits::new(40_000, 3 * GIB, false);
    let lists = testing::uniform(1000, 42);
    assert!(lists.section_bytes() > small.binding_cap);
    let got = testing::plan(
        line,
        testing::edits(0),
        &lists,
        &small,
        &testing::budgets(3 * GIB, 8 * GIB),
    )
    .unwrap();
    assert_eq!(
        got,
        Plan {
            tier: Tier::Ram,
            chunk_nodes: 396,
            chunk_count: 3,
            view_capacity: 2 * (8 + 50 * 396),
        }
    );
    assert!(got.view_capacity <= small.binding_cap);
    // A list of one node that, doubled, no binding holds is refused.
    let mut list_bytes = vec![0u64; 1000];
    list_bytes[7] = 30_000;
    let hub = ListSizes::from_list_bytes(&list_bytes, 8 + 8000 + 30_000);
    let err = testing::plan(
        line,
        testing::edits(0),
        &hub,
        &small,
        &testing::budgets(3 * GIB, 8 * GIB),
    )
    .unwrap_err();
    assert_eq!(
        err.to_string(),
        "the incoming lists of one node and room for them to double, on the GPU with its \
         chunk, need 60032 bytes, more than the GPU's per-buffer limit of 40000"
    );
}

/// `create` plans with the section it builds: a whole network's, known before any GPU work,
/// comes off the RAM budget before the chunks, once.
#[test]
fn create_plans_its_chunks_in_what_the_section_leaves() {
    let line = testing::shape(&[1000], 3);
    // Every synapse leads into the file: an entry of 14 bytes each.
    let section = 8 + 8 * 1000 + 3000 * 14;
    let lists = ListSizes::section_only(section);
    let at = |ram: u64| {
        super::plan(
            line,
            testing::edits(0),
            &lists,
            &Barrier::NONE,
            &testing::radeon(),
            &testing::budgets(3 * GIB, ram),
        )
    };
    // 41 bytes a node, in two copies of the gpu tier's chunk.
    let whole = section + 1000 * 41 + 1000 * 2 * 41;
    let got = at(whole).unwrap();
    assert_eq!((got.tier, got.view_capacity), (Tier::Gpu, 0), "{got:?}");
    assert_eq!(at(whole - 1).unwrap().tier, Tier::File);
    let err = at(section - 1).unwrap_err().to_string();
    assert_eq!(
        err,
        format!(
            "the synapseTarget section of the new file, built in RAM, needs {section} bytes \
             of host memory, more than the RAM budget of {} (pass --ram-budget, or split the \
             network into shards with --shard)",
            section - 1
        )
    );
    let err = at(section + 122).unwrap_err().to_string();
    assert_eq!(
        err,
        format!(
            "the synapseTarget section the new file is built with, and one node need \
             {section} + 123 bytes of host memory, more than the RAM budget of {} (pass \
             --ram-budget)",
            section + 122
        )
    );
}

#[test]
fn the_plan_gives_the_chunks_what_the_barriers_leave() {
    let line = testing::shape(&[1000], 3);
    let lists = testing::uniform(1000, 14);
    let barrier = Barrier::of_file(line, testing::edits(0));
    let reserve = 722_016;
    let gpu = 3 * GIB;
    // 41 bytes a node in the RAM tier, and 3 × 41 in the GPU's: the whole file.
    let got = super::plan(
        line,
        testing::edits(0),
        &lists,
        &barrier,
        &testing::radeon(),
        &testing::budgets(gpu, reserve + 1000 * 123),
    )
    .unwrap();
    assert_eq!((got.tier, got.chunk_count), (Tier::Gpu, 1), "{got:?}");
    let err = super::plan(
        line,
        testing::edits(0),
        &lists,
        &barrier,
        &testing::radeon(),
        &testing::budgets(gpu, reserve - 1),
    )
    .unwrap_err();
    assert!(
        err.to_string()
            .contains(&format!("need {reserve} bytes of host memory")),
        "{err}"
    );
}
