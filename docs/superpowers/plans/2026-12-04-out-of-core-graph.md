# Out-of-core Graph Processing Implementation Plan

> **For agentic workers:** REQUIRED SUB-SKILL: Use superpowers:subagent-driven-development (recommended) or superpowers:executing-plans to implement this plan task-by-task. Steps use checkbox (`- [ ]`) syntax for tracking.

**Goal:** Process node/edge graphs of any size up to free disk space on the GPU in chunks, keeping data on the GPU, in RAM or in the result file (best tier that fits), and save the result to one binary graph file that can be processed again in place.

**Architecture:** Pure modules decide (`format`: file header; `plan`: tier and chunk size; `cli`: arguments). I/O modules act (`graph_file`: positioned reads/writes of the two sections; `chunk_processor`: upload, dispatch, read back one chunk). `run` ties them together in four flows (new/existing × in-memory/in-file), with `progress` bars and an `interrupt` flag.

**Tech Stack:** Rust 2024, `wgpu` 30 (WGSL), `bytemuck`, `pollster`; new: `indicatif` 0.18, `ctrlc` 3, `sysinfo` 0.40 (`default-features = false`, features `system`, `disk`); dev: `tempfile` 3.

**Spec:** `docs/superpowers/specs/2026-12-04-out-of-core-graph-design.md`. Read it first; this plan argues from it.

## Global Constraints

- Little-endian file format v1: 64-byte header, magic `SPIKKEGR`, version `1`, status `0` complete / `1` being written, node record 12 bytes, edge record 14 bytes; sections back to back, no padding.
- No `unsafe` anywhere (CLAUDE.md rule).
- Positioned I/O via `std::os::unix::fs::FileExt` (`read_exact_at`, `write_all_at`): macOS and Linux only.
- Every I/O error is a `Result` error naming the path and operation; never panic or die on a signal for disk errors.
- Results and plan go to stdout; warnings, progress bars and errors go to stderr.
- Each task ends with `cargo fmt`, `cargo clippy --release --all-targets -- -D warnings` clean, `cargo test --release` passing (tests need a GPU adapter; the dev Mac has one).
- New modules are declared in `main.rs` with `#[allow(dead_code)] // wired up in Task 6` until Task 6 wires them in; Task 6 removes every such attribute.
- Commit after each task, subject `<type>(<scope>): <message>` (CLAUDE.md), body ending with `Co-Authored-By: Claude Opus 5.5 <noreply@anthropic.com>`.
- Test-only environment hooks (documented in CLAUDE.md in Task 7): `SPIKKE_TEST_FREE_DISK_BYTES=<n>` replaces the measured free disk space; `SPIKKE_TEST_INTERRUPT_AFTER_CHUNKS=<k>` acts as Ctrl-C right after chunk `k` finishes.

## Review Focus

1. Shared-memory GPUs (Apple Silicon) report storage bindings larger than 4 GiB; WGSL indexes `array<u32>` with `u32`, so word indices past 2³² would wrap silently → clamp the binding cap to 4 GiB − 4 (test in Task 2).
2. `PATH` is read-only or a directory → clear error naming the path before any GPU work, file untouched (test in Task 7).
3. `NODES`/`EDGES` so large the file size overflows `u64` → clear "graph too large" error, not a wrap or panic (test in Task 5).
4. `OUT` inside a folder that doesn't exist → clear error before any GPU work, nothing created (test in Task 6).
5. Ctrl-C while an existing RAM-tier file is still being processed (before overwriting starts) → file byte-identical, message says unchanged (test in Task 7).

---

### Task 1: File format (`format.rs`)

**Files:**
- Create: `src/format.rs` (with `#[cfg(test)] mod tests`)
- Modify: `src/main.rs` (declare `mod format;`)

**Interfaces:**
- Produces:
  - `pub const HEADER_BYTES: u64 = 64; pub const NODE_BYTES: u64 = 12; pub const EDGE_BYTES: u64 = 14;`
  - `#[derive(Clone, Copy, Debug, PartialEq, Eq)] pub struct Shape { pub nodes: u64, pub edges_per_node: u64 }`
  - `Shape::try_new(nodes: u64, edges_per_node: u64) -> gpu::Result<Shape>`: errors on a zero count and on `u64` overflow of `file_len`.
  - `Shape::{node_section_bytes, edge_section_bytes, total_bytes, edge_section_offset, file_len}(&self) -> u64`; node section offset is `HEADER_BYTES`.
  - `#[derive(Clone, Copy, Debug, PartialEq, Eq)] pub enum Status { Complete, Writing }`
  - `pub struct Header { pub shape: Shape, pub status: Status }` with `encode(&self) -> [u8; 64]` and `decode(bytes: &[u8; 64], file_len: u64) -> Result<Header, FormatError>`.
  - `pub enum FormatError { NotSpikke, UnknownVersion(u32), UnknownStatus(u32), BadRecordSizes { node: u32, edge: u32 }, ZeroCount, LengthMismatch { expected: u64, actual: u64 }, Interrupted }` implementing `Display` + `std::error::Error`.
- `decode` checks, in order: magic, version, status value, record sizes, counts, length; status `1` → `Interrupted`. So a successfully decoded header is always `Complete`, and `Writing` is only ever encoded.

- [ ] **Step 1: Write the failing tests**

```rust
#[test]
fn encode_lays_out_fields_little_endian() {
    let header = Header { shape: Shape::try_new(1001, 3).unwrap(), status: Status::Complete };
    let bytes = header.encode();
    assert_eq!(&bytes[0..8], b"SPIKKEGR");
    assert_eq!(&bytes[8..12], &1u32.to_le_bytes());
    assert_eq!(&bytes[12..16], &0u32.to_le_bytes());
    assert_eq!(&bytes[16..24], &1001u64.to_le_bytes());
    assert_eq!(&bytes[24..32], &3u64.to_le_bytes());
    assert_eq!(&bytes[32..36], &12u32.to_le_bytes());
    assert_eq!(&bytes[36..40], &14u32.to_le_bytes());
    assert!(bytes[40..].iter().all(|&b| b == 0));
}

#[test]
fn shape_sizes() {
    let shape = Shape::try_new(1001, 3).unwrap();
    assert_eq!(shape.node_section_bytes(), 12_012);
    assert_eq!(shape.edge_section_bytes(), 42_042);
    assert_eq!(shape.edge_section_offset(), 64 + 12_012);
    assert_eq!(shape.file_len(), 64 + 12_012 + 42_042);
}

#[test]
fn decode_round_trips() { /* encode Complete, decode with shape.file_len() → equal header */ }

#[test]
fn decode_rejections() {
    // Each case starts from a valid encoded header, changes one thing, and checks the error:
    // magic b"NOTSPIKE"                 → NotSpikke,      Display contains "not a spikke graph file"
    // version 2                          → UnknownVersion(2)
    // status 1                           → Interrupted,    Display contains "interrupted while overwriting"
    // status 7                           → UnknownStatus(7)
    // record sizes 16/14                 → BadRecordSizes { node: 16, edge: 14 }
    // node count 0                       → ZeroCount
    // file_len = expected - 1            → LengthMismatch, Display contains "truncated or damaged"
}

#[test]
fn shape_rejects_zero_and_overflow() {
    assert!(Shape::try_new(0, 3).is_err());
    assert!(Shape::try_new(3, 0).is_err());
    let err = Shape::try_new(u64::MAX, 2).unwrap_err().to_string();
    assert!(err.contains("graph too large"), "{err}");
}
```

- [ ] **Step 2: Run tests to verify they fail**

Run: `cargo test --release format::`
Expected: compile errors (`Shape`, `Header` not defined).

- [ ] **Step 3: Implement `src/format.rs`**

Use checked arithmetic in `Shape::try_new` so every later method can compute with plain operators. Error texts:
- `NotSpikke`: `not a spikke graph file`
- `UnknownVersion`: `unsupported graph file version {v}`
- `UnknownStatus`: `file is truncated or damaged: unknown status {s}`
- `BadRecordSizes`: `unexpected record sizes {node}/{edge} bytes (expected 12/14)`
- `ZeroCount`: `node count and edges per node must be at least 1`
- `LengthMismatch`: `file is truncated or damaged: {actual} bytes, expected {expected}`
- `Interrupted`: `an earlier run was interrupted while overwriting this file; its contents are corrupted`
- overflow: `graph too large: {nodes} nodes × {edges} edges per node overflows 64-bit sizes`

- [ ] **Step 4: Run tests, fmt and clippy**

Run: `cargo test --release format:: && cargo fmt && cargo clippy --release --all-targets -- -D warnings`
Expected: all format tests pass; clippy clean.

- [ ] **Step 5: Commit**

```bash
git add src/format.rs src/main.rs
git commit -m "feat(format): add graph file header and section layout"
```

---

### Task 2: Tier and chunk planning (`plan.rs`)

**Files:**
- Create: `src/plan.rs` (with tests)
- Modify: `src/main.rs` (declare `mod plan;`)

**Interfaces:**
- Consumes: `format::{Shape, NODE_BYTES, EDGE_BYTES}`.
- Produces:
  - `#[derive(Clone, Copy, Debug, PartialEq, Eq)] pub struct GpuLimits { pub binding_cap: u64, pub max_buffer_size: u64, pub shared_memory: bool }`
  - `GpuLimits::new(max_storage_buffer_binding_size: u64, max_buffer_size: u64, shared_memory: bool) -> GpuLimits`: `binding_cap = min(both, 4 GiB − 4 = 4_294_967_292)`.
  - `#[derive(Clone, Copy, Debug, PartialEq, Eq)] pub struct Budgets { pub gpu_bytes: u64, pub ram_bytes: u64 }`
  - `Budgets::resolve(limits: &GpuLimits, total_ram: u64, ram_override: Option<u64>, gpu_override: Option<u64>) -> Budgets`. RAM defaults to `total_ram / 2`. GPU defaults to `max_buffer_size`, or, on shared memory, to `min(max_buffer_size, ram_bytes / 4)` using the resolved RAM budget.
  - `#[derive(Clone, Copy, Debug, PartialEq, Eq)] pub enum Tier { Gpu, Ram, File }` with `Display` = `gpu` / `ram` / `file`.
  - `#[derive(Clone, Copy, Debug, PartialEq, Eq)] pub struct Plan { pub tier: Tier, pub chunk_nodes: u64, pub chunk_count: u64 }`
  - `pub fn plan(shape: Shape, limits: &GpuLimits, budgets: &Budgets) -> gpu::Result<Plan>`
  - `Plan::chunks(&self, shape: Shape) -> impl Iterator<Item = std::ops::Range<u64>>`: node ranges, the last one shorter.

Algorithm (spec, "Tier selection and chunk planning"):

```
P = 12 + 14·E
H(tier) = 2·P + (P if tier == File) + (P if limits.shared_memory)
C(tier) = min(binding_cap / 12, binding_cap / (14·E), gpu_bytes / P, ram_bytes / H(tier))
          → 0: none fits; 1: 1; otherwise round down to even; then min(N)
RAM-tier condition: C(Ram) ≥ 1 and total + C(Ram)·H(Ram) ≤ ram_bytes
  → tier = Gpu if C(Ram) ≥ N else Ram, chunk_nodes = C(Ram)
otherwise C(File) ≥ 1 → File, chunk_nodes = C(File)
otherwise error naming the limit
chunk_count = ceil(N / chunk_nodes)
```

The error for `C = 0` names whichever bound is zero. When `14·E > binding_cap`, the text contains `per-buffer limit`: `one node's edges need {14·E} bytes, more than the GPU's per-buffer limit of {binding_cap}`. Other bounds: `… more than the GPU budget of …` / `… more than the RAM budget of …`.

- [ ] **Step 1: Write the failing tests** (values from the spec's formulas; `RADEON = GpuLimits::new(3_221_225_472, 3_221_225_472, false)`, `GIB = 1 << 30`)

```rust
#[test] fn small_graph_fits_gpu() {
    // budgets gpu 3 GiB, ram 8 GiB; shape 1000 × 3
    assert_eq!(plan(shape(1000, 3), &RADEON, &budgets(3 * GIB, 8 * GIB)).unwrap(),
               Plan { tier: Tier::Gpu, chunk_nodes: 1000, chunk_count: 1 });
}
#[test] fn odd_node_count_in_one_chunk() { /* 1001 × 3, same budgets → Gpu, 1001, 1 */ }
#[test] fn ram_tier_rounds_chunk_down_to_even() {
    // gpu 512 MiB, ram 8 GiB; 130_000_000 × 3 → Ram, 9_942_052, 14
}
#[test] fn shared_memory_counts_gpu_buffers_against_ram() {
    // same as above with shared_memory = true → File, 9_942_052, 14
}
#[test] fn file_tier_when_data_exceeds_ram() {
    // gpu 512 MiB, ram 8 GiB; 1_000_000_000 × 3 → File, 9_942_052, 101
}
#[test] fn exact_multiple_of_chunk() {
    // gpu 512 MiB, ram 8 GiB; 19_884_104 × 3 → Ram, 9_942_052, 2
}
#[test] fn single_node_chunks_when_only_one_fits() {
    // gpu 3 GiB, ram 8 GiB; 5 × 200_000_000 → File, 1, 5
}
#[test] fn rejects_node_larger_than_per_buffer_limit() {
    // 1 × 300_000_000 → Err containing "per-buffer limit"
}
#[test] fn chunks_cover_all_nodes() {
    // Plan { Ram, 74, 14 } over 1001 nodes: 14 ranges, first 0..74, last 962..1001, contiguous
}
#[test] fn default_budgets() {
    // RADEON, total RAM 16 GiB, no overrides → ram 8 GiB, gpu 3_221_225_472
    // shared (12 GiB, 12 GiB, true), 16 GiB → ram 8 GiB, gpu 2 GiB
    // shared, ram override 4 GiB → gpu 1 GiB; gpu override 100 → gpu 100
}
#[test] fn binding_cap_clamped_to_u32_words() {
    assert_eq!(GpuLimits::new(48 * GIB, 48 * GIB, true).binding_cap, 4_294_967_292);
}
```

- [ ] **Step 2: Run tests to verify they fail**

Run: `cargo test --release plan::`
Expected: compile errors (`plan`, `GpuLimits` not defined).

- [ ] **Step 3: Implement `src/plan.rs`** as specified above.

- [ ] **Step 4: Run tests, fmt and clippy**

Run: `cargo test --release plan:: && cargo fmt && cargo clippy --release --all-targets -- -D warnings`
Expected: pass; clean.

- [ ] **Step 5: Commit**

```bash
git add src/plan.rs src/main.rs
git commit -m "feat(plan): choose storage tier and chunk size from limits"
```

---

### Task 3: Graph file I/O (`graph_file.rs`)

**Files:**
- Create: `src/graph_file.rs` (with tests using `tempfile`)
- Modify: `Cargo.toml` (`[dev-dependencies] tempfile = "3"`), `src/main.rs` (declare `mod graph_file;`)

**Interfaces:**
- Consumes: `format::{Header, Shape, Status, HEADER_BYTES}`.
- Produces:
  - `#[derive(Clone, Copy, Debug, PartialEq, Eq)] pub enum Section { Nodes, Edges }`
  - `pub struct GraphFile { path: PathBuf, file: File, shape: Shape }`
  - `GraphFile::create_new(path: &Path, shape: Shape) -> gpu::Result<GraphFile>`: `create_new(true)`, writes the header with `Status::Writing`, `set_len(shape.file_len())`.
  - `GraphFile::open(path: &Path) -> gpu::Result<GraphFile>`: opens read + write, decodes the header against the file's length.
  - `GraphFile::check_readable(path: &Path) -> gpu::Result<Shape>`: opens read-only and decodes the header (used for planning before touching the file).
  - `shape(&self) -> Shape`, `path(&self) -> &Path`
  - `set_status(&mut self, status: Status) -> gpu::Result<()>`: rewrites the 4 status bytes at offset 12, then `sync_data`.
  - `read_at(&self, section: Section, offset: u64, buf: &mut [u8]) -> gpu::Result<()>` and `write_at(&mut self, section: Section, offset: u64, buf: &[u8]) -> gpu::Result<()>`: offset relative to the section start.
  - `sync(&self) -> gpu::Result<()>`: `sync_all`.
- Every error is prefixed with the path and operation, e.g. `writing edge section of big.bin at offset 1234: No space left on device`; header errors read `big.bin: <FormatError>`.

- [ ] **Step 1: Write the failing tests**

```rust
#[test] fn create_new_writes_header_and_full_length() {
    // create_new(dir/"g.bin", 1001×3): file len == shape.file_len(); bytes[12..16] == 1u32 (Writing)
}
#[test] fn create_new_refuses_existing_file() { /* second create_new on same path is Err */ }
#[test] fn status_complete_then_open_round_trips_sections() {
    // create_new, write_at(Nodes, 12, &[1;12]), write_at(Edges, 14, &[2;14]), set_status(Complete), drop;
    // open → shape equal; read_at both ranges → same bytes
}
#[test] fn open_refuses_interrupted_file() {
    // create_new and drop without set_status(Complete); open → Err containing "interrupted while overwriting"
}
#[test] fn open_error_names_path() { /* open(dir/"missing.bin") → Err containing "missing.bin" */ }
```

- [ ] **Step 2: Run tests to verify they fail**

Run: `cargo test --release graph_file::`
Expected: compile errors.

- [ ] **Step 3: Implement `src/graph_file.rs`** with `std::os::unix::fs::FileExt`.

- [ ] **Step 4: Run tests, fmt and clippy**

Run: `cargo test --release graph_file:: && cargo fmt && cargo clippy --release --all-targets -- -D warnings`
Expected: pass; clean.

- [ ] **Step 5: Commit**

```bash
git add Cargo.toml Cargo.lock src/graph_file.rs src/main.rs
git commit -m "feat(graph-file): add positioned section reads and writes"
```

---

### Task 4: GPU chunk processing (`chunk_processor.rs`, `shaders/graph.wgsl`)

**Files:**
- Create: `shaders/graph.wgsl`, `src/chunk_processor.rs` (with GPU tests)
- Modify: `src/gpu.rs`, `src/main.rs` (declare `mod chunk_processor;`)

**Interfaces:**
- Consumes: `format::{Shape, NODE_BYTES, EDGE_BYTES}`, `plan::GpuLimits`.
- Produces in `gpu.rs`:
  - `Gpu::storage` buffers gain `BufferUsages::COPY_DST`.
  - `Gpu::upload(&self, buffer: &Buffer, data: &[u8])`: `queue.write_buffer` at offset 0. A length that isn't a multiple of 4 gets a zero-padded 4-byte tail.
  - `Gpu::read_into(&self, buffer: &Buffer, out: &mut [u8]) -> Result<()>`: copies `out.len()` rounded up to 4 into staging, maps it, copies `out.len()` bytes.
  - `Gpu::plan_limits(&self) -> plan::GpuLimits`: `shared_memory = matches!(device_type, IntegratedGpu | Cpu)`.
  - Keep `Gpu::read` until Task 6 (old `compute.rs` still uses it).
- Produces in `chunk_processor.rs`:
  - `pub struct ChunkProcessor<'gpu>`: owns the pipeline, `nodes`/`edges` storage buffers sized for `chunk_nodes`, and a params uniform.
  - `ChunkProcessor::try_new(gpu: &'gpu Gpu, shape: Shape, chunk_nodes: u64) -> Result<Self>`
  - `process(&mut self, first_node: u64, nodes: &mut [u8], edges: &mut [u8]) -> Result<Duration>`: the slices hold exactly the chunk's records (`12·count` and `14·count·E` bytes). It uploads, writes params, dispatches `gpu::group_count(count, 256)`, reads both back into the slices, then checks the placeholder.
- Shader `graph.wgsl` (entry `process`, `override WORKGROUP_SIZE = 256u`). Bindings: 0 `nodes: array<u32>` (read_write), 1 `edges: array<u32>` (read_write), 2 uniform `Params { node_count: u32, edges_per_node: u32, first_node_low: u32, _pad: u32 }`. Flat index as in `compute.wgsl`. Per node: `nodes[3n] = first_node_low + n` (wrapping), `nodes[3n+1] += 1u`. `edges` is kept in the layout via `_ = arrayLength(&edges);`.
- Placeholder check: before upload, save word 1 of every node in the chunk. After read-back, word 0 must equal `(first_node + i) as u32` and word 1 the saved value `wrapping_add(1)`. A mismatch is an error: `node {global}: placeholder check failed (word0 {a}, word1 {b})`.

- [ ] **Step 1: Write the failing tests** (in `chunk_processor.rs`, using `Gpu::try_new()`)

```rust
#[test] fn stamps_index_and_counts_runs() {
    // shape 1001×3, chunk_nodes 74; zeroed node/edge Vecs for the range 962..1001 (39 nodes, odd);
    // process(962, ..) twice → word0 of node k == 962 + k, word1 == 2, edge bytes unchanged (zeros)
}
#[test] fn upload_and_read_pad_odd_lengths() {
    // Gpu::storage(16), upload 14 bytes [1..=14], read_into a 14-byte buffer → same bytes
}
```

- [ ] **Step 2: Run tests to verify they fail**

Run: `cargo test --release chunk_processor::`
Expected: compile errors.

- [ ] **Step 3: Implement the `gpu.rs` additions, `shaders/graph.wgsl` and `src/chunk_processor.rs`.**

- [ ] **Step 4: Run tests, fmt and clippy**

Run: `cargo test --release chunk_processor:: && cargo fmt && cargo clippy --release --all-targets -- -D warnings`
Expected: pass; clean.

- [ ] **Step 5: Commit**

```bash
git add shaders/graph.wgsl src/chunk_processor.rs src/gpu.rs src/main.rs
git commit -m "feat(gpu): process one node chunk with upload and read-back"
```

---

### Task 5: Command line (`cli.rs`)

**Files:**
- Create: `src/cli.rs` (with tests)
- Modify: `src/main.rs` (declare `mod cli;`)

**Interfaces:**
- Consumes: `format::Shape`.
- Produces:
  - `#[derive(Clone, Debug, PartialEq, Eq, Default)] pub struct Options { pub ram_budget: Option<u64>, pub gpu_budget: Option<u64>, pub allow_low_disk: bool }`
  - `#[derive(Clone, Debug, PartialEq, Eq)] pub enum Command { Help, Info, New { shape: Shape, out: PathBuf, options: Options }, Process { path: PathBuf, options: Options } }`
  - `pub fn parse(args: &[String]) -> gpu::Result<Command>`
  - `pub fn parse_size(text: &str) -> gpu::Result<u64>`: plain bytes or `K`/`M`/`G` suffix (powers of 1024, case-insensitive); rejects 0, overflow and junk.
- Rules: flags may appear anywhere. No positionals, `-h` or `--help` → `Help`. `info` alone → `Info`. One positional → `Process`. Two or three → `New`, with `out` defaulting to `graph.bin`. Anything else is an error ending `(try --help)`. `--allow-low-disk` with `New` is an error: `--allow-low-disk only applies when overwriting a file in place`. Counts parse as `u64` and go through `Shape::try_new`.

- [ ] **Step 1: Write the failing tests**

```rust
#[test] fn parses_new_with_default_out() {
    // ["1000","3"] → New { shape 1000×3, out "graph.bin", options default }
}
#[test] fn parses_new_with_out_and_budgets_anywhere() {
    // ["--gpu-budget","4K","1000","3","a.bin","--ram-budget","16K"] → New{.., out "a.bin", ram 16384, gpu 4096}
}
#[test] fn parses_process_with_allow_low_disk() { /* ["g.bin","--allow-low-disk"] → Process{.., allow_low_disk: true} */ }
#[test] fn info_and_help() { /* [] / ["-h"] / ["--help"] → Help; ["info"] → Info */ }
#[test] fn rejects_bad_input() {
    // ["0","3"], ["10","x"], ["1","2","3","4"], ["1000","3","--allow-low-disk"], ["g.bin","--ram-budget"]
    // → Err each; ["18446744073709551615","2"] → Err containing "graph too large"
}
#[test] fn sizes() {
    // "512"→512, "4K"→4096, "16k"→16384, "2M"→2097152, "1G"→1073741824; "0", "G", "1T", "99999999999G" → Err
}
```

- [ ] **Step 2: Run tests to verify they fail**

Run: `cargo test --release cli::`
Expected: compile errors.

- [ ] **Step 3: Implement `src/cli.rs`.**

- [ ] **Step 4: Run tests, fmt and clippy**

Run: `cargo test --release cli:: && cargo fmt && cargo clippy --release --all-targets -- -D warnings`
Expected: pass; clean.

- [ ] **Step 5: Commit**

```bash
git add src/cli.rs src/main.rs
git commit -m "feat(cli): parse new-graph and in-place commands with budgets"
```

---

### Task 6: Runner for new graphs, progress, interrupts, wiring

**Files:**
- Create: `src/run.rs`, `src/progress.rs`, `src/interrupt.rs`, `src/system.rs`, `tests/cli.rs`
- Modify: `Cargo.toml` (`indicatif = "0.18"`, `ctrlc = "3"`, `sysinfo = { version = "0.40", default-features = false, features = ["system", "disk"] }`), `src/main.rs` (dispatch `cli::parse` → `run::run`; drop all `#[allow(dead_code)]` and `mod compute`), `src/gpu.rs` (remove `Gpu::read` if unused)
- Delete: `src/compute.rs`, `shaders/compute.wgsl`

**Interfaces:**
- Consumes: everything from Tasks 1–5.
- Produces:
  - `system.rs`: `pub fn total_ram_bytes() -> u64`; `pub fn free_disk_bytes(path: &Path) -> gpu::Result<u64>`. The path is a file or the folder a new file goes into; it picks the disk with the longest mount-point prefix of the canonical path. `SPIKKE_TEST_FREE_DISK_BYTES` overrides the result.
  - `progress.rs`: `#[derive(Clone, Copy, Debug, PartialEq, Eq)] pub enum Phase { Loading, Processing, Writing, Overwriting }` (Display lowercase); `pub struct Progress`; `Progress::start(phase: Phase, total_bytes: u64) -> Progress`; `advance(&self, bytes: u64)`; `finish(self)`; `pub fn human_bytes(bytes: u64) -> String` (decimal units, one decimal: `116.9 GB`, `54.1 KB`, `512 B`). Bars draw on stderr (indicatif hides them when stderr isn't a terminal).
  - `interrupt.rs`: `pub struct Interrupt`; `Interrupt::install() -> gpu::Result<Interrupt>` (`ctrlc` handler sets an `AtomicBool`; if already set, `std::process::exit(130)`; reads `SPIKKE_TEST_INTERRUPT_AFTER_CHUNKS`); `chunk_done(&self)` (counts, and sets the flag when the hook count is reached); `is_set(&self) -> bool`.
  - `run.rs`: `pub fn run(command: Command) -> gpu::Result<()>`. In this task it handles `Help`, `Info`, `New`; `Process` returns `Err("not implemented yet")` until Task 7.
- `New` flow (spec "Run flow" 1 and 2), in this order, with checks before any GPU work:
  1. `out` exists → Err `{out} exists; pass it alone to process it in place, or choose another name`.
  2. `out`'s parent folder missing → Err `{out}: folder {parent} doesn't exist`.
  3. Gpu, budgets (`Budgets::resolve` with `system::total_ram_bytes()` and the options), plan.
  4. Free disk < `shape.file_len()` → Err `{out} needs {human} free; {human} free on its disk`.
  5. Print `Using {gpu.describe()}`, `{out}: {N} nodes × {E} edges per node = {human_bytes(total)}`, `tier: {tier} (RAM budget {human}, GPU budget {human}), {human_bytes(chunk_nodes·P)} per chunk, {chunk_count} chunks`.
  6. **Gpu/Ram tier:** zeroed `Vec<u8>` sections; chunk loop with a `Processing` bar; `interrupt.chunk_done()` after each chunk; if set → Err `interrupted: nothing was written`. Then `GraphFile::create_new`, write the sections chunk by chunk with a `Writing` bar, checking the interrupt between chunks (set → delete `out`, Err `interrupted: {out} was not created`). `sync`, `set_status(Complete)`.
  7. **File tier:** `GraphFile::create_new`; per chunk: `read_at` both ranges into reusable `Vec`s, `process`, `write_at`, `chunk_done`; `Writing` bar. Interrupt or any error → delete `out`, then Err. At the end `sync`, `set_status(Complete)`.
  8. Print `done: {out} written in {elapsed:.1?}, all {N} nodes processed`.
- `tests/cli.rs` helper: `fn spikke(args: &[&str], env: &[(&str, &str)]) -> std::process::Output` using `env!("CARGO_BIN_EXE_spikke")`, plus `fn node_word(file: &[u8], node: u64, word: u64) -> u32` reading little-endian at `64 + 12·node + 4·word`.

- [ ] **Step 1: Write the failing integration tests** in `tests/cli.rs` (each in a `tempfile::tempdir()`)

```rust
#[test] fn all_tiers_write_identical_files() {
    // a.bin: ["1001","3", a]                                    → stdout contains "tier: gpu"
    // b.bin: ["1001","3", b, "--gpu-budget","4K"]                → "tier: ram"
    // c.bin: ["1001","3", c, "--gpu-budget","4K","--ram-budget","16K"] → "tier: file"
    // all exit 0; fs::read(a) == fs::read(b) == fs::read(c); len == 64 + 54_054
    // status bytes [12..16] == 0; node_word(a, 1000, 0) == 1000; node_word(a, 1000, 1) == 1
}
#[test] fn refuses_existing_out() {
    // create a.bin, run again with same OUT → non-zero, stderr contains "exists", file bytes unchanged
}
#[test] fn refuses_out_in_missing_folder() {
    // OUT dir/"nope"/"a.bin" → non-zero, stderr contains "doesn't exist", nothing created
}
#[test] fn refuses_new_out_without_disk_space() {
    // env SPIKKE_TEST_FREE_DISK_BYTES=10, ["1000","3", n] → non-zero, stderr contains "needs", n absent
}
#[test] fn interrupted_new_file_is_removed() {
    // env SPIKKE_TEST_INTERRUPT_AFTER_CHUNKS=3, file tier args as c.bin → non-zero,
    // stderr contains "was not created", path absent
}
```

- [ ] **Step 2: Run tests to verify they fail**

Run: `cargo test --release --test cli`
Expected: FAIL (the binary still runs the old two-argument job; `tier:` lines missing).

- [ ] **Step 3: Implement `system.rs`, `progress.rs`, `interrupt.rs`, `run.rs`; rewire `main.rs`; delete `compute.rs` and `compute.wgsl`; drop the now-unused `Gpu::read`.**

`print_usage` (in `run.rs` or `main.rs`) documents both forms, the budgets and `--allow-low-disk`.

- [ ] **Step 4: Run the whole suite, fmt and clippy**

Run: `cargo fmt && cargo clippy --release --all-targets -- -D warnings && cargo test --release`
Expected: all unit and integration tests pass; no `allow(dead_code)` left (`grep -rn "allow(dead_code)" src` prints nothing).

- [ ] **Step 5: Commit**

```bash
git add -A
git commit -m "feat(run): create graphs on GPU, RAM or file tier with progress"
```

---

### Task 7: Processing existing files in place, docs

**Files:**
- Modify: `src/run.rs`, `tests/cli.rs`, `README.md`, `CLAUDE.md`

**Interfaces:**
- Consumes: Tasks 1–6.
- `Process` flow (spec "Run flow" 3 and 4, and "Free disk space"), checks before any GPU work:
  1. `GraphFile::check_readable(path)` → shape (header errors surface here, prefixed with the path). Then `GraphFile::open(path)` to prove the file is writable, before planning. A read-only file errors here, untouched.
  2. Gpu, budgets, plan; print the same three lines as `New` (with `path`).
  3. Free disk < `shape.file_len()` and not `allow_low_disk` → Err `{path} needs up to {human} free to be overwritten safely (macOS snapshots can keep the old blocks); {human} free. Free up space, or pass --allow-low-disk to overwrite anyway.`
  4. **Gpu/Ram tier:** `Loading` bar reading both sections into RAM; chunk loop (`Processing`), with an interrupt → Err `interrupted: {path} unchanged`. Then the warning on stderr: `WARNING: {path} is now being overwritten. Interrupting (Ctrl-C, crash, power loss) leaves it corrupted.`, plus ` The disk may also fill up before it finishes.` when `allow_low_disk` and space is short. Then `set_status(Writing)`, write sections chunk by chunk (`Overwriting`). An interrupt after a chunk's write → Err `interrupted: {path} is corrupted ({k} of {n} chunks done)`. Then `sync`, `set_status(Complete)`.
  5. **File tier:** the warning first, `set_status(Writing)`, then per chunk: read, process, write back, `chunk_done` (`Overwriting` bar). Interrupt → the same corrupted message. Then `sync`, `set_status(Complete)`.
  6. Print `done: {path} overwritten in {elapsed:.1?}, all {N} nodes processed`.

- [ ] **Step 1: Write the failing integration tests** in `tests/cli.rs`

```rust
#[test] fn processing_in_place_counts_runs_across_tiers() {
    // create g.bin (1001×3); run ["g.bin"] (gpu tier), then ["g.bin","--gpu-budget","4K","--ram-budget","16K"] (file tier)
    // → both exit 0; stderr of each contains "WARNING: " and "being overwritten";
    // node_word(g, k, 0) == k and node_word(g, k, 1) == 3 for k in {0, 500, 1000}; status == 0
}
#[test] fn refuses_damaged_files() {
    // truncated by 1 byte → "truncated or damaged"; magic overwritten → "not a spikke graph file";
    // status byte 12 set to 1 → "interrupted while overwriting"; each: non-zero, file bytes unchanged
}
#[test] fn refuses_low_disk_unless_allowed() {
    // env SPIKKE_TEST_FREE_DISK_BYTES=10, ["g.bin"] → non-zero, stderr contains "--allow-low-disk", file unchanged
    // same env + "--allow-low-disk" → exit 0, stderr contains "disk may also fill up"
}
#[test] fn refuses_read_only_file() {
    // chmod 0o444 g.bin; ["g.bin"] → non-zero, stderr contains "g.bin", bytes unchanged
}
#[test] fn interrupt_during_overwrite_marks_file_corrupted() {
    // env SPIKKE_TEST_INTERRUPT_AFTER_CHUNKS=3, ["g.bin","--gpu-budget","4K","--ram-budget","16K"]
    // → non-zero, stderr contains "is corrupted (3 of 14 chunks done)", status byte == 1;
    // next ["g.bin"] → non-zero, stderr contains "interrupted while overwriting"
}
#[test] fn interrupt_before_overwrite_leaves_file_unchanged() {
    // env SPIKKE_TEST_INTERRUPT_AFTER_CHUNKS=1, ["g.bin","--gpu-budget","4K"] (ram tier)
    // → non-zero, stderr contains "unchanged", bytes identical to before
}
```

- [ ] **Step 2: Run tests to verify they fail**

Run: `cargo test --release --test cli`
Expected: the new tests FAIL with `not implemented yet`.

- [ ] **Step 3: Implement the `Process` flow in `run.rs`.**

- [ ] **Step 4: Update `README.md` and `CLAUDE.md`**

README: the two command forms, tiers, file format table (from the spec), the warning, disk-space rule and flag, the budgets. CLAUDE.md:
- Project section: the new modules.
- Commands: `cargo test --release` (needs a GPU adapter).
- "Before calling work done": fmt, clippy `--all-targets`, `cargo test --release`.
- The two `SPIKKE_TEST_*` hooks, marked test-only.
- Note that the file format version must be bumped on any layout change.

- [ ] **Step 5: Run the whole suite, fmt and clippy**

Run: `cargo fmt && cargo clippy --release --all-targets -- -D warnings && cargo test --release`
Expected: all pass; clean.

- [ ] **Step 6: Commit**

```bash
git add -A
git commit -m "feat(run): process graph files in place with overwrite safety"
```

---

### Task 8: Manual out-of-core check on the dev Mac

No code; this verifies the behaviour the tests can't reach at real scale (16 GB RAM, ~209 GB free).

- [ ] **Step 1: Larger than RAM, new file**

Run: `cargo run --release -- 400000000 20 /tmp/spikke-big.bin` (~117 GB).
Expected:
- `tier: file`;
- the `writing` bar advances with speed and ETA;
- memory pressure in Activity Monitor stays green;
- the run ends with `done: …`, exit 0;
- `ls -l` shows 64 + 116 800 000 000 bytes.

- [ ] **Step 2: Real Ctrl-C during overwrite**

Run: `cargo run --release -- /tmp/spikke-big.bin --allow-low-disk`, wait for the `WARNING` and a few percent, press Ctrl-C once.
Expected: `interrupted: /tmp/spikke-big.bin is corrupted (k of n chunks done)`, non-zero exit. Re-running refuses with "interrupted while overwriting".

- [ ] **Step 3: Clean up**

Run: `rm /tmp/spikke-big.bin`
Expected: disk space restored. Record the observed write speed and total time in the task report.
