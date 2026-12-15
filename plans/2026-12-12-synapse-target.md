# synapseTarget Implementation Plan

> **For agentic workers:** REQUIRED SUB-SKILL: Use superpowers:subagent-driven-development (recommended) or superpowers:executing-plans to implement this plan task-by-task. Steps use checkbox (`- [ ]`) syntax for tracking.

**Goal:** Every graph file keeps, for each of its neurons, the list of the synapses that lead to
it. `create` builds the lists, the lists follow every synapse that moves during a run, and a
model may add to them with `connect`. The lists come out the same in every tier, every shard
split and every replica.

**Architecture:** The host keeps the authoritative copy of the section (`SynapseTargets`,
`rust/src/synapse_target.rs`) and makes every change itself at the barrier, in one global order.
The GPU gets a read-only copy for the model to read in a tick, and writes connect requests into
an outbox. Every destination change and connect travels like an edit: in the same batches, at
the same barrier, after the signals and edits and before `end_tick`. A host-computed digest of the lists puts
the lists into the vote.

**Tech Stack:** Rust (stable), wgpu, WESL/WGSL compute shaders, the `wesl` crate; TypeScript
(the site's `src/model` and its coverage page).

**Spec:** [plans/2026-12-12-synapse-target-design.md](2026-12-12-synapse-target-design.md),
including its "Amendment (2026-12-13): moves". The layout, the order rule and how shards and
replicas behave are there, not repeated here. The edit rule this builds on is in
[plans/2026-12-12-no-learn-design.md](2026-12-12-no-learn-design.md).

This plan was revised on 2026-12-13, on top of the code without `learn` (no-learn plan
complete, end-to-end coverage plan complete, replica catch-up fix `3157699`). Task 1 was done
before the revision; Tasks 2 to 10 replace the old Tasks 2 to 8.

## Global Constraints

- **Checks.** Run every `cargo` command from `rust/`. Before a task is done:
  - `cargo fmt`;
  - `cargo clippy --release --all-targets -- -D warnings` clean;
  - `cargo test --release` passing. It needs a GPU adapter. If a multi-process test hangs at
    start-up (the Metal shader-cache hang), rerun it alone once before suspecting the change.
- **Format.** File format `VERSION` goes from 7 to 8 in `format.rs`, so older files are refused
  instead of misread.
- **Section layout, byte for byte.**
  - Words [0][1]: the first empty byte, a `u64` LE.
  - The head of record `r` is at bytes `8 + 8r`.
  - The heap starts at `8 + 8·nodes`.
  - An entry is `2·D + 12` bytes: the source's coordinates (`u16` LE, dimension 0 first, as
    `encode_position`), then the synapse index (`u32` LE; `NO_INDEX` = `0xFFFFFFFF` for
    `connect`), then the next link (`u64` LE, 0 for none).
  - A removed entry is a zeroed hole, never reused.
- **Append order.**
  - Appends go by tick.
  - Within one barrier, every `remove` comes first. Then every `append`, by the source's index
    in the space, then by synapse index. A connect's `NO_INDEX` sorts after its source's
    synapses.
  - At `create`, appends go by the source's index, then by edge `i`.
- **Destination change order.** Within a tick, changes go by `(source, index, by)`: the
  synapse's own result (`by = None`) first, then edits by `(requester, k)`. The last one is the
  synapse's destination after the tick.
- **GPU bindings.**
  - New numbers: 16 `synapseTarget` (read in `tick`), 17 `connects` (an outbox of `tick`), 18
    `destinations` (`create`'s entry point).
  - `TICK_STORAGE_BUFFERS` goes from 13 to 15, and the debug assertion in `run_tick` stays.
  - Declare bindings once, in `bindings.wesl`.
  - An entry point's pipeline has only the bindings it uses.
- **Batches** are sections, each a `u32` LE count followed by fixed-size records:
  - signals: 12 bytes each;
  - edits: `EDIT_RECORD_BYTES`, 38 each;
  - destination changes: `DESTINATION_RECORD_BYTES`, 33 each. Fields, all LE, indices in the
    space: source `u64`, index `u32`, flags `u8` (bit 0 set for an edit), requester `u64`, k
    `u32`, destination `u64`.
  - connects: `CONNECT_RECORD_BYTES`, 16 each: source `u64`, target `u64`.

  Destination changes go to every shard; connects go only to the target's shard.
  `RESULT_LABEL` becomes `b"spikke result 3"`.
- **The barrier, in every mode** (one file, shards together, a replica live, after taking a
  result, in replay, in `sync`): deliver the signals → apply the edits → apply the list changes
  → `end_tick`.
- **Overwriting a file.** The status "being written" is set and synced before the first data
  write, and cleared after the final sync, through `Interrupt`. That now also covers the targets
  section and the change in file length.
- **Determinism.** Nothing in a tick may depend on chunk or invocation order. The GPU never
  writes `synapseTarget`.
- **Buffers.** Create them with `Gpu::buffer` and upload with `Gpu::upload`. Check sizes against
  `device.limits()` and return an error; never let wgpu validation panic.
- **Tests.**
  - Every new end-to-end test that runs ticks loops over `TIERS` and asserts its tier
    (`Tier::assert_in`). A replica test loops over `SHARD_TIERS`, with `TestRun::start_in`.
  - A tier where a scenario can't exist is pinned as the refusal it gives, with the reason in
    the doc comment.
  - Every new `#[test]` in `rust/tests/cli.rs` gets its entry in
    `site/src/pages/Coverage/catalogue.ts`; the site test fails otherwise.
  - A task that changes `cli.rs` runs `cd site && npm test && npm run build` and commits
    `docs/` with it.
- **Code and commits.** No `unsafe`, no new dependencies. Commits follow
  `<type>(<scope>): <message>` and end with the `Co-Authored-By` line. One commit per task,
  plus fix commits.
- **Monitor.** It stays read-only. It must open v8 files; showing the lists on its page is not
  part of this plan.

## Review Focus

1. **Lists that drift from the edges.** For a model without `connect`, every list must, at every
   tick, be exactly the synapses whose destination is that neuron. That must hold even for a
   synapse that moves twice in a tick, moves back where it was, or is moved by an edit from
   another shard: it ends in one list only. Pinned by
   `lists_are_the_inverted_edges_after_every_tick` (Task 7, with the hop and nudge_move models,
   in every tier and with shards run together).
2. **Odd `D`.** The shader's default of 5 dimensions and a 1-dimension space make 22- and
   14-byte entries, so links cross word boundaries. Tested in Task 4 (shader) and Task 5 (a
   1-dimension space in the cli tests).
3. **A damaged section** must be refused with an error, never cause a hang or a panic. That
   covers a link past the end, a link into the heads, a cycle, an entry in two lists, and a free
   pointer that disagrees with the header. Tested in Task 1 (`from_bytes`), Task 3 (the header)
   and Task 6 (`refuses_a_file_whose_lists_are_damaged`).
4. **A Ctrl-C in the `file` tier** during a run that moves and connects must leave the file
   whole at a tick: the section, the header length and the file length agree. Tested in Task 8.
5. **A replica that falls behind** must rebuild the lists exactly, whether it takes a result,
   replays from the log or runs `sync`. Tested in Task 9.

---

### Task 1: Host structure `SynapseTargets` (done)

Committed `aa7d7d4`, `6e21c81` and `5496223`, and reviewed clean. What later tasks use from
`rust/src/synapse_target.rs`:

- `HEADS_START = 8`, `NO_INDEX = u32::MAX`, `entry_bytes(dimensions)` (= `2·D + 12`),
  `heads_bytes(nodes)` (= `8 + 8·nodes`), `check_fits(bytes, binding_cap) -> gpu::Result<()>`.
- `Linked { entry, link }`, `Entry { source: Position, index: u32 }`, and
  `Connect { source: u64, to: u64 }`, whose `Ord` is the append order.
- `route_connects(&[Connect], ranges) -> gpu::Result<Vec<Vec<Connect>>>` and
  `written(&[Linked], entry_bytes) -> Vec<Range<u64>>`.
- `SynapseTargets::{new(shape), from_bytes(shape, bytes), append(record, &Position, index),
  remove(record, &Position, index) -> Option<Linked>, entries(record) -> Vec<Entry>,
  apply(&[Connect], first_node), as_bytes(), used_bytes()}`.
- `from_bytes` accepts holes. It refuses bad links, cycles, and an entry that is reached twice.

---

### Task 2: Moves on the host

**Files:**
- Modify: `rust/src/synapse_target.rs`

**Interfaces:**
- Consumes: Task 1.
- Produces:
  - `#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord)] pub struct DestinationChange { pub source: u64, pub index: u32, pub by: Option<(u64, u32)>, pub destination: u64 }`
    - Indices are in the space; `by` is the `(requester, k)` of an edit.
    - The field order makes `Ord` the edit rule's order.
  - `pub fn final_destinations(changes: &[DestinationChange]) -> Vec<(u64, u32, u64)>`:
    `(source, index, destination)` per synapse, sorted, taking each synapse's last change.
  - `SynapseTargets::apply_barrier(&mut self, changes: &[DestinationChange], connects: &[Connect]) -> Vec<Linked>`.
    It works only on this file's lists (`shape.first_node..first_node + nodes`), in two passes:
    1. For each final destination, find the entry of `(source, index)`. If that entry's list
       isn't the final destination, `remove` it.
    2. Then `append` every synapse whose final destination is in the file and whose entry isn't
       already in that list, together with the connects (`NO_INDEX`), sorted by
       `(source, index)`.

    It returns everything it linked.
  - A new `SynapseTargets` field, `located: Option<HashMap<(u64, u32), u64>>`, mapping
    `(source index in the space, synapse index)` to a record:
    - it is built from the lists the first time `apply_barrier` gets a change;
    - it is then kept up to date by every `append` and `remove` of a synapse other than
      `NO_INDEX`.

- [ ] **Step 1: Write the failing tests** in `mod tests`. They use space `[5]` and Task 1's
  scenario (3→0 #0, 1→2 #0, 4→0 #1, 2→0 #0, 0→4 #1, 3→2 #1).
  - `final_destinations_take_the_last_change`: synapse (4, #1) has its own result → 3, an edit
    by (2, 0) → 1 and an edit by (2, 1) → 2. The result is `[(4, 1, 2)]`, whatever the input
    order.
  - `a_move_leaves_one_list_and_joins_another`: `apply_barrier` with those changes and a connect
    0→2. Afterwards:
    - `entries(0) == [(3,#0),(2,#0)]`;
    - `entries(2) == [(1,#0),(3,#1),(0,NO_INDEX),(4,#1)]`;
    - the removed entry's bytes are zero;
    - `used_bytes()` has grown by exactly two entries.
  - `a_synapse_that_ends_where_it_was_stays`: changes (4, #1) → 3 by its own result, then an
    edit → 0. Its final destination is 0, so `apply_barrier` returns `[]` and the bytes are
    unchanged.
  - `a_move_out_of_the_file_only_removes`: a file of `first_node: 0` and 3 nodes. (4, #1)'s
    entry is in list 0, and it moves to 4, outside the file. It is removed, and nothing is
    appended.
  - `a_move_into_the_file_from_outside_only_appends`: the same file. (4, #0), which no list in
    the file holds, moves to 1. It is appended to list 1.
  - `the_located_map_follows_appends_and_removes`: after two barriers that move the same synapse
    there and back, the map equals the one built fresh from the bytes by `from_bytes` and a
    change.
- [ ] **Step 2: Run them and see them fail.** Run `cargo test --release synapse_target`.
  Expected: compile errors.
- [ ] **Step 3: Implement the items in Interfaces.**
- [ ] **Step 4: Run them.** Run `cargo test --release synapse_target`. Expected: PASS.
- [ ] **Step 5: Commit.** `feat(targets): moves leave one list and join another`

---

### Task 3: File format v8 with the targets section

**Files:**
- Modify: `rust/src/format.rs`: the module doc table (also fix its stale "version (`6`)"),
  `VERSION`, header bytes 52..60, `Header` and `Shape`.
- Modify: `rust/src/graph_file.rs`: `Section::Targets`, `create_new`, and changes of length.
- Modify: every caller the compiler names after the rename (`run.rs`, `replica.rs`, `monitor.rs`,
  `live.rs`, …).
- Modify: `site/src/model/header.ts` and its test; also the web page's header layout
  (`web/src/domain/record/constants`) if it names bytes 52..60.
- Test: the `rust/src/format.rs` tests and `rust/tests/cli.rs`.

**Interfaces:**
- Consumes: `synapse_target::{heads_bytes, entry_bytes}`.
- Produces:
  - Header bytes 52..60, zero today, become the targets section length, a `u64`:
    `pub struct Header { …, pub targets: u64 }`.
  - `Shape::file_len` is renamed `Shape::fixed_len` (header, nodes, edges and inboxes), and
    `Shape::target_section_offset() -> u64` equals `fixed_len`.
  - `Header::file_len(&self) -> u64` = `shape.fixed_len() + targets`.
  - `FormatError::BadTargets { bytes: u64 }`: the length is below `heads_bytes(nodes)` or isn't
    `heads + k·entry_bytes`.
  - `Section::Targets`, labelled `"synapseTarget"` and sized from the header.
  - `GraphFile::create_new(path: &Path, shape: Shape, targets: u64) -> gpu::Result<GraphFile>`.
  - `GraphFile::set_targets_len(&mut self, targets: u64) -> gpu::Result<()>`: writes the header
    field and calls `set_len`. Call it only while the status is "being written".
  - `GraphFile::targets_len(&self) -> u64`.

- [ ] **Step 1: Write the failing tests.**
  - `format.rs`:
    - `header_round_trips_the_targets_length`;
    - `decode_refuses_a_file_length_without_the_targets`: expects `LengthMismatch` with
      `expected = fixed_len + targets`;
    - `decode_refuses_a_targets_length_that_is_not_whole_entries`.
  - `cli.rs`: extend `refuses_damaged_files` with a v7 file, which must fail naming version 7,
    and a file whose bytes 52..60 are off by 1, which must fail naming synapseTarget. Update the
    test's catalogue entry.
  - `site`: the 52..60 field is described as the synapseTarget length.
- [ ] **Step 2: Run them and see them fail.** Run `cargo test --release format` and
  `cd site && npm test`.
- [ ] **Step 3: Implement.** Until Task 5 writes real lists, `create` writes an empty section of
  `heads_bytes(nodes)`.
- [ ] **Step 4: Run the full checks.** Run `cargo test --release`. Update the offsets in
  `tests/cli.rs` that assume the inboxes are the last section: `bytes[inbox_offset..]` becomes
  `..inbox_offset + inbox_len`. Then run the site checks and the build.
- [ ] **Step 5: Commit**, with `docs/`: `feat(format)!: v8 adds the synapseTarget section`, with
  a `BREAKING CHANGE: files of version 7 are refused` line.

---

### Task 4: Shader access to the section

**Files:**
- Modify: `rust/shaders/bindings.wesl`: `@group(0) @binding(16) var<storage, read> synapseTarget: array<u32>;`
- Modify: `rust/shaders/structs.wesl`: `NeuronContext` gets `firstIncoming: u32` as its last
  field, the byte of the neuron's first entry (0 for none).
- Modify: `rust/shaders/navigate.wesl`:
  - `getTargetsU16(byte: u32) -> u32` and `getTargetsU32(byte: u32) -> u32`, which join two
    words like `getEdgesU32`;
  - `getIncomingHead(record: u32) -> u32`.
- Modify: `rust/shaders/api.wesl`:
  - `fn nextIncoming(at: u32) -> u32`: the low word of the link; 0 means the end of the list.
  - `fn incomingSource(at: u32) -> Position`.
  - `fn incomingIndex(at: u32) -> u32`: `NO_INDEX` for a connect.
- Modify: `rust/shaders/graph.wesl`: `tick` sets `firstIncoming = getIncomingHead(record)`, and
  the context passed to `initNeuron` uses 0.
- Modify: `rust/src/chunk_processor.rs`:
  - a `targets` buffer bound at 16 for `tick`;
  - `TICK_STORAGE_BUFFERS` 13 → 14 (Task 8 makes it 15);
  - `pub fn set_targets(&mut self, targets: &SynapseTargets) -> Result<()>`, which calls
    `check_fits` with the device's `max_storage_buffer_binding_size`.

  Until Task 6 calls `set_targets`, `try_new` binds `SynapseTargets::new(shape)`.
- Modify: `rust/shaders/navigate_test.wesl` and `rust/src/shader_tests.rs`.
- Test: `rust/src/shader_tests.rs`

**Interfaces:**
- Consumes: Task 1.
- Produces: `ChunkProcessor::set_targets`, and the model API: start at `context.firstIncoming`,
  read `incomingSource(at)` and `incomingIndex(at)`, then `at = nextIncoming(at)`, until `at` is
  0.

- [ ] **Step 1: Write the failing shader test.** `incoming_lists_read_like_the_host`:
  - Build a `SynapseTargets` for the compiled `D = 5`. Its 22-byte entries make links cross
    words.
  - Give one neuron a list of 3, one of them `NO_INDEX`, and remove one entry so a hole lies
    in the list's path.
  - A test entry point walks every record and writes the sources and indices it finds.
  - Compare them with `entries`.
- [ ] **Step 2: Run it and see it fail.** Run `cargo test --release shader_tests::incoming`.
- [ ] **Step 3: Implement.** Update every `NeuronContext(...)` construction
  (`grep -rn "NeuronContext(" rust/shaders rust/tests/models`).
- [ ] **Step 4: Run all tests.** Run `cargo test --release`. Expected: PASS, with every model
  behaving as before.
- [ ] **Step 5: Commit.** `feat(shader): models read the incoming lists`

---

### Task 5: `create` builds the lists in every shard

**Files:**
- Modify: `rust/shaders/graph.wesl`:
  - extract from `create`
    `synapseDestination(position: Position, seed: u32, i: u32, neuronVersion: u32) -> Position`,
    and have `create` call it, so the two can't disagree;
  - a new entry point `destinations`: one invocation per neuron of a range of the space, writing
    `edgesPerNode · DIMENSIONS_COUNT` words per neuron.
- Modify: `rust/shaders/bindings.wesl`: `@group(0) @binding(18) var<storage, read_write> destinations: array<u32>;`
- Modify: `rust/src/chunk_processor.rs`:
  `pub fn destinations(&mut self, first_node: u64, count: u64) -> Result<Vec<Position>>`, bound
  to bindings 2, 3, 4 and 18. `first_node` is an index in the space.
- Modify: `rust/src/run.rs`:
  - `fn build_targets(processor: &mut ChunkProcessor, shape: Shape, plan: &Plan, interrupt: &Interrupt) -> gpu::Result<Option<SynapseTargets>>`,
    which returns `None` when interrupted. It goes over the whole space in chunks of
    `plan.chunk_nodes` and appends, by source index and then by `i`, the destinations that fall
    inside the file.
  - `create`, in every tier, calls `build_targets` before `create_new`, checks free disk against
    `Header::file_len`, and writes `Section::Targets` before the final sync.
  - `digest` adds after the inboxes, for each file in order and each record, the list's length as
    a `u32`, then each entry's source and index. `DIGEST_LABEL` becomes
    `b"spikke network state 2"`.
- Test: `rust/tests/cli.rs`, with two test helpers:
  - `lists_of(file) -> Vec<Vec<(u64, u32)>>`, which follows the links;
  - `inverted_edges(files) -> Vec<Vec<(u64, u32)>>`, the edge records grouped by destination in
    record order.

**Interfaces:**
- Consumes: Tasks 1 and 3.
- Produces: files whose section holds the inverted edges, the cli helpers `lists_of` and
  `inverted_edges`, and a `digest` that covers the lists.

- [ ] **Step 1: Write the failing tests.** Every one loops over `TIERS`, which `create` plans
  in too.
  - `create_lists_every_synapse_at_its_target_in_every_tier`: `SPACE` with 3 edges.
    `lists_of(file) == inverted_edges([file])`, and the files of every tier are identical.
  - `parts_have_the_lists_of_the_whole_network_in_every_tier`: the 1001-node space in 3 shards.
    The lists of the parts, concatenated, equal the whole file's, and `spikke digest` of the
    parts equals the whole file's.
  - `a_one_dimension_space_links_unaligned_entries_in_every_tier`: space `64` with 3 edges
    (14-byte entries), with the same check as the first test.
  - Catalogue entries for all three.
- [ ] **Step 2: Run them and see them fail.** Run `cargo test --release --test cli lists`.
- [ ] **Step 3: Implement.**
- [ ] **Step 4: Run all tests, then the site checks.** Expected: PASS, including
  `interrupted_new_file_is_removed` and `all_tiers_write_identical_files`.
- [ ] **Step 5: Commit**, with `docs/`: `feat(create): build every shard's synapseTarget from the space`

---

### Task 6: Runs load, plan for and write the section

**Files:**
- Modify: `rust/src/plan.rs`: `plan(shape, changes, resident: u64, limits, budgets)`.
  - `resident` is the bytes kept whole on the GPU and in RAM for the run. It is subtracted from
    both budgets before chunking, as the edits are from the RAM budget.
  - `create` passes 0; a run passes `header.targets`.
  - A `resident` above either budget is an error that names synapseTarget.
- Modify: `site/src/model/plan.ts` and its tests (same parameter, same arithmetic), and add the
  field to the guide's `PlannerLab`.
- Modify: `rust/src/run.rs`, in every tier: `run_ticks` and `run_shards` read `Section::Targets`
  with `from_bytes`, call `set_targets`, and write the section back in the overwrite paths.
- Modify: `rust/src/replica.rs`: the same at start and in `write_file`.
- Modify: `rust/src/chunk_processor.rs`:
  `pub fn write_targets(&mut self, targets: &SynapseTargets, written: &[Range<u64>]) -> Result<()>`.
  It uploads the ranges, rounded out to whole words. When `used_bytes` passes the buffer, it
  re-creates the buffer at double the size, capped by `check_fits`, and uploads the section
  whole.
- Create: `rust/tests/models/incoming.wesl`:
  - `neuron` sets info word 0 to the length of its list, and word 1 to the sum of its sources'
    coordinate 0;
  - its output is always 0, and no synapse changes.
- Test: the `rust/src/plan.rs` tests and `rust/tests/cli.rs`.

**Interfaces:**
- Consumes: Tasks 1 to 5.
- Produces: `ChunkProcessor::write_targets`, `plan(.., resident, ..)`, and runs that keep the
  section.

- [ ] **Step 1: Write the failing tests.**
  - `plan.rs`: `resident_bytes_shrink_both_budgets`. A shape that fits `ram` with
    `resident = 0` drops to `file` when `resident` is the RAM budget minus one chunk. A
    `resident` above the GPU budget is an error naming synapseTarget.
  - `cli.rs`:
    - `a_model_reads_its_incoming_lists_in_every_tier`: one tick of `incoming.wesl` in each
      tier. Words 0 and 1 match `lists_of`, and the files are identical.
    - `refuses_a_file_whose_lists_are_damaged`: one link points past the end. The run fails
      naming synapseTarget, and the file is unchanged.
    - Catalogue entries for both.
  - `site`: the matching `plan.ts` case.
- [ ] **Step 2: Run them and see them fail.**
- [ ] **Step 3: Implement.**
- [ ] **Step 4: Run all tests, then the site checks and build.**
- [ ] **Step 5: Commit**, with `docs/`: `feat(run): keep synapseTarget on the GPU for a run`

---

### Task 7: Lists follow the synapses that move, in one file and in shards together

**Files:**
- Modify: `rust/src/chunk_processor.rs`:
  `pub fn take_destinations(&mut self) -> Vec<DestinationChange>`.
  - It is collected in every tier while the changed records are written into the host's copy:
    in the `gpu` tier's `run_tick`, and in the `ram` and `file` tiers' `tick_chunk`.
  - Each record whose "to" differs from what the host held gives one change: `by: None`, the
    source and index taken from the record's place, all indices in the space.
- Modify: `rust/src/run.rs`, at the barrier, after the edits and before `end_tick`:
  - The changes are the files' own `take_destinations()`, plus one change for each valid edit
    that sets a destination (`by: Some((requester, k))`).
  - Only the changes whose source is in a part being run are kept. A shard run alone drops the
    rest, as it drops edits.
  - Each part calls `apply_barrier(changes, &[])`, then `write_targets`.
  - The `file` tier writes the section and its length (`set_targets_len`) after each tick,
    inside the "being written" window it already has.
- Test: `rust/tests/cli.rs`

**Interfaces:**
- Consumes: Task 2 (`DestinationChange`, `apply_barrier`), Task 6 (`write_targets`), and the cli
  helpers of Task 5.
- Produces:
  - `ChunkProcessor::take_destinations`;
  - `run::destination_changes(own: Vec<DestinationChange>, edits: &[Edit], ranges: &[Range<u64>]) -> Vec<DestinationChange>`:
    the merge and the filter, shared with Task 9.

- [ ] **Step 1: Write the failing tests.** They loop over `TIERS`.
  - `lists_are_the_inverted_edges_after_every_tick`:
    - Run `hop.wesl` (synapses move themselves) and `nudge_move.wesl` (edits move a synapse,
      across shards) for 1, 2 and 5 ticks each.
    - After every run, `lists_of == inverted_edges`.
    - The whole file and the parts run together (with the budgets of `HOP_TIERS` and `NUDGE_TIERS`) give the same
      lists and the same `spikke digest`.
  - `a_shard_run_alone_moves_only_its_own_synapses`: `nudge_move.wesl` on `1/2` alone, for 1
    tick. Its lists are the inverted edges of the synapses it holds, plus the entries of other
    shards' synapses, which are unchanged.
  - Catalogue entries, with the `records` or `synapses` picture.
- [ ] **Step 2: Run them and see them fail.**
- [ ] **Step 3: Implement.**
- [ ] **Step 4: Run all tests, then the site checks and build.**
- [ ] **Step 5: Commit**, with `docs/`: `feat(targets): lists follow the synapses that move`

---

### Task 8: `connect`: synapses added during a run

**Files:**
- Modify: `rust/shaders/structs.wesl`: `struct Connection { wanted: bool, destination: Position }`.
- Create: `rust/shaders/connecting.wesl`, holding `const CONNECTS: bool = false;` and a `connect`
  that returns `wanted: false`. Add it to `MODULES` in `model.rs`.
- Modify: `rust/src/model.rs`:
  - a `connecting_module`, built like `changing_module`, which calls the model's `connect` when
    it declares one (`declares(source, "connect")`);
  - `Model::connects: bool`.
- Modify: `rust/shaders/constants.wesl`: `CONNECT_RECORD_SIZE: u32 = DIMENSIONS_COUNT + 1u;`
- Modify: `rust/shaders/bindings.wesl`: `@group(0) @binding(17) var<storage, read_write> connects: array<atomic<u32>>;`
  Word 0 is the count. Then each record holds the destination's coordinates and the source's
  record in the file.
- Modify: `rust/shaders/graph.wesl`, in `tick`, after `neuron` and the changes:
  - if `CONNECTS`, call `connect(result.info, result.output, context)`;
  - if it's wanted, bring the destination into the space (`% dimensions`, as for a synapse's
    destination) and take a record, guarded by `params.connectCapacity`.
- Modify: `Params` in `structs.wesl` and in `chunk_processor.rs`: add `connect_capacity`, the
  chunk's nodes.
- Modify: `rust/src/chunk_processor.rs`:
  - `pub fn take_connects(&mut self) -> Vec<Connect>`, drained after every dispatch like
    `take_sent`, with indices in the space;
  - `TICK_STORAGE_BUFFERS` 14 → 15.
- Modify: `rust/src/plan.rs` and `site/src/model/plan.ts`: the connect outbox counts in the GPU
  bytes per node, as the edit outbox does.
- Modify: `rust/src/run.rs`, at the barrier:
  - `route_connects` over the ranges of every shard of the network keeps each part's own;
  - `apply_barrier(changes, connects)` applies them together with the moves;
  - a shard run alone drops connects to other shards.
- Create: `rust/tests/models/grow.wesl`:
  - synapses lead to the next neuron in dimension 0;
  - in tick `t`, every neuron asks for a synapse to the neuron whose coordinate 0 is
    `(own + t + 1) % size0`. That is a bijection, so every neuron gains exactly one source per
    tick;
  - info word 0 is the neuron's list length, as in `incoming.wesl`.
- Test: `rust/tests/cli.rs`

**Interfaces:**
- Consumes: Task 1 (`Connect`, `route_connects`), Task 2 (`apply_barrier`), and Task 7's
  barrier.
- Produces: `Model::connects` and `ChunkProcessor::take_connects`.

- [ ] **Step 1: Write the failing tests.** They loop over `TIERS`.
  - `a_model_that_connects_grows_the_same_in_every_tier`: create `8x8` with 2 edges and run
    `grow.wesl` for 5 ticks.
    - Word 0 of every node is `2 + 4`: tick `t` reads the appends of ticks `0..t`.
    - Every list has length `2 + 5`, and the lists without the connects are the inverted edges.
    - The files of the tiers are identical.
  - `shards_that_connect_give_the_lists_of_the_whole_network`: the whole file, and
    `0/3 1/3 2/3` run together, for 5 ticks. `spikke digest` is equal.
  - `ctrl_c_between_ticks_leaves_a_file_that_connects_whole`: the `file` tier with
    `SPIKKE_TEST_INTERRUPT_AFTER_CHUNKS` in tick 3. The file opens, and its `digest` equals that
    of a run of the ticks it reports.
  - `a_shard_run_alone_drops_connects_to_other_shards`.
  - Catalogue entries for all four.
- [ ] **Step 2: Run them and see them fail.**
- [ ] **Step 3: Implement.**
- [ ] **Step 4: Run all tests, then the site checks and build.**
- [ ] **Step 5: Commit**, with `docs/`: `feat(connect): models add synapses during a run`

---

### Task 9: Replicas agree on the lists

**Files:**
- Modify: `rust/src/digest.rs`: `FAMILIES` stays 3 (it sizes the GPU digest buffer that `seal` splits); add the host-only
  `pub fn target_words(targets: &SynapseTargets, first_node: u64) -> Vec<u32>`.
  - For each record `r`: start with `h = mix(TARGET_SALT, first_node + r)`, then `mix` each
    entry's source index and synapse index into it, in list order. Add `h` to block
    `r / BLOCK_NODES`.
  - `TARGET_SALT = 0x7472_6774`.
  - The words are of the lists as they are when the tick starts.
- Modify: `rust/src/vote.rs`: `Components.targets: Hash`, encoded after `edges`.
  `RESULT_LABEL` becomes `b"spikke result 3"`.
- Modify: `rust/src/replica.rs`:
  - **Batches.** `batches_of` writes two new sections, each a `u32` count and its records:
    destination changes (`DESTINATION_RECORD_BYTES`, 33) to every shard, and connects
    (`CONNECT_RECORD_BYTES`, 16) to the target's shard. `records_of` and `Batch::of` cover all
    four sections.
  - **Barrier.** At every barrier (live, after taking a result, in replay and in `sync`), the
    list changes are applied after the edits and before `end_tick`. The destination changes are
    those of every batch taken for the tick, own included, merged with
    `run::destination_changes`. The connects are those of the batches to this shard.
  - **Snapshot.** `Snapshot.targets: Vec<u8>` holds the section as it was when the tick started.
    `write_file` writes `Section::Targets` and calls `set_targets_len`. `keep_in_file` copies
    the section with the rest.
  - **Taking a result.** The replica takes the whole section, and before using it checks
    `words_hash(target_words(..))` against the committed `Components.targets`.
  - **Test hook.** `SPIKKE_TEST_REPLICA_TARGET_FAULT_AT_TICK=<t>` flips one bit of an entry's
    source in the lists, once, at the start of tick `t`, after the words are taken. The next
    vote then differs.
- Test: the `rust/src/vote.rs` and `rust/src/digest.rs` tests, and `rust/tests/cli.rs`.

**Interfaces:**
- Consumes: Tasks 2, 7 and 8 (`run::destination_changes`, `apply_barrier`, `take_connects`).
- Produces: `digest::target_words`, `Components.targets`, and the batch sections.

- [ ] **Step 1: Write the failing tests.**
  - `digest.rs`: `target_words_are_the_same_for_any_heap_layout`. Two sections with the same
    lists in different bytes (another append order, a hole) give equal words; changing one
    entry gives different words.
  - `vote.rs`: `the_digest_covers_targets`.
  - `replica.rs` unit tests: the batch sections round-trip, and a batch with a truncated section
    is refused.
  - `cli.rs`, each over `SHARD_TIERS`, with catalogue entries:
    - `replicas_of_a_model_that_moves_and_connects_agree`: `nudge_move.wesl` and `grow.wesl`,
      checked with `run_whole` and `assert_equal_to_whole`;
    - `a_replica_with_a_fault_in_its_lists_takes_the_committed_ones`, with the new hook;
    - `a_replica_that_was_away_rebuilds_the_lists_from_the_log`;
    - `sync_brings_the_lists_with_the_rest`.
- [ ] **Step 2: Run them and see them fail.**
- [ ] **Step 3: Implement.**
- [ ] **Step 4: Run all tests, then the site checks and build.**
- [ ] **Step 5: Commit**, with `docs/`: `feat(replica): vote on and share the synapseTarget lists`

---

### Task 11: Compaction

**Files:**
- Modify: `rust/src/synapse_target.rs`:
  - `SynapseTargets::live_bytes(&self) -> u64` and `holes_bytes(&self) -> u64`;
  - `pub fn compact(&mut self)`;
  - `apply_barrier` calls `compact` at its end when `holes_bytes() > live_bytes()`. It reports
    the compaction, so callers write the whole section: `Vec<Linked>` becomes a struct, or a
    `Compacted` flag next to it. Pick one, and keep callers simple.
- Modify: `rust/src/run.rs` and `rust/src/replica.rs`: write the whole section (file tier and
  replica barrier) and upload it whole (`ChunkProcessor::write_targets`) after a compaction.
- Modify: `rust/tests/cli.rs`:
  - `a_run_stops_cleanly_when_its_lists_outgrow_their_room` (Task 7) and the replica out-of-room
    test (Task 9) used `drift.wesl`, which no longer outgrows. Move them to `grow.wesl`, which
    still grows its live entries, and keep what they check.
  - Add the tests below.
- Modify: the catalogue entries, `CLAUDE.md` (the room text and the hole rule), and the design
  doc's "never reused", which now reads "between compactions".

- [ ] **Step 1: Write the failing tests.**
  - `synapse_target.rs` units:
    - `compact_keeps_every_list_in_order`: after appends, removes and `compact`, every list reads
      the same entries in the same order, there are no holes, and the free pointer is
      `8 + 8·nodes + live`.
    - `a_barrier_compacts_when_holes_outweigh_entries`: a barrier that makes holes exceed live
      bytes leaves no holes; one that makes them equal leaves them.
    - `compaction_is_the_same_for_any_history_with_the_same_lists`: two histories that reach the
      same lists and the same hole bytes give the same bytes after the barrier that compacts.
      Keep this only if it holds by construction; otherwise drop it and say why in the report.
  - `cli.rs`, over `TIERS`, asserting the tier:
    - `a_model_that_keeps_moving_runs_without_stopping`: `drift.wesl`, run for many more ticks
      than it took to outgrow the room before compaction (at least 12). The run doesn't stop,
      and the lists are the inverted edges after it.
    - The file is byte-for-byte the same in every tier, and as a run in 1-tick pieces.
    - The section's length stays under `2 ×` its length after `create`.
    - `parts_compact_on_their_own_and_keep_the_lists_of_the_whole`: `drift.wesl`, the whole file
      and `0/3 1/3 2/3` together. `spikke digest` is equal after every tick of a run in pieces.
    - Ctrl-C in the file tier: use `SPIKKE_TEST_INTERRUPT_AFTER_CHUNKS` on the tick that compacts.
      The file opens, its lists are the inverted edges, and its digest equals a run of the ticks
      it reports.
- [ ] **Step 2: Run them and see them fail.**
- [ ] **Step 3: Implement.**
- [ ] **Step 4: Run all tests, then the site checks and build.**
- [ ] **Step 5: Commit** with `docs/`: `feat(targets): compact the lists when holes outweigh them`

### Task 12: Lists by chunk on the GPU

**Files:**
- Modify: `rust/src/synapse_target.rs`:
  - `pub fn view(&self, first_record: u64, count: u64) -> Vec<u8>`, in the view layout of the
    amendment;
  - `pub struct ListSizes`: a prefix sum of list bytes per record, `from(&SynapseTargets)`, with
    `bytes(first, count) -> u64` and `largest_view(chunk_nodes) -> u64`.
- Modify: `rust/shaders/navigate.wesl`: `getIncomingHead` reads the head of the record within
  the chunk (`record - params.firstNode`). Byte offsets are view bytes; nothing else changes.
  Update the shader test in `shader_tests.rs` to feed it a view.
- Modify: `rust/src/chunk_processor.rs`:
  - The targets buffer becomes the view buffer, sized by the plan.
  - `set_view(&mut self, view: &[u8]) -> Result<()>` uploads into it, and refuses a view larger
    than the buffer with an error naming the room. It replaces `set_targets` and
    `write_targets`.
  - `has_room_for` checks a view's length.
- Modify: `rust/src/plan.rs` and `site/src/model/plan.ts`:
  - `plan` takes `lists: &ListSizes` in place of `resident: u64`. The site takes the list bytes
    per record as an array.
  - The GPU budget holds `largest_view(chunk_nodes) · SECTION_RESERVE` with the chunks. The RAM
    budget holds the section's reserve as before (`section bytes · SECTION_RESERVE · (1 +
    shared)`; pass the section's length too). The binding cap bounds the doubled view.
  - Chunk size: the largest `n` whose chunks fit, as today, with the view term. `largest_view`
    is monotone in `n`, so a binary search over `n` works.
  - `section_room` stays as the host's room. Add `view_room(view_capacity, view)`.
- Modify: `rust/src/run.rs` and `rust/src/replica.rs`:
  - A graph of one chunk uploads its view at the start and after a barrier that changed a list.
  - A streamed graph builds each chunk's view at its upload.
  - After the barrier, a view that no longer fits the buffer ends the run like
    `run::outgrown`, with a message naming the GPU's room for the chunk's lists.
  - Parts run together stop at the same tick; a replica stops as in Task 9.
- Modify: `rust/tests/cli.rs` and the harness:
  - `with_sections_in_budgets` adds to the GPU budget the doubled largest view of the plan's
    chunks, not the doubled section. Keep every table's tier.
  - `a_run_plans_its_chunks_in_the_budgets_less_its_lists` (Task 6) is rewritten for views.
- Modify: `CLAUDE.md` (where it says the section is kept whole on the GPU), the catalogue, and
  `site/src/pages/Guide/labs/PlannerLab.tsx`.

- [ ] **Step 1: Write the failing tests.**
  - `synapse_target.rs` units:
    - `a_view_holds_the_lists_of_its_records`: the view of records `a..a+n` read by the host's
      walk gives the same lists as the section, its heads are view bytes, and its length is
      `8 + 8n + list bytes`.
    - `list_sizes_give_the_largest_view`: `ListSizes` over a section with uneven lists gives the
      right `bytes` and `largest_view` for several chunk sizes, the last chunk short.
  - `plan.rs` units:
    - `a_network_whose_lists_pass_a_binding_runs_in_chunks`: a section larger than
      `binding_cap` plans chunks whose largest doubled view fits it. Before this task, that plan
      was refused.
    - `the_gpu_budget_holds_the_largest_view_not_the_section`.
  - A shader test: `incoming_lists_read_like_the_host` runs on a view of a chunk that doesn't
    start at record 0.
  - `cli.rs`, over `TIERS`:
    - `a_model_reads_its_incoming_lists_in_every_tier` (Task 6) keeps passing, now with several
      chunks in the ram and file tiers.
    - New: `the_gpu_holds_only_the_lists_of_a_chunk`. A network whose section, doubled, is
      larger than `--gpu-budget` runs in the ram and file tiers, though it was refused before.
      It gives the same bytes as the gpu tier run of the same file with a larger budget.
    - New: `a_view_that_outgrows_its_room_stops_the_run_cleanly`: `grow.wesl` in the ram tier.
      The run stops with the message, the file is whole, and a second run goes on to the same
      bytes as 1-tick runs.
- [ ] **Step 2: Run them and see them fail.**
- [ ] **Step 3: Implement.**
- [ ] **Step 4: Run all tests, then the site checks and build.**
- [ ] **Step 5: Commit** with `docs/`: `feat(gpu): keep only the lists of the chunk on the GPU`

---

### Task 10: Documentation

**Files:**
- Modify: `CLAUDE.md`:
  - format v8 and the section;
  - `synapse_target.rs` in the module list;
  - the `connect` function next to `change`, and `connecting.wesl`;
  - the bindings: `create` 0 to 4; `tick` 0 to 8, 10 to 13 and 15 to 17; `destinations` 2 to 4
    and 18;
  - the barrier order with list changes, the batch sections, the moves rule and the `located`
    map;
  - the new test hook, and the test models `incoming.wesl` and `grow.wesl`.
- Modify: `site/src/pages/Guide/sections/`:
  - a "synapse targets" section in `sections/nav.ts` `GROUPS`. It covers the layout, append and
    remove, the order rule, moves, connect, shards and replicas, with a lab that steps through
    the appends of Task 1's scenario;
  - the "file" section's header table (bytes 52..60);
  - the "replicas" section: the batch sections, and a `<Ref to="…" />` to the new section.
- Modify: `site/src/pages/Coverage/`: a `targets` picture (the lists of a few neurons, an entry
  that moves, a connect) for the cases of Tasks 5 to 9.
- Modify: `docs/`, only through `cd site && npm run build`.

- [ ] **Step 1: Update the text and the picture.**
- [ ] **Step 2: Run the site checks and the build.** Run
  `cd site && npm run check && npm run typecheck && npm test && npm run build`. Then open both
  pages in a browser: the new section must be in the nav, numbered from `GROUPS`, and the new
  tests' coverage cards must play their pictures.
- [ ] **Step 3: Commit** the text and `docs/` together: `docs: describe synapseTarget in the guide`
