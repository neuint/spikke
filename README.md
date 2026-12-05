# spikke

Creates and processes node/edge graphs larger than GPU memory and RAM, in Rust on
[WebGPU](https://www.w3.org/TR/webgpu/), using the [`wgpu`](https://crates.io/crates/wgpu) crate
(Metal on macOS, Vulkan or DX12 elsewhere) and a WGSL compute shader. Graphs are stored in one
binary graph file and streamed through the GPU in chunks of consecutive nodes. macOS and Linux
only (positioned file I/O).

```bash
cargo run --release -- NODES EDGES [OUT]   # new graph, e.g. 1000 3: 1000 nodes, 3 edges per node
cargo run --release -- PATH                # process an existing graph file in place
cargo run --release -- info                # list WebGPU adapters and their limits
cargo run --release -- --help              # all options
WGPU_BACKEND=vulkan cargo run --release -- 1000 3  # force a backend
```

## Commands

```
spikke NODES EDGES [OUT] [--ram-budget SIZE] [--gpu-budget SIZE] [--adapter NAME]
spikke PATH [--ram-budget SIZE] [--gpu-budget SIZE] [--adapter NAME] [--allow-low-disk]
spikke info
```

- **`NODES EDGES [OUT]`** creates the graph file `OUT` (default `graph.bin`) with `NODES` nodes
  and `EDGES` edges per node, and processes every node. It refuses an `OUT` that already exists:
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

## File format (version 1)

All integers little-endian. A fixed 64-byte header, then the node section and the edge section
back to back, no padding.

| Offset | Size | Field | Value |
|---|---|---|---|
| 0 | 8 | magic | ASCII `SPIKKEGR` |
| 8 | 4 | version | `1` |
| 12 | 4 | status | `0` = complete, `1` = being written |
| 16 | 8 | node_count | u64 |
| 24 | 8 | edges_per_node | u64 |
| 32 | 4 | node_record_bytes | `12` |
| 36 | 4 | edge_record_bytes | `14` |
| 40 | 24 | reserved | zeros |

- Node section: offset 64, length `12 · node_count`. Node `i` at `64 + 12·i`.
- Edge section: offset `64 + 12·node_count`, length `14 · node_count · edges_per_node`. Edge `j`
  of node `i` at `edge_offset + 14·(i·edges_per_node + j)`.
- The file length must equal `64 + 12·N + 14·N·E` exactly.

A file with a wrong magic ("not a spikke graph file"), an unknown version, other record sizes, a
zero count, a wrong length ("truncated or damaged") or status `1` is refused before any work.

While a run uses a graph file it holds an advisory lock (`flock`) on it, taken before any write.
A second run on the same file is refused with `PATH is in use by another spikke run`.

## What the shader does

For now the work is a placeholder that leaves a visible, checkable mark on every run: word 0 of
node `i`'s record is set to the low 32 bits of `i`, and word 1 counts the runs (1 after creating
the graph, +1 for each run in place). The host checks every node after each chunk. Edge records
are uploaded and written back but not changed yet.

## Layout

```
shaders/graph.wesl     the compute shader (placeholder node stamping); WESL, i.e. WGSL
                       plus `import`, compiled to WGSL by build.rs
wesl.toml              WESL project file, so wgsl-analyzer resolves the imports
src/
  main.rs              entry point: parse, run, print errors
  cli.rs               command-line parsing (commands, budgets, sizes)
  run.rs               runs a command: checks, plan output, the chunk loops of each tier,
                       creating new files and overwriting existing ones
  plan.rs              tier and chunk-size planning (pure)
  format.rs            file header encode/decode and section layout
  graph_file.rs        positioned section reads/writes, status flag, fsync, file lock
  chunk_processor.rs   GPU step for one chunk: upload, dispatch, read back, check
  gpu.rs               adapter/device pick, pipeline build (shader diagnostics on error),
                       buffer helpers, timed dispatch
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
- The 14-byte edge records aren't word-aligned, so neighbouring edges share a `u32` word in the
  shader. Chunks hold an even number of nodes so that chunk boundaries never split a word.
- Timestamp queries are optional. Intel and AMD GPUs on macOS don't have them, so times there
  are wall-clock (submit to completion) and include submit overhead.

## License

Licensed under either of [Apache License, Version 2.0](LICENSE-APACHE) or
[MIT license](LICENSE-MIT), at your option.

Unless you explicitly state otherwise, any contribution intentionally submitted for inclusion in
this project, as defined in the Apache-2.0 license, shall be dual licensed as above, without any
additional terms or conditions.
