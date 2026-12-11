# CLAUDE.md

Guidance for Claude Code (and humans) working in this repository.

## Layout

Three applications in one repository:

- `rust/`: the `spikke` binary (Cargo project). Everything from "Project" to "Rust style guide"
  below is about it; run every `cargo` command from `rust/`.
- `web/`: the monitor's web page (React, TypeScript, Rsbuild). See "Web application" at the end.
- `site/`: the documentation site (React, TypeScript, Rsbuild): one page, the interactive
  guide to everything that is built, from the space down to the shader. See "Documentation
  site" at the end.
- `docs/`: what GitHub Pages serves (branch `main`, folder `/docs`). All of it is the build of
  `site/`: `index.html` (the guide) and `static/`. Never edit it, and commit it with the change that made it.

## Project

`spikke` creates node/edge graphs (networks of neurons) larger than GPU memory and RAM and runs
ticks of a neuron model over them, on WebGPU from
Rust through the [`wgpu`](https://crates.io/crates/wgpu) crate, with a WGSL compute shader. It
is application code, not a library: API-design rules below are strong recommendations, and
simplicity beats generality. macOS and Linux only (`std::os::unix::fs::FileExt`).

A graph's nodes live in a space of any number of dimensions (sizes up to 65 536, `SPACE` like
`64x64x16`; the only bound is fewer than 2^64 nodes, so a header has room for 64 sizes,
`MAX_DIMENSIONS`: never add a limit of its own), one node per point, numbered in mixed radix with dimension 0 the least significant.
A node record is 17 bytes (version byte + 16 info bytes) and an edge record 8 bytes or more
(version byte + "to", the target's position as a u16 for each dimension the space uses, + 5 info
bytes: `6 + 2·D`, so never use a constant for it: `Shape::edge_bytes`, `getSynapseSize()` in the
shader, `edgeBytes(dimensions)` on the page), `EDGES` per node. Positions and
an edge's "from" aren't stored: they follow from the record's index. All in one binary graph file
(format v7: 360-byte header with the dimension count, the hash of the set-up files, the shard, the network id, the tick count,
the model's channels and hash and the 64 dimension sizes, then the node, edge and inbox sections; see the guide's "file"
section). A file holds one shard of a network: a run of consecutive nodes,
`Shape::first_node` on; record `r` of the file is node `first_node + r`.
`spikke SPACE EDGES [OUT]` creates a graph file; `spikke PATH [--ticks N]` runs ticks of one in
place. Chunks of consecutive nodes are streamed through the GPU from RAM (`gpu`/`ram` tiers) or
from the file (`file` tier), as planned from the GPU limits and the RAM and GPU budgets.

A model (`shaders/model.wesl`, or `--model FILE` in its place) says what a new node and edge
hold, what a node does in a tick (`neuron`: info and inbox in, info and output out) and what an
edge sends (`synapse`). In a tick the nodes read `inbox` and edges add to `nextInbox`
(atomically); the host swaps the two after every tick (`ChunkProcessor::end_tick`), so a signal
sent in tick `t` is read in `t + 1` and every tier gives the same bytes. Keep that: a model's
functions are pure and use integers, and nothing in a tick may depend on the order of chunks or
invocations. Both inbox buffers hold the whole file and stay on the GPU for the run. Edges are only read by a tick, unless the model has a `learn`
function (`Model::learns`): then `tick` writes every edge's info (what `learn` returns)
after `synapse` read the old info, and the host reads the edges back and writes them
with the nodes (`ChunkProcessor::tick_chunk_learning`, `read_edges`).

A record's version byte is the user's: which kind of node or edge it is. `create` writes it (0,
or what the set-up files return) and a tick never does, of a node or an edge, learning or not:
keep that. The model reads it (`NeuronContext.version`, `SynapseContext.version` and
`neuronVersion`). A set-up file (`--setup FILE`, any number, only when creating) is a WESL
module with `setupNeuron`, `setupSynapse` or both, each from the record the model made (version
and info) to the one the file gets; `create` calls them through the `setup` module, which
`model.rs` generates to call the files' (modules `setup0`, `setup1`, …) in order. It can't
change where an edge leads, and the parts of a network must have the same set-up hash
(`Shape::setup`). That the GPU ran a tick for every node is checked by a count: `tick` adds the
nodes of each invocation to `ran` (binding 12) and `ChunkProcessor::run_tick` compares it with
the chunk's.

`spikke A.bin B.bin … --ticks N` runs all the shards of one network together (`run_shards`):
what an edge sends to a node of another shard goes to the `outbox` (a record of `D + 2` words:
the position, the channel, the amount; room for every edge of a chunk, drained by the host after every dispatch), and at the barrier (every part has run the
tick) `route` sums it per node and channel in a fixed order and each part's `deliver` adds it to
its `nextInbox`; only then does every part end the tick. The parts together must give the same
bytes as the whole network in one file: a test holds that. Each part has its own plan; one in
the `file` tier is changed by every tick, so its status is "being written" from before the
first tick (`Interrupt::start_overwrite_of`) until the run made it whole. A shard run alone drops what it
sends. `spikke digest PATH…` (`run.rs`) hashes a network's state, the same for a whole file and
for its parts; change `DIGEST_LABEL` with what it covers.

`spikke PATH --manifest M --identity K` runs one shard as one replica of a run of several
processes (`replica.rs`): every replica of a shard computes every tick, signs a vote for the
digest of its result (`vote.rs`: the batches to the other shards by SHA-256, and the GPU's
digest words of the node records, of what the shard's own edges sent, and of the edge records,
which are zeros unless the model learns), and a tick of a shard
is committed when its quorum (`manifest.rs`) of replicas voted the same. Replicas talk only
over the link, and nothing in `replica.rs` trusts an answer: votes are signed, and batches and
results taken from others are compared with the committed votes before use. Keep that. The
digest words (`digest` buffer, `tick` and `seal`) must stay sums that don't depend on chunks or
invocation order, and `digest.rs` must compute the same words on the host: a test holds both.
A replica writes its file only at a barrier (end of run, checkpoints, the tick a Ctrl-C stopped
everyone at), status flag first.

More of the replica protocol, all in `replica.rs` unless named (the guide's "replicas" section
has the details):

- A replica that isn't in the committed group takes the committed result: of a result it holds
  most of, only the digest blocks that differ (`/replica/words`, `fetch_blocks`), each checked
  against the committed vote like a whole result.
- A vote carries an `attempt` (signed). When no group of an attempt can reach the quorum any
  more (`Tally::can_commit`), every replica computes the tick again from the records before it
  (`compute_again`), up to the manifest's `retries` times.
- Votes and batches of the last `log` ticks (manifest) are kept: a replica that was away
  computes the ticks it missed from them (`replaying`), and takes a result only when the log
  doesn't reach back.
- A replica whose shard doesn't fit in RAM runs in the `file` tier: its file is "being written"
  between barriers, the result it serves the others is an unlinked copy beside the shard
  (`keep_in_file`), and `retries` is refused with it.
- A replica that gets no answer from another asks a third to pass the question on
  (`Client::through_relay`, `Shared::relay`, `/replica/relay/NAME/replica/…`), which passes it
  on again if it can't reach `NAME` either (`…/NAME/via/A,B/replica/…`: where the question has
  been, never sent there again), through at most `MAX_RELAYS` replicas: keep that bound, since
  the list is only what the senders say. The answer is believed no more than any other.
- The replicas of a run change only through `<manifest>.next`: a manifest with a `from TICK`
  line, which every replica of both manifests must show (`/replica/status`) before the tick.
  Each tick is judged by the manifest that held for it (`Members`, `Shared::rule`): never judge
  an old tick by a new quorum.

- `rust/shaders/graph.wesl`: the compute shader (entry points `create`, `tick`, `deliver` and `seal`), in WESL (WGSL
  plus `import package::module::item;`). `model.rs` compiles it, the modules it imports and the
  model into one WGSL module with the `wesl` crate when a run starts; `build.rs` compiles it too
  (`$OUT_DIR/graph.wgsl`), so a mistake stops the build. Shader files are `.wesl`, and
  `wesl.toml` is the project file wgsl-analyzer needs to resolve the imports in the editor.
  `navigate.wesl` holds the record and space helpers, `bindings.wesl` the buffers (declared once,
  imported elsewhere), `constants.wesl` the record layout (must match `format.rs`) and `DIMENSIONS_COUNT`, the
  dimensions the shader is compiled for: `Model::wgsl_for` replaces that line's text for the
  file's space (`DIMENSIONS_LINE` in `model.rs`: keep the two the same), and `build.rs` and the
  shader tests compile it as written, with 5, `api.wesl`
  what a model is written with, `model.wesl` the built-in model, `learning.wesl` the `learn`
  of a model without one (`model.rs` replaces it with `LEARNING` for a model that has one), `setup.wesl` the
  set-up of a file created without `--setup`. A new framework module must be
  added to `MODULES` in `model.rs`.
- `rust/src/model.rs`: compiles a model and the set-up files with the shaders; its `CHANNELS`
  and the hashes of its source and of the set-up files that a file keeps.
- `rust/tests/models/`: `still.wesl` (a tick only counts in a node's first info byte: the end-to-end tests
  use it to tell what a run wrote), `ring.wesl` (results with a closed form), `echo.wesl` (outputs with a closed
  form), `hebb.wesl` (a model that learns, with a closed form) and `kinds.wesl` (a model that does
  what the version bytes say, with the set-up files `kinds_setup.wesl` and `kinds_tenfold.wesl`).
- `rust/shaders/navigate_test.wesl`: test entry points for the helpers, compiled by `build.rs` to
  `$OUT_DIR/navigate_test.wgsl` and run by `src/shader_tests.rs`.
- `rust/src/main.rs`: entry point (parse, run, print errors).
- `rust/src/cli.rs`: command-line parsing into a `Command`.
- `rust/src/run.rs`: runs a command: safety checks, plan output, the chunk loops of each tier
  (host reads and writes in 64 MiB slices, `IO_SLICE_BYTES`), new files and in-place
  overwrites.
- `rust/src/plan.rs`: tier and chunk-size planning (pure, no I/O).
- `rust/src/format.rs`: file header encode/decode/validation, section layout, `Dimensions` and
  positions.
- `rust/src/graph_file.rs`: positioned section reads and writes, status flag, fsync, and the advisory
  lock (`flock`) that keeps two runs off one file.
- `rust/src/chunk_processor.rs`: GPU steps for one chunk (`create`; upload, `tick`, read back,
  check) and the two inbox buffers of the whole file, swapped at the end of a tick.
- `rust/src/gpu.rs`: shared host code (adapter and device pick, pipeline build with
  shader diagnostics, buffer helpers, timed dispatch).
- `rust/src/digest.rs`: the digest words of a tick computed on the host (must match
  `graph.wesl`), and SHA-256.
- `rust/src/manifest.rs`: the manifest of a run: replicas, shards, quorums, checkpoints,
  `retries`, `log` and `from`. Its hash covers every setting: change the label in `hash` with
  what a manifest holds.
- `rust/src/vote.rs`: signed votes, the commit rule and evidence (pure, like `plan.rs`).
- `rust/src/replica.rs`: one replica of a run, and `spikke sync`: the questions replicas ask
  each other (`/replica/…`), the tick with its barrier, taking a result from the group, stop.
- `rust/src/traffic.rs`: counters of what a replica exchanged, per peer and kind, and the bytes
  of each of the last seconds and of each minute of the last day in the shape the page reads.
- `rust/src/events.rs`: what happened in a run, for the page: the last 500 events, numbered so
  the page asks for those after the last it has. In memory only. A replica adds one with
  `Shared::tell` (prints it too) or `note`: neither may be called while the state's lock is
  held.
- `rust/src/live.rs`: the Unix socket a run answers the monitor of its machine on (status,
  traffic, events, records between two ticks), and the monitor's side of it; and the `.kept`
  file in the user's state directory where a run leaves its traffic history and events for the
  monitor and for the next run of the file (`keep` and `take_up` are the run's, `kept` the
  monitor's and only reads; found again for a file that was moved, by what the file is on disk:
  `Identity::moved_from`). Read-only: never add a request that changes a run. The tests give
  every run `SPIKKE_STATE_DIR`, so none writes into the home directory.
- `rust/src/watch.rs`: what a run of one process (one file, or each part of shards run
  together) answers there: `Watch`, and the view `run.rs` makes between two ticks (`show`). A
  run in the `file` tier makes none.
- `rust/src/monitor.rs`: what `spikke monitor` answers, as a function from request to
  response: the embedded page, the file list, byte ranges; the token, `Host` and `Origin` checks;
  the peers' files and requests passed on to them (through the `Peers` trait, faked in tests).
- `rust/src/monitor_server.rs`: the monitor's HTTP loop (`tiny_http`, one thread) and the token;
  with `--identity`, the socket peers connect to (a thread per connection).
- `rust/src/identity.rs`: a machine's Ed25519 key pair (`spikke key new`) and public keys.
- `rust/src/link.rs`: the encrypted link between machines: TLS 1.3 (`rustls`) where each side
  accepts only the keys it was given (a peers file, or a run's manifest), carrying questions
  (`GET`, or `POST` with a body) and their answers one after the other; a connection is kept
  for the next question, and a question on a kept connection that was closed is asked again, so
  every question must be harmless when it arrives twice. The monitor's side takes only `GET`
  (`Link::answer`); replicas use `Link::answer_questions`.
- `rust/src/web_assets.rs`: the web build embedded by `build.rs` from `web/build`, and the page
  served without one.
- `rust/src/shader_tests.rs`: GPU tests of the `navigate.wesl` helpers, each through one entry point
  of `navigate_test.wesl`, compared with the host's computation.
- `rust/src/system.rs`: total RAM and free disk space.
- `rust/src/interrupt.rs`: Ctrl-C: the stop flag checked between steps, and the file state a second
  Ctrl-C cleans up or reports before it quits.
- `rust/src/inputs.rs`: `--input`, signals from outside by the tick count that reads them. An
  input is never written to a file: `Feeds::deliver_next` in `run.rs` adds it just before the
  tick that reads it and not after the last tick of a run, so a run in pieces reads each once.
  A replica adds the next tick's at its barrier (after the vote and the snapshot) and takes
  them out of the inboxes it writes (`write_file`); replicas of a run compare `Inputs::hash`.
- `rust/src/recorder.rs`: `--record` and `--record-outputs`, the node records or the outputs of
  a range after every tick (its own file layout, with its own `VERSION`). The outputs of a tick
  (`outputs` buffer, a word per node of the chunk) are never state: nothing in a tick may read
  them, and no graph file holds them.
- `rust/src/progress.rs`: progress bars on stderr and byte formatting.
- `rust/tests/cli.rs`: end-to-end tests of the binary.

The file format version (`VERSION` in `format.rs`) must be bumped on any change to the file
layout, so older files are refused instead of misread.

Overwriting a user's file is the dangerous path: the status flag is set to "being written" and
synced before the first data write, and cleared only after the final sync. Keep that order.
Status changes go through `Interrupt` (`create_file`, `start_overwrite`, `complete_file`), so a
second Ctrl-C reports or removes the file according to the status it really has.

A Ctrl-C while ticks run never stops inside a tick: the run finishes the tick, then writes
what it reached (`tick_in_ram` and `run_shards` take the stop with `Interrupt::take_stop`; the
file tier reads and writes its chunks with a flag nobody sets and ends after the tick). Keep
that: in the file tier the file is whole only between two ticks.

## Commands

```bash
cd rust
cargo build --release
cargo run --release -- info             # list WebGPU adapters
cargo run --release -- 64x64x16 3 g.bin # new graph: a 64 × 64 × 16 space, 3 edges per node
cargo run --release -- g.bin --ticks 100   # run 100 ticks of g.bin in place
cargo run --release -- p0.bin p1.bin --ticks 100   # every shard of a network, together
cargo run --release -- 64x64x16 3 m.bin --model my.wesl   # with your own model
cargo run --release -- 64x64x16 3 k.bin --setup kinds.wesl   # set versions and info of the new records
cargo run --release -- g.bin --adapter intel   # on the adapter whose info line contains "intel"
cargo run --release -- 64x64x16 3 part.bin --shard 0/2   # only the first half of that network
cargo run --release -- p0.bin --ticks 100 --manifest run.manifest --identity 0a.key   # a replica
cargo run --release -- sync p0.bin --manifest run.manifest --identity 0a.key   # catch a file up
cargo run --release -- digest g.bin     # the tick and a SHA-256 of the network's state; only reads
cargo run --release -- monitor g.bin    # web page over graph files; needs web/build to show the page
cargo run --release -- key new a.key    # a key pair, to link monitors on different machines
cargo test --release                    # needs a GPU adapter
cargo fmt
cargo clippy --release --all-targets -- -D warnings
```

Before calling work done: `cargo fmt`, `cargo clippy --release --all-targets -- -D warnings`
clean, and `cargo test --release` passing.

Test-only environment hooks (for the integration tests; never set them in real runs):

- `SPIKKE_TEST_FREE_DISK_BYTES=<n>` replaces the measured free disk space.
- `SPIKKE_TEST_INTERRUPT_AFTER_CHUNKS=<k>` acts as Ctrl-C right after chunk step `k`. The file
  tier counts one step per chunk (read, processed and written back); the gpu and ram tiers count
  each chunk once when processed and once when written, so `k = 2n` lands after the last write.
- `SPIKKE_TEST_QUIT_AFTER_CHUNKS=<k>` acts as two Ctrl-Cs (a forced quit) right after chunk step
  `k`, counted the same way.
- `SPIKKE_TEST_REPLICA_DELAY_MS=<n>` makes a replica wait before it computes each tick;
  `SPIKKE_TEST_REPLICA_LIE_FROM_TICK=<t>` makes it vote for a result it didn't compute;
  `SPIKKE_TEST_REPLICA_FAULT_AT_TICK=<t>` flips one bit of what it computed in that tick, once;
  `SPIKKE_TEST_REPLICA_UNREACHABLE=<names>` makes its own connections to those replicas fail;
  `SPIKKE_TEST_START_GRACE_MS` and `SPIKKE_TEST_GIVE_UP_MS` shorten a replica's waits.

## Commit messages

Every commit subject follows `<type>: <message>`
([Conventional Commits](https://www.conventionalcommits.org/)), optionally
with a scope: `<type>(<scope>): <message>`.

- Types: `feat` (new feature), `fix` (bug fix), `docs`, `style` (formatting
  only), `refactor`, `perf`, `test`, `build` (Cargo, dependencies), `ci`,
  `chore`, `revert`.
- Message: imperative, lower case, no trailing period, subject ≤ 72 chars.
- Breaking change: `!` after the type (`feat!: …`) and a `BREAKING CHANGE:`
  line in the body.
- Examples: `feat(compute): fill node records`,
  `fix(gpu): fall back to wall-clock timing without timestamp queries`,
  `docs: describe buffer layout in README`.

## WebGPU conventions

- The device gets the **adapter's own limits**, not WebGPU's portable
  defaults, because buffers grow with the node and edge counts. Check sizes against
  `device.limits()` and return an error; never let wgpu's validation panic. Create buffers with
  `Gpu::buffer` and upload with `Gpu::upload`: they run inside out-of-memory and validation error
  scopes, so a failed allocation is an error, not a panic.
- Optional features (such as `TIMESTAMP_QUERY`) must have a fallback.
- Dispatch `gpu::group_count(n, WORKGROUP_SIZE)` workgroups. `Gpu::dispatch`
  spreads them over a 2D grid past 65 535, so shaders use the flat index
  `gid.x + gid.y * num_workgroups.x * WORKGROUP_SIZE` and guard `if (i < n)`.
- Storage arrays are `u32` words, but the 17-byte node records aren't
  word-aligned: neighbouring nodes share a word. Writes to a shared word from
  different invocations race; use atomics or give each invocation whole words
  (`create` and `tick` take 4 nodes = 17 words, plus their edges, per invocation: edges
  of a space with an even number of dimensions share words too, but the edges of 4 nodes are
  always whole words).
- A model holds a record's info four bytes to a word, little-endian as in the file
  (`NeuronInfo`: 4 words; `SynapseInfo`: 2, of which only the low byte of the second is kept
  and the rest reads as 0), read and written with `getNodesU32`, `setNodesU32` and the edges'
  twins, which join the parts of two storage words. Don't spread what a model changes one byte
  to a `u32`.
- An entry point's pipeline has only the bindings it uses: `Gpu::dispatch_bindings` takes each
  buffer with its binding number (`create` 0 to 4, `tick` 0 to 8 and 10 to 12, `deliver` 2, 6 and 9,
  `seal` 2, 6 and 10).
- Declare bindings once, in `bindings.wesl`, and import them. naga's Metal
  backend can't pass a storage array where a function expects a value array
  (`Position`): copy it element by element (`getFirstPosition`). A `Position` has
  `DIMENSIONS_COUNT` elements: loop over them, never index one by a constant (a model uses
  `getCoordinate` and `setCoordinate` of `api.wesl` for that).
- `target` is a reserved word in WGSL; don't use it as a name.
- Workgroup barriers must be in uniform control flow: every invocation
  reaches them.
- Pass compile-time constants as WGSL `override` constants through
  `Gpu::pipeline` (`&[("WORKGROUP_SIZE", 256.0)]`), with a default in the
  shader.
- Scalars go in a uniform params struct: `#[repr(C)]` + `bytemuck::Pod` in
  Rust, field for field the same as the WGSL struct.
- Check GPU output on the host and report GPU time from `Gpu::dispatch`.
  Compare floats with a tolerance, never `==`.

## Rust style guide

Follows the [Google Rust Style Guide](https://google.github.io/styleguide/rustguide.html)
([source](https://raw.githubusercontent.com/google/styleguide/refs/heads/gh-pages/rustguide.md)),
which builds on the official
[Rust Style Guide](https://doc.rust-lang.org/nightly/style-guide/) and
[Rust API Guidelines](https://rust-lang.github.io/api-guidelines/). Summary of
the rules that apply here (Chrome-, Android- and Fuchsia-only rules left out);
read the source for the reasoning.

### Code organization

- Name a leaf module and its file after its main item (`Foo` → `foo.rs`).
- Non-leaf modules (`mod.rs`) hold only `mod` declarations, re-exports and a
  small amount of glue code. Put real logic in leaf modules.
- No glob imports, except `use super::*` in inline `mod tests`.
- A `use` imports from one module only: `use a::b::{C, D};` yes,
  `use a::{b::C, E};` no.
- Import traits inside the function that uses them, unless used throughout
  the file.
- Call free functions from other modules qualified by module:
  `use std::mem;` + `mem::swap(..)`, not `use std::mem::swap;`.
- Import types and use them unqualified (`Buffer`, not `memory::Buffer`),
  unless the name is ambiguous (`io::Error`) or would need renaming.

### Formatting

- `rustfmt` is authoritative; settings are in `rustfmt.toml` (100 columns).
- `#[rustfmt::skip]` only for deliberate manual alignment (e.g. matrices) or
  generated code, never for personal taste.

### Ownership and inputs/outputs

- Prefer unique ownership and borrows over `Rc`/`Arc`, and borrows over
  `.clone()`, unless borrowing gets unreasonably complex.
- Take the most flexible borrowed form: `&[T]` not `&Vec<T>`, `&str` not
  `&String`, `&T` not `&Box<T>`, `Option<&T>` not `&Option<T>`.
- Returning `Vec<T>` and accepting `&[T]` is fine in application code; don't
  generalize to iterators or `impl Into<T>` without a need.
- Use an `enum` instead of a `bool` parameter when the meaning isn't obvious
  at the call site.

### Errors

- `Option` when the reason for failure is obvious; `Result` when the caller
  needs to know why (wgpu calls, I/O); `panic!` only for bugs and broken
  invariants.
- Prefer `expect("why this can't fail")` over `unwrap()`.
- Prefer pattern matching (`if let`, `let … else`) over check-then-unwrap.
- Give `assert!` a message that explains why the condition should hold or
  includes the bad value; don't just restate the condition.
- Never use `panic::catch_unwind`.

### Types and traits

- Use a newtype instead of a type alias when the meaning differs, when it's
  easy to mix values up, or when it needs its own API.
- Prefer named fields over tuples (newtypes and very local tuples excepted).
- Add trait impls when needed; use `#[derive]` over manual impls; implement
  standard traits (`FromStr`, `Default`, …) instead of look-alike methods.
- Define a trait only for generics, `impl Trait`/`dyn Trait`, or an extension
  trait (named `…Ext`). Don't use traits just to organize code.
- If you implement `len()`, implement `is_empty()` too.

### Naming

- Follow std naming: `as_`/`to_`/`into_` conversions, `foo()`/`foo_mut()`/
  `set_foo()`/`take_foo()`/`replace_foo()`/`with_foo()` accessors.
- Constructors: `new()`, `new_with_foo()`; one that returns `Result` is
  `try_new()`. Conversions: `from_foo()` paired with a `From` impl.
- No abbreviations that an outsider wouldn't know, and no dropped letters
  (`count`, not `cnt`). Well-known ones (`gpu`, `cpu`, `id`) are fine.
- Descriptive lifetime names; single letters only for simple input/output
  relationships. Generic parameter names hint at the bound.

### Documentation

- `///` on public items, `//!` at the top of a module, `//` for
  implementation notes. Markdown, full sentences.
- Say something the code doesn't: skip comments that repeat the name.
- Document panics, and invariants of anything `unsafe`.

### Unsafe

- Avoid `unsafe` unless safe code can't do it. `wgpu` and `bytemuck` cover
  everything here with safe APIs, so the crate has no `unsafe`; keep it that
  way unless there is no alternative.
- Every `unsafe` block gets a `// SAFETY:` comment explaining why it is sound;
  every `unsafe fn` gets a `# Safety` doc section.

### Other

- No unstable features; builds on stable Rust.
- Add explicit types where inference hides them, especially after `.into()`,
  `.parse()`, `.collect()` and long iterator chains. Prefer annotating the
  variable over a turbofish.
- Use short combinator chains where they help (`any`, `sum`); write a `for`
  loop when a chain gets long, branches or mutates outside state. Don't build
  chains in a `for` header; avoid `for_each`.
- Use `format!`/`write!` to join more than two strings or fill in templates.
- `#[must_use]` on functions whose result must not be ignored (unless the
  return type already is, like `Result`).
- Operator overloading only for its math/logic meaning.
- No code that runs before `main()`.

## Web application

`web/` is the page `spikke monitor` serves (the guide's "monitor" and "page" sections).
`rust/build.rs` embeds `web/build` in the binary, so after a change to the page run
`npm run build` and then build spikke again. `PUBLIC_MONITOR_URL` picks the data source: empty
(the production build) asks the server that served the page; `mock` (the default of `npm start`
and of the tests) answers from generated example data (`src/core/api/mockBaseQuery.ts`); a URL
asks that monitor, which must be started with `--dev-origin`. The request paths and answer shapes
of `mockBaseQuery.ts` and `rust/src/monitor.rs` must stay the same.

The monitor only reads, and must stay that way: no request may change a file or a run. It never
holds a file lock between requests. A request for events may wait for one (`wait=`, at most
`MAX_WAIT_SECONDS`): the monitor polls the run's socket meanwhile, the run never waits, and the
HTTP loop answers such a request on a thread of its own (`Monitor::may_wait`). A file that a run holds is answered for by the run
(`live.rs`; `Shared::live` in `replica.rs`, `Watch` in `watch.rs`), which copies its records for
the monitor only between two ticks (`keep_view`, `show`) and only while the monitor asks. The states the page names
(`domain/replica/enums`) are those of `page_state` in `replica.rs`. The kinds of event it
names (`domain/event/enums`) are those of `Kind` in `events.rs`.

The browser's side of the monitor stays on `127.0.0.1` behind the token. Machines reach each
other only over the link (`link.rs`): never add a second way in, and never let a peer's answer
reach the browser as anything but JSON or bytes. Monitors are equals: a peer is answered about
this machine's own files only (`/peer/…`), so a request is never passed on twice. The page puts
the shards of a network together (`domain/network`) and draws a space of any number of
dimensions (`domain/space`: every dimension past the third is turned into view or sliced); the
Network page also lists a section as its 32-bit words (`features/wordView`: only the rows in
view exist and only their records are asked for, so keep it free of anything that grows with
the network); a record index in a request counts within
one file, a neuron index on the page within the whole network.

```bash
cd web
npm install
npm start            # dev server
npm run build        # production build into web/build
npm test             # vitest
npm run check        # biome: lint and format check
npm run typecheck
```

Before calling web work done: `npm run check`, `npm run typecheck` and `npm test` clean.

Layers in `web/src`, each allowed to import only from those listed:

- `app/`: entry point, providers, routing. Imports anything.
- `pages/`: one folder per route (`X.page.tsx`, `useXPage.ts`, `X.css.ts`, `index.ts`). A page
  composes features and holds no logic of its own beyond its hook. Imports anything below.
- `features/`: one capability each (`api/`, `store/`, `components/`, `hooks/`, `utils/`,
  `constants/`, `index.ts` as the public API). Imports domain, shared, core, design system. A
  feature doesn't import another feature; the page connects them.
- `domain/`: entities and pure logic (`space`, `record`, `replica`, `network`, `traffic`, `event`), no React. Imports
  shared and core. `domain/record/constants` must match `rust/src/format.rs`.
- `designSystem/`: the components of `@neuint/system-ui`, re-exported as `@ds`, and the tokens
  (its palette) for the app's own layout. Import components from `@ds`, never from the package.
  Add a component of our own only when the library has none; no Tailwind, no other UI library.
- `shared/`: generic helpers. Imports core.
- `core/`: store, the one API (`monitorApi`, features inject endpoints), routes, page layout.
  `core/store/store.ts` lists the feature reducers; nothing else in core imports a feature.

Conventions: components are `Name.component.tsx` with styles in `Name.css.ts` (Vanilla Extract,
design tokens only, for layout and what the library doesn't cover) and props in `Name.props.d.ts`; a Redux slice has its own folder with
`xSlice.ts`, `xSlice.types.d.ts`, `xSlice.selectors.ts`, `tests/`, `index.ts`; data from the API
goes into the store unprocessed and is shaped in selectors, hooks or domain utilities; tests sit
in a `tests/` folder next to what they test; imports use the aliases (`@core`, `@domain/*`,
`@features/*`, `@ds`, `@shared/*`, `@pages/*`, `@testing`).

## Documentation site

`site/` builds into `docs/` (`npm run build` removes `docs/static` and writes the page,
`index.html`, and its assets again). Every component comes from
`@neuint/system-ui`, re-exported by `src/ds.ts`: import from there, never from the package, and
add a component of our own only when the library has none. `src/site.css` holds the layout and
the drawings the library has no part for (byte rows, bars, lanes), in the library's colours.

- `src/model/`: the rules the guide's calculators repeat, pure and tested: `space.ts` and
  `header.ts` (`rust/src/format.rs`), `plan.ts` (`rust/src/plan.rs`), `dispatch.ts`
  (`rust/src/gpu.rs`), `stitch.ts` (`web/src/domain/network`). Change them with the code they
  repeat.
- `src/components/`: the page layout and the parts every section uses (`Section`, `Lab`, `Field`,
  `Out`, `DataTable`, …).
- `src/pages/Guide/`: the site's one page. `sections/` is the text, `labs/` the interactive
  blocks, one component each.
  The guide is the one detailed description of what is built: the READMEs are entry points
  that link into it, so a detail goes into the guide, once, and other places point at it.
  `sections/nav.ts` (`GROUPS`) is the only list of sections and their order: numbers come from
  it, so write `title('id')` for a section's title and `<Ref to="id" />` for a pointer to it,
  never a number. Change the guide with the code it describes.
- `src/pages/Guide/labs/network.ts` (with `svg.ts`) changes its SVG directly, sixty times a
  second; everything else is React. A page beside the guide needs an entry in
  `rsbuild.config.ts`.

```bash
cd site
npm install
npm start            # dev server
npm run build        # into ../docs
npm test             # vitest, the model
npm run check        # biome: lint and format check
npm run typecheck
```

Before calling documentation work done: `npm run check`, `npm run typecheck` and `npm test`
clean, then `npm run build`, and look at the page in a browser.
