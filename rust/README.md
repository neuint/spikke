# spikke

Creates and processes node/edge graphs larger than GPU memory and RAM, in Rust on
[WebGPU](https://www.w3.org/TR/webgpu/), using the [`wgpu`](https://crates.io/crates/wgpu) crate
(Metal on macOS, Vulkan or DX12 elsewhere) and a WGSL compute shader. The nodes live in a space
of up to 5 dimensions, one node per point. Graphs are stored in one binary graph file and
streamed through the GPU in chunks of consecutive nodes. macOS and Linux only (positioned file
I/O).

```bash
cargo run --release -- SPACE EDGES [OUT]   # new graph, e.g. 64x64x16 3: a 64 × 64 × 16 grid, 3 edges per node
cargo run --release -- PATH                # process an existing graph file in place
cargo run --release -- info                # list WebGPU adapters and their limits
cargo run --release -- --help              # all options
WGPU_BACKEND=vulkan cargo run --release -- 1000 3  # force a backend
```

## Commands

```
spikke SPACE EDGES [OUT] [--ram-budget SIZE] [--gpu-budget SIZE] [--adapter NAME]
spikke PATH [--ram-budget SIZE] [--gpu-budget SIZE] [--adapter NAME] [--allow-low-disk]
spikke info
```

- **`SPACE EDGES [OUT]`** creates the graph file `OUT` (default `graph.bin`) with a node at every
  point of `SPACE` and `EDGES` edges per node, and processes every node. `SPACE` is the size of
  each dimension, 1 to 5 of them joined by `x`, each from 1 to 65 536 (coordinates are 16-bit):
  `1000` is a line of 1000 nodes, `64x64x16` a grid of 65 536. It refuses an `OUT` that already exists:
  it never replaces a file you didn't name as input. If the run is interrupted (even by a second
  Ctrl-C) or fails, the incomplete `OUT` is deleted.
- **`PATH`** processes an existing graph file and overwrites it in place.
- **`--adapter NAME`** runs on the adapter whose `spikke info` line contains `NAME`, ignoring
  case: `--adapter intel`, `--adapter integrated` or `--adapter "radeon pro"`. An adapter whose
  name is exactly `NAME` wins; otherwise exactly one line must match, or the run is refused with
  the candidates listed. Without it, the high-performance adapter is used. The adapter's limits
  set the chunk size, so a different adapter can change the plan.
- **`SIZE`** is bytes or a number with a `K`, `M` or `G` suffix (powers of 1024).

Each run prints the GPU, the graph size and the plan (tier, chunk size, chunk count) on stdout,
and at the end a summary with the total GPU time of the chunks:

```
done: big.bin overwritten in 4m 46s, all 400000000 nodes processed (GPU time 1m 12s)
```

Warnings, progress bars and errors go to stderr.

## Budgets and tiers

- `--ram-budget SIZE`: host memory to use. Default: half of the installed RAM.
- `--gpu-budget SIZE`: GPU memory per chunk. Default: the GPU's largest buffer
  (`max_buffer_size`); on adapters that share memory with the CPU (Apple Silicon, integrated
  graphics) at most a quarter of the RAM budget.

From these and the GPU's limits, spikke picks the largest chunk that fits and one of three
tiers:

| Tier | When | How |
|---|---|---|
| `gpu` | the whole graph fits in one chunk | one dispatch, data staged in RAM |
| `ram` | the whole graph fits in the RAM budget | data in RAM, streamed to the GPU chunk by chunk |
| `file` | otherwise | each chunk read from the file, processed and written back |

The budgets exist mainly to force the `ram` and `file` tiers in tests and on large machines.

## Overwriting in place

Processing `PATH` writes over your file, and an interruption part way leaves it corrupted. Before
the first write spikke prints

```
WARNING: PATH is now being overwritten. Interrupting (Ctrl-C, crash, power loss) leaves it corrupted.
```

and sets the file's status to "being written"; it sets it back to "complete" only after the last
write is synced to disk. A file left with status "being written" is refused from then on ("an
earlier run was interrupted while writing this file"); so is a new `OUT` left behind by a crash.
In the `gpu` and `ram` tiers the file is only read until every chunk is processed, so a Ctrl-C
before the warning leaves it unchanged. In the `file` tier the warning comes first.

**Ctrl-C.** The first Ctrl-C prints `stopping after the current step… (press Ctrl-C again to
quit now)` at once, and the run stops before its next step: a 64 MiB slice of reading or
writing, or a chunk on the GPU. It then says `interrupted: PATH unchanged` before the first
write, or `interrupted: PATH is corrupted (k of n chunks done)` while overwriting. A Ctrl-C that
comes after the last chunk is written doesn't discard the result: the run syncs, marks the file
complete and finishes. A second Ctrl-C quits at once (exit status 130): it deletes an incomplete
new `OUT`, and for `PATH` it says whether the file is still unchanged or already corrupted.

**Free disk space.** Overwriting needs free space at least the size of the file: on APFS, blocks
shared with a snapshot (Time Machine takes local snapshots automatically) or a cloned copy get
new blocks when overwritten, so the disk could fill midway and leave the file corrupted. spikke
can't cheaply tell whether snapshots exist, so with less free space it refuses:

```
error: big.bin needs up to 116.9 GB free to be overwritten safely (macOS snapshots can keep the old blocks); 92.0 GB free. Free up space, or pass --allow-low-disk to overwrite anyway.
```

`--allow-low-disk` overwrites anyway; the warning then adds that the disk may also fill up. A new
`OUT` needs its full size free on its disk.

## File format (version 2)

All integers little-endian. A fixed 64-byte header, then the node section and the edge section
back to back, no padding.

| Offset | Size | Field | Value |
|---|---|---|---|
| 0 | 8 | magic | ASCII `SPIKKEGR` |
| 8 | 4 | version | `2` |
| 12 | 4 | status | `0` = complete, `1` = being written |
| 16 | 8 | node_count | u64, the product of the dimension sizes |
| 24 | 8 | edges_per_node | u64 |
| 32 | 4 | node_record_bytes | `17` |
| 36 | 4 | edge_record_bytes | `16` |
| 40 | 20 | dimensions | 5 × u32, the size of dimensions 0 to 4 (unused ones are `1`) |
| 60 | 4 | reserved | zeros |

- Node `i` is at the position whose coordinates are the digits of `i` in mixed radix, dimension 0
  the least significant: in a `7x11x13` space node 1000 is at `(6, 10, 12)`.
- Neither record stores where it is: a node's position follows from its index, and so does an
  edge's source node ("from"): edge `j` of node `i` is edge `i·edges_per_node + j`.

| Record | Bytes | Field |
|---|---|---|
| node (17 bytes) | 0 | version |
| | 1..17 | info |
| edge (16 bytes) | 0 | version |
| | 1..11 | to: position of the node the edge leads to, 5 × u16 |
| | 11..16 | info |

- Node section: offset 64, length `17 · node_count`. Node `i` at `64 + 17·i`.
- Edge section: offset `64 + 17·node_count`, length `16 · node_count · edges_per_node`. Edge `j`
  of node `i` at `edge_offset + 16·(i·edges_per_node + j)`.
- The file length must equal `64 + 17·N + 16·N·E` exactly.

A file with a wrong magic ("not a spikke graph file"), an unknown version (version 1 files
included), other record sizes, a zero count, dimensions that don't multiply to the node count, a
wrong length ("truncated or damaged") or status `1` is refused before any work.

While a run uses a graph file it holds an advisory lock (`flock`) on it, taken before any write.
A second run on the same file is refused with `PATH is in use by another spikke run`.

## What the shader does

For now the work is a placeholder that leaves a visible, checkable mark on every run: the
version byte of every node and every edge counts the runs (1 after creating the graph, +1 for
each run in place, wrapping at 256). Info bytes and edge targets are kept. The host checks every
version after each chunk.

Each invocation handles 4 consecutive nodes and their edges: 4 × 17 bytes are 17 whole words and
an edge record is 4 whole words, so no two invocations write the same word. The helpers in
`shaders/navigate.wesl` read and write records (version, info, "to"), derive a node's position
and an edge's "from" from their indices, move through the space (`positionAfter`), and turn a
position into a node index (`getNeuronIndex`) or into an index in the current chunk
(`getLocalNeuronIndex`).

The shader tests in `src/shader_tests.rs` run each helper through an entry point of
`shaders/navigate_test.wesl` and compare the results with the host's.

## Layout

```
shaders/               WESL, i.e. WGSL plus `import`, compiled to WGSL by build.rs
  graph.wesl           the compute shader (placeholder: counts versions)
  navigate.wesl        record access and moving through the space
  bindings.wesl        the shader's buffers, declared once
  constants.wesl       record layout (matches src/format.rs)
  structs.wesl         Params and Position
  navigate_test.wesl   test entry points for navigate.wesl
wesl.toml              WESL project file, so wgsl-analyzer resolves the imports
src/
  main.rs              entry point: parse, run, print errors
  cli.rs               command-line parsing (commands, budgets, sizes)
  run.rs               runs a command: checks, plan output, the chunk loops of each tier,
                       creating new files and overwriting existing ones
  plan.rs              tier and chunk-size planning (pure)
  format.rs            file header encode/decode, section layout, dimensions and positions
  graph_file.rs        positioned section reads/writes, status flag, fsync, file lock
  chunk_processor.rs   GPU step for one chunk: upload, dispatch, read back, check
  gpu.rs               adapter/device pick, pipeline build (shader diagnostics on error),
                       buffer helpers, timed dispatch
  shader_tests.rs      GPU tests of the navigate.wesl helpers
  system.rs            total RAM and free disk space
  interrupt.rs         Ctrl-C: stop flag checked between steps, cleanup on a second Ctrl-C
  progress.rs          progress bars and byte formatting
tests/cli.rs           end-to-end tests of the binary (need a GPU adapter)
```

## Notes

- The device takes the adapter's own limits, so chunk sizes are bounded by the hardware (e.g.
  3 GiB per storage buffer on a Radeon Pro 555X).
- Inside a chunk, file reads and writes go in 64 MiB slices, so the bars move and Ctrl-C is
  noticed at least once per slice, even in the `gpu` tier's single chunk.
- More than 65 535 workgroups are spread over a 2D grid.
- The 17-byte node records aren't word-aligned, so neighbouring nodes share a `u32` word in the
  shader. Chunks hold a multiple of 4 nodes so that chunk boundaries never split a word.
- Timestamp queries are optional. Intel and AMD GPUs on macOS don't have them, so times there
  are wall-clock (submit to completion) and include submit overhead.

## License

Licensed under either of [Apache License, Version 2.0](LICENSE-APACHE) or
[MIT license](LICENSE-MIT), at your option.

Unless you explicitly state otherwise, any contribution intentionally submitted for inclusion in
this project, as defined in the Apache-2.0 license, shall be dual licensed as above, without any
additional terms or conditions.
