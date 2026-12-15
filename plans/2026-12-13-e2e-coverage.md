# End-to-end coverage Implementation Plan

> **For agentic workers:** REQUIRED SUB-SKILL: Use superpowers:subagent-driven-development (recommended) or superpowers:executing-plans to implement this plan task-by-task. Steps use checkbox (`- [ ]`) syntax for tracking.

**Goal:** Every scenario and corner case of a run is held by an end-to-end test in each of the
three tiers (`gpu`, `ram`, `file`), with and without voting, and `docs/coverage.html`, one page with all the end-to-end tests, shows each test (what it sets
up, what it checks) with a diagram and an animation; the bottom of `docs/index.html` has one
link to that page.

**Architecture:** The tests stay in `rust/tests/cli.rs`; a `Tier` table there makes every
scenario loop over the three tiers and assert the tier the plan printed, so a budget that no
longer forces its tier fails the test instead of silently testing another tier. The page is a
second entry of `site/` (`coverage`), built from a catalogue (`site/src/pages/Coverage/catalogue.ts`)
with one entry per `#[test]` of `cli.rs`; a site test reads `cli.rs` and fails when the two
differ, and the page finds each test's line in `cli.rs` at build time, so links never drift.

**Tech Stack:** Rust integration tests (`std::process`, `tempfile`), React + TypeScript +
Rsbuild (`site/`), `@neuint/system-ui` through `src/ds.ts`, SVG animations driven by
`requestAnimationFrame` like `labs/network.ts`.

**Spec:** the user's request of 2026-12-13, verbatim: "cover with end-to-end tests all scenarios
or corner cases. with voting, with an application with different scenarios: when GPU memory is
enough; when RAM memory is enough only not GPU; when a file is used for storage. Then create in
the file coverage.html in the docs/ folder and provide, for every case you covered detailed
information using animations and the diagrams what was covered, What scenario. so I will be able
to check every end-to-end test and understand what scenarios are covered. Also, add links to the
tests in index.html at the bottom of the file."

Runs after the no-learn plan (`plans/2026-12-12-no-learn.md`) is complete, on the same branch,
before the synapseTarget plan's Tasks 2–8; those tasks then add their tests to the catalogue
(the site test makes them).

## Global Constraints

- Tiers are named exactly `gpu`, `ram`, `file`, as `run.rs` prints them (`tier: {} (RAM budget …`).
  A test that runs in a tier asserts that line, `"tier: gpu"`, `"tier: ram"` or `"tier: file"`.
- `docs/` is never edited by hand: `coverage.html` comes from `site/` (`npm run build`), and
  `docs/` is committed with the change that made it.
- Every component from `src/ds.ts`; layout and drawings in `src/site.css` in the library's
  colours. No other UI library.
- The catalogue has exactly one entry per `#[test]` function of `rust/tests/cli.rs`, keyed by its
  name; the site test fails otherwise, naming the missing or extra names.
- Links to a test's source: `https://github.com/neuint/spikke/blob/main/rust/tests/cli.rs#L<line>`,
  `<line>` the line of `fn <name>()` found at build time; links into the page:
  `coverage.html#<name>`.
- No test may weaken an existing assertion; an existing test that is made to loop over tiers keeps
  every assertion it had, in every tier.
- Corner cases pin the binary's current behaviour. A corner case that panics, hangs or gives
  wrong bytes is a bug: report it (status DONE_WITH_CONCERNS with the test marked `#[ignore =
  "bug: …"]`), never assert the panic.
- Replica tests use `finish` (two-minute bound) and `SPIKKE_STATE_DIR` as now; a flaky
  multi-process failure is rerun once before it is called a failure (known Metal shader-cache
  hang on the development Mac).
- The whole suite must stay under 10 minutes of wall-clock on the development Mac
  (`cargo test --release`); report the time before and after.

## Review Focus

1. A budget that stops forcing its tier after a later change (shapes grow): every tiered test
   asserts the printed tier, so it fails loudly. Pinned in Task 1's `Tier::assert_in`.
2. Replicas of one shard in different tiers voting together: the digest words must not depend on
   the tier. Pinned in Task 2's `replicas_in_different_tiers_agree`.
3. The last chunk of a run smaller than the others (node count not a multiple of the chunk):
   pinned in Task 1's `a_last_chunk_smaller_than_the_others_in_every_tier`.
4. A new `#[test]` added later without a catalogue entry: the site test fails. Pinned in Task 3.
5. A test renamed or moved: the page's source link must still land on `fn <name>()`; lines are
   computed at build time, and the site test checks each name is found once.

---

### Task 1: Every scenario of a run of one process in every tier

**Files:**
- Modify: `rust/tests/cli.rs`

**Interfaces:**
- Produces: in `cli.rs`,
  `struct Tier { name: &'static str, options: &'static [&'static str] }`,
  `const TIERS: [Tier; 3]` (`gpu` with no options, `ram` with `RAM_TIER`, `file` with
  `FILE_TIER`), `impl Tier { fn args<'a>(&self, args: &[&'a str]) -> Vec<&'a str>; fn
  assert_in(&self, output: &Output) }` (`assert_in` asserts stdout has `tier: <name>`).
  `RAM_TIER` and `FILE_TIER` stay; existing users keep working.

- [ ] **Step 1: Inventory.** Write a table into the report: every `#[test]` of `cli.rs`, its
  run mode (`create`, `one file`, `shards together`, `processes`, `replicas`, `monitor`,
  `refusal`), and the tiers it runs in now (forced by options, or `gpu` by default). Mark each
  run scenario (not a refusal, not the monitor) that runs in fewer than three tiers.
- [ ] **Step 2: Write the failing or new tests.** Make each marked scenario of a run of one
  process, and of shards run together in one process, loop over `TIERS` (assert `Tier::assert_in`
  in each). At least these, by name (new ones, or existing ones extended; keep the name when
  extending):
  - `ctrl_c_ends_a_run_at_the_end_of_the_tick_it_came_in`: add `gpu`.
  - `ctrl_c_ends_shards_run_together_at_the_same_tick`: every tier.
  - `a_recording_holds_the_nodes_after_every_tick`, `a_recording_of_outputs_holds_what_the_neurons_returned`: every tier, same recording bytes.
  - `a_synapse_moves_itself`, `a_tick_that_changes_no_synapse_writes_no_edge`, `only_changed_synapses_are_written`: every tier.
  - `parts_run_together_give_the_same_bytes_as_the_whole_network`: every tier (fold
    `parts_run_together_in_the_file_tier`'s checks in only if it stays as strong; otherwise
    keep both).
  - `set_up_files_set_versions_that_the_model_reads_and_ticks_keep`: every tier.
  - new `a_last_chunk_smaller_than_the_others_in_every_tier`: a space whose node count is not a
    multiple of 4 nor of the chunk the budgets give (e.g. `7x5x3`), 3 ticks of `ring.wesl`,
    every tier gives the closed form and the same bytes, and the plan line shows more than one
    chunk in `ram` and `file`.
  - new `a_space_of_one_node_runs_in_every_tier`: `SPACE` `1`, 1 edge (to itself), 2 ticks of
    `still.wesl`, same bytes in every tier.
  - new `zero_ticks_change_nothing_in_every_tier`: `--ticks 0` (or its refusal, whichever the
    binary does: pin it) leaves the file's bytes as they were.
  - new `a_run_in_pieces_equals_one_run_in_every_tier`: extend or reuse
    `ticks_in_pieces_write_what_one_run_writes` over `TIERS` (2 + 3 ticks = 5 ticks).
  - new `edits_that_move_and_share_words_in_every_tier` (from the no-learn N3 review): a model
    like `nudge.wesl` whose `synapse` also changes its own info each tick and one of whose edits
    sets a destination in the other shard, in a 2-D space with 10-byte records (`1x8`), whole
    and as `0/2 1/2` together, every tier (the `ram` one with several chunks): same `spikke digest`.
  - new `a_shard_run_alone_drops_edits_to_other_shards`: `nudge.wesl` part `0/2` alone: its
    edits to the other shard are not applied and not counted as dropped.
  - new `a_file_moves_between_tiers_between_runs`: 2 ticks in `file`, 2 in `gpu`, 2 in `ram`
    equal 6 ticks in one tier.
- [ ] **Step 3: Run them.** `cd rust && cargo test --release --test cli -- <names>`; expected:
  pass (these hold behaviour that exists). A failure is either a test mistake (fix it) or a bug
  (see Global Constraints).
- [ ] **Step 4: Full suite, fmt, clippy.** `cargo fmt`, `cargo clippy --release --all-targets
  -- -D warnings`, `cargo test --release`: report counts and wall-clock time.
- [ ] **Step 5: Commit.** `test(cli): run every scenario of one process in every tier`

### Task 2: Replicas with voting in every tier

**Files:**
- Modify: `rust/tests/cli.rs`

**Interfaces:**
- Consumes: `Tier`, `TIERS` from Task 1; `TestRun`, `finish`, `assert_size_of_taken_results`.
- Produces: `TestRun::start_in(&self, tier: &Tier, name: &str, ticks: &str, more: &[&str], env:
  &[(&str, &str)]) -> Child` (the tier's options before `more`), and budgets for a shard of
  `TestRun`'s network that force each tier (the shard is a third of `SPACE`: find the values,
  name them `SHARD_RAM_TIER`, `SHARD_FILE_TIER`, and assert the replica printed its tier).

- [ ] **Step 1: Write the tests.** Each loops over `TIERS`; every replica of the run is started
  in that tier; each ends with `run_whole` and `assert_equal_to_whole`. A scenario the binary
  refuses in a tier asserts the refusal in that tier (`retries` in `file`: the message the
  binary gives) and runs in the others:
  - `the_first_result_wins_and_a_slow_replica_takes_it`
  - `a_quorum_outvotes_a_replica_that_lies`
  - `a_replica_with_a_fault_takes_only_the_blocks_that_differ`
  - `a_tick_without_a_quorum_is_computed_again`
  - `without_a_quorum_nothing_is_committed_or_written`
  - `ctrl_c_on_one_replica_stops_all_at_the_same_tick`
  - `sync_repairs_a_file_and_a_late_replica_joins_the_run`
  - `replicas_vote_on_synapses_that_change_themselves`
  - `a_replica_that_was_away_computes_the_ticks_it_missed_from_the_log`
  - `replicas_take_inputs_and_record`
  - `the_replicas_of_a_run_change_while_it_runs`
  - `replicas_that_cannot_reach_each_other_talk_through_a_third`
  Extend the existing test of each name (keep its assertions) or, when a loop would make one
  test too slow, add `<name>_in_ram` and `<name>_in_file` beside it with the same body through a
  shared helper.
  New:
  - `replicas_in_different_tiers_agree`: shard 0 with three replicas, `0a` in `gpu`, `0b` in
    `ram`, `0c` in `file`, quorum 3, 6 ticks of `hebb.wesl`: every tick committed, no result
    taken, all three files equal and equal to the whole network.
  - `a_lie_is_outvoted_in_every_tier`: as `a_quorum_outvotes_a_replica_that_lies`, the liar in
    `file` and the honest replicas in `gpu` and `ram`.
- [ ] **Step 2: Run them.** `cargo test --release --test cli -- replica quorum sync ctrl_c`;
  expected: pass. Rerun a multi-process failure once before calling it one.
- [ ] **Step 3: Full suite, fmt, clippy**, time reported as in Task 1.
- [ ] **Step 4: Commit.** `test(cli): vote with replicas in every tier`

### Task 3: The catalogue of the tests

**Files:**
- Create: `site/src/pages/Coverage/catalogue.ts`, `site/src/pages/Coverage/source.ts`,
  `site/src/pages/Coverage/tests/catalogue.test.ts`
- Modify: `site/src/site.css`, `CLAUDE.md` ("Documentation site": the coverage page, the catalogue
  rule; `rust/tests/cli.rs` line: tests use `TIERS`)

**Interfaces:**
- Produces:
  ```ts
  export type Tier = 'gpu' | 'ram' | 'file';
  export type Mode = 'create' | 'one file' | 'shards together' | 'processes' | 'replicas'
    | 'monitor' | 'refusal';
  export type Picture = 'tiers' | 'shards' | 'votes' | 'interrupt' | 'monitor' | 'refusal'
    | 'model' | 'synapses' | 'records';
  export interface Case {
    name: string;          // the #[test] fn name, exactly
    group: string;         // heading on the page: 'Creating', 'Ticks', 'Tiers', …
    mode: Mode;
    tiers: Tier[];         // the tiers it runs in ([] for refusals that never run a tick)
    voting: boolean;       // replicas that vote
    scenario: string;      // what is set up, a sentence or two
    checks: string[];      // what is asserted, one line each
    picture: Picture;      // which animation shows it
    detail: PictureDetail; // what the animation shows for this test (replicas, faults, …)
  }
  export const CATALOGUE: Case[];
  ```
  `PictureDetail` is a union per `Picture` that you design (e.g. for `votes`: the replicas per
  shard, which one lies, is slow, faults, is away; for `interrupt`: the tick and chunk step the
  stop comes at); keep it the data the animation needs, nothing more.
  `source.ts`: `import cli from '../../../../rust/tests/cli.rs?raw'` (rsbuild `?raw`; add the
  module declaration), `export function testNames(source: string): string[]` (every `fn` that
  follows a `#[test]` line, attributes like `#[ignore]` between allowed),
  `export function lineOf(source: string, name: string): number`, `export const SOURCE_URL =
  'https://github.com/neuint/spikke/blob/main/rust/tests/cli.rs'`.
- [ ] **Step 1: Failing test** `catalogue.test.ts`: reads `rust/tests/cli.rs` with `fs`;
  `testNames` equals `CATALOGUE.map(c => c.name)` as sets (message lists missing and extra
  names); every name's `lineOf` is found once; every `Case` with a run mode has at least one
  tier; no two cases share a name. Also unit tests of `testNames` and `lineOf` on a small
  string with `#[test]`, `#[test]\n#[ignore = "…"]`, and a helper `fn` that isn't a test.
- [ ] **Step 2: Run** `cd site && npm test`; expected FAIL (no catalogue).
- [ ] **Step 3: Write the catalogue**, one entry per test, from reading each test (scenario and
  checks say what the test really does, its numbers included: space, edges, ticks, replicas,
  quorum).
- [ ] **Step 4: Run** `npm test`, `npm run check`, `npm run typecheck`: clean.
- [ ] **Step 5: Commit.** `docs(site): list every end-to-end test`

### Task 4: coverage.html, every test with its diagram and animation

**Files:**
- Modify: `site/rsbuild.config.ts` (entry `coverage: './src/pages/Coverage/index.tsx'`; the
  page's own title, `spikke: what the end-to-end tests cover`)
- Create: `site/src/pages/Coverage/index.tsx`, `Matrix.tsx`, `CaseCard.tsx`,
  `pictures/` (one component per `Picture`, and `pictures/animate.ts`: the frame loop, paused when
  off screen with an `IntersectionObserver`, honouring `prefers-reduced-motion` by showing the
  last frame)
- Modify: `site/src/pages/Guide/index.tsx`: at the bottom of the guide, one line: a link to
  `coverage.html`, "End-to-end tests: what each one covers". No list of tests in the guide: the
  coverage page is the one place they are listed.
- Modify: `site/src/site.css`; `docs/` (build output: `coverage.html`, `index.html`, `static/`)

**Interfaces:**
- Consumes: `CATALOGUE`, `Case`, `lineOf`, `SOURCE_URL` from Task 3.

- [ ] **Step 1: The page.** Top: what the three tiers are (one diagram: GPU, RAM, file, with
  chunks streaming through the GPU from RAM in `ram`, from the file in `file`, all resident in
  `gpu`) and what voting is (replicas, signed votes, quorum, commit). Then the matrix: rows the
  groups' scenarios, columns `gpu`, `ram`, `file` under `one process`, `shards together`,
  `processes`, `replicas (voting)`; a cell is a link to the test(s) that hold it, an empty cell
  is drawn as a gap. Then one card per test (`id` = its name, so `#<name>` lands on it): name,
  source link, mode, tiers, voting, scenario, checks, and its picture animated with its detail
  (step through: set-up, the ticks, what is checked, a play/pause and a step control).
- [ ] **Step 2: Each picture** shows what its tests vary: `tiers` the chunks and where the
  records are; `shards` parts, outbox, route, deliver at the barrier; `votes` replicas per shard,
  votes arriving, quorum reached or not, a lie or fault outvoted, blocks taken, compute again,
  log replay; `interrupt` the Ctrl-C on the tick/chunk timeline and the file status flag;
  `monitor` browser, monitor, run socket, peers over the link; `refusal` the input and the
  message; `model`, `synapses`, `records` what the model changes in node and edge records and
  which records are written back.
- [ ] **Step 3: Build and look.** `npm test`, `npm run check`, `npm run typecheck`,
  `npm run build`; open `docs/coverage.html` and `docs/index.html` in a browser (served under a
  path, e.g. `npx serve docs` → `/coverage.html`): every picture plays, the link at the guide's
  bottom opens the coverage page, `coverage.html#<name>` lands on its card, a source link opens `cli.rs` at the test's line on
  GitHub. Screenshot the matrix and two cards into the report.
- [ ] **Step 4: Commit** with `docs/`: `docs(site): show what every end-to-end test covers`
