//! Tests of `list_room`.

use super::*;

use crate::domain::format::Dimensions;
use crate::domain::plan::asks::Asks;
use crate::domain::plan::chunks;
use crate::domain::plan::testing::{self, GIB, STILL};
use crate::domain::plan::tier::Tier;

/// The lists of a file of `shape` whose section is `section` bytes long, with barriers that
/// change no list.
fn plain(section: u64, shape: Shape) -> KeptLists {
    KeptLists {
        section,
        shape,
        barrier: STILL,
    }
}

#[test]
fn sections_past_the_ram_budget_are_refused_by_their_lengths() {
    let shared = GpuLimits::new(3 * GIB, 3 * GIB, true);
    let line = testing::shape(&[1000], 3);
    let one = |section: u64| [plain(section, line)];
    assert_eq!(
        check_sections_in_ram(&[], &testing::radeon(), 0).unwrap(),
        0
    );
    assert_eq!(
        check_sections_in_ram(&one(22_008), &testing::radeon(), 44_016).unwrap(),
        44_016
    );
    assert_eq!(
        check_sections_in_ram(&one(22_008), &shared, 88_032).unwrap(),
        88_032
    );
    // One section is a file's, refused as `plan` refuses it.
    let err = check_sections_in_ram(&one(22_008), &testing::radeon(), 44_015).unwrap_err();
    let lists = testing::uniform(1000, 14);
    let planned = testing::plan(
        testing::shape(&[1000], 3),
        testing::edits(0),
        &lists,
        &testing::radeon(),
        &testing::budgets(3 * GIB, 44_015),
    )
    .unwrap_err();
    assert_eq!(err.to_string(), planned.to_string());
    // Several are the parts of a network, together.
    let parts = [plain(100, line), plain(200, line)];
    let err = check_sections_in_ram(&parts, &shared, 1199).unwrap_err();
    assert_eq!(
        err.to_string(),
        "the synapseTarget sections of the parts, room for them to double and what a barrier \
         holds of them, kept in RAM for the run, need 1200 bytes, more than the budget of \
         1199 (pass --ram-budget)"
    );
    // Lengths past any memory saturate rather than wrap.
    let huge = [plain(u64::MAX, line), plain(1, line)];
    assert!(check_sections_in_ram(&huge, &testing::radeon(), u64::MAX - 1).is_err());
}

/// The line of `the_lists_shrink_the_budgets`: 1000 nodes of 3 synapses, a section of 8008
/// bytes of heads and an entry of 14 bytes for each node, 22 008 bytes.
#[test]
fn a_run_keeps_room_for_what_its_barriers_hold() {
    let line = testing::shape(&[1000], 3);
    let section = 22_008;
    let shared = GpuLimits::new(3 * GIB, 3 * GIB, true);
    let alone = Barrier::of_file(line, testing::edits(0));
    assert_eq!(
        alone,
        Barrier {
            ticks: true,
            moves: 3000,
            edits: 0,
            connects: 0,
            past_room: 1,
            log: 0,
            logged: 0
        }
    );
    // A barrier may append an entry for every synapse past the room, once.
    assert_eq!(alone.appends(line), 42_000);
    assert_eq!(section_growth(section, line, &alone), 22_008 + 42_000);
    assert_eq!(lists_bound(section, line, &alone), 86_016);
    let kept = KeptLists {
        section,
        shape: line,
        barrier: alone,
    };
    assert_eq!(kept.bound(), 86_016);
    // The section as it may grow, the dense map of a whole network (4 bytes a synapse) and
    // what a barrier holds for every synapse that moves.
    let reserve = 86_016 + 3000 * 4 + 3000 * 208;
    assert_eq!(
        list_reserve(section, line, &alone, &testing::radeon()),
        reserve
    );
    assert_eq!(reserve, 722_016);
    assert_eq!(
        list_reserve(section, line, &alone, &shared),
        reserve + 86_016
    );
    // Edits that set a destination add their changes.
    let editing = Barrier::of_file(line, testing::edits(2));
    assert_eq!(editing.edits, 2000);
    assert_eq!(
        list_reserve(section, line, &editing, &testing::radeon()),
        reserve + 2000 * 96
    );
    // Synapses to add may join the lists too.
    let adding = Barrier::of_file(
        line,
        Asks {
            changes: 0,
            connects: true,
        },
    );
    assert_eq!(adding.appends(line), 4000 * 14);
    assert_eq!(
        list_reserve(section, line, &adding, &testing::radeon()),
        44_016 + 56_000 + 3000 * 4 + 3000 * 208 + 1000 * 144
    );
    // Barriers that change no list keep the section and its room; `create` keeps the section
    // it builds, nothing more, on shared memory too: the GPU holds no view of it.
    assert_eq!(
        list_reserve(section, line, &STILL, &testing::radeon()),
        44_016
    );
    assert_eq!(lists_bound(section, line, &STILL), 44_016);
    assert_eq!(list_reserve(0, line, &Barrier::NONE, &testing::radeon()), 0);
    assert_eq!(
        list_reserve(section, line, &Barrier::NONE, &shared),
        section
    );
    assert_eq!(lists_bound(section, line, &Barrier::NONE), section);
}

#[test]
fn a_part_keeps_a_map_of_its_entries() {
    use crate::domain::format::Shard;
    let dimensions = Dimensions::try_new(&[2000]).unwrap();
    let half = Shape::try_new_shard(dimensions, 3, Shard::try_new(0, 2).unwrap(), 1).unwrap();
    let section = 22_008;
    let barrier = Barrier::of_file(half, testing::edits(0));
    assert_eq!(barrier.moves, 3000, "its own synapses");
    assert_eq!(lists_bound(section, half, &barrier), 86_016);
    // A part's map holds the entries its lists may hold: (86 016 - 8008) / 14 of them.
    let entries = (86_016 - 8008) / 14;
    assert_eq!(entries, 5572);
    assert_eq!(
        list_reserve(section, half, &barrier, &testing::radeon()),
        86_016 + entries * 88 + 3000 * 208
    );
}

#[test]
fn a_replica_keeps_room_for_the_network_and_its_log() {
    use crate::domain::format::Shard;
    let dimensions = Dimensions::try_new(&[2000]).unwrap();
    let half = Shape::try_new_shard(dimensions, 3, Shard::try_new(0, 2).unwrap(), 1).unwrap();
    let section = 22_008;
    let barrier = Barrier::of_replica(half, testing::edits(1), 2, 3);
    // Every shard's batch carries its changes: a replica takes the network's.
    assert_eq!((barrier.moves, barrier.edits), (6000, 2000));
    // Two barriers may append past the room: the one that passed it, and the one of a
    // common stop.
    assert_eq!(barrier.past_room, 2);
    assert_eq!(lists_bound(section, half, &barrier), 44_016 + 2 * 6000 * 14);
    // Its batches of 4 ticks (the log and the one computed): its own to both shards, 3000
    // synapses and 1000 edits each, and the other shard's to it.
    assert_eq!(barrier.logged, 4 * (4000 + 8000) * 33);
    let bound = 212_016;
    let entries = (bound - 8008) / 14;
    let reserve = bound + entries * 88 + 6000 * 208 + 2000 * 96 + 1_584_000;
    assert_eq!(
        list_reserve(section, half, &barrier, &testing::radeon()),
        reserve
    );
    // Past the budget, the log is named.
    let kept = [KeptLists {
        section,
        shape: half,
        barrier,
    }];
    assert_eq!(
        check_sections_in_ram(&kept, &testing::radeon(), reserve).unwrap(),
        reserve
    );
    let err = check_sections_in_ram(&kept, &testing::radeon(), reserve - 1).unwrap_err();
    assert_eq!(
        err.to_string(),
        format!(
            "the synapseTarget section, room for it to double and what a barrier holds of it, \
             and the changes of destination of the batches of the last 3 ticks (the network \
             file's log), kept in RAM for the run, need {reserve} bytes of host memory, more \
             than the RAM budget of {} (pass --ram-budget, or set a shorter log in the network \
             file)",
            reserve - 1
        )
    );
    // A shorter log keeps less.
    let short = Barrier::of_replica(half, testing::edits(1), 2, 0);
    assert_eq!(short.logged, (4000 + 8000) * 33);
}

#[test]
fn the_section_may_grow_to_twice_its_size() {
    // The room is one section, whatever the chunks leave of the budgets.
    assert_eq!(section_room(0), 0);
    assert_eq!(section_room(12_300), 12_300);
    assert_eq!(section_room(u64::MAX), u64::MAX);
    // A view may grow into what its buffer holds past it.
    assert_eq!(
        chunks::view_capacity(&testing::uniform(1000, 14), 400),
        17_616
    );
    assert_eq!(chunks::view_capacity(&testing::none(), 400), 0);
    assert_eq!(chunks::view_room(17_616, 8808), 8808);
    assert_eq!(chunks::view_room(17_616, 17_617), 0);
}

#[test]
fn on_shared_memory_the_section_is_kept_twice_in_ram() {
    // The site's planner repeats this case. The line of `the_lists_shrink_the_budgets` on a
    // GPU that shares the host's memory: on top of its 2 or 3 copies of 41 bytes, a node of a
    // chunk takes its 53 bytes of GPU buffers (17 + 24 + 3 · 4, the staging buffer left out)
    // of RAM.
    let line = testing::shape(&[1000], 3);
    let shared = GpuLimits::new(3 * GIB, 3 * GIB, true);
    let (gpu, ram) = (77 * 400, 41_000 + 400 * (2 * 41 + 53));
    let got = testing::plan(
        line,
        testing::edits(0),
        &testing::none(),
        &shared,
        &testing::budgets(gpu, ram),
    )
    .unwrap();
    assert_eq!((got.tier, got.chunk_nodes), (Tier::Ram, 400), "{got:?}");
    // The section's reserve twice off the RAM budget, for the GPU's views are RAM too: the
    // same chunks.
    let lists = testing::uniform(1000, 14);
    let (views, section) = (17_616, 22_008);
    let more = testing::budgets(gpu + views, ram + 4 * section);
    let got = testing::plan(line, testing::edits(0), &lists, &shared, &more).unwrap();
    assert_eq!((got.tier, got.chunk_nodes), (Tier::Ram, 400), "{got:?}");
    let once = testing::budgets(gpu + views, ram + 2 * section);
    let got = testing::plan(line, testing::edits(0), &lists, &shared, &once).unwrap();
    assert_eq!(got.tier, Tier::File, "{got:?}");
    let err = testing::plan(
        line,
        testing::edits(0),
        &lists,
        &shared,
        &testing::budgets(gpu, 4 * section - 1),
    )
    .unwrap_err();
    assert_eq!(
        err.to_string(),
        "the synapseTarget section, room for it to double and what a barrier holds of it, \
         kept in RAM for the run, need 88032 bytes of host memory (its GPU copy is RAM too), \
         more than the RAM budget of 88031 (pass --ram-budget, or split the network into \
         shards with --shard)"
    );
    let err = testing::plan(
        line,
        testing::edits(0),
        &lists,
        &shared,
        &testing::budgets(gpu, 4 * section),
    )
    .unwrap_err();
    assert!(err.to_string().contains("need 88032 + 176 bytes"), "{err}");
}
