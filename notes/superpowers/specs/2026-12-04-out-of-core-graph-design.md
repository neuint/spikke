# Out-of-core node/edge processing: design

Date: 2026-12-04. Status: approved.

## Intent

`spikke` runs one GPU shader invocation per node of a graph. Each node has a
12-byte node record and `EDGES` 14-byte edge records (a fixed number of edge
slots per node). Today both buffers must fit on the GPU (one buffer ≤ 3 GiB,
both together ≤ 4 GB on the development Mac) and the results vanish when the
program exits.

The goal is to process graphs of **any size up to free disk space**, keep the
data in the fastest place it fits (GPU, then RAM, then disk), feed the GPU in
chunks sized from its limits, and **save the result to one binary file**. A
saved file can be fed back in and is then overwritten with the new results.

Each invocation reads and writes **only its own node record and its own edge
records** (confirmed by the user). This is what makes chunking simple: any
contiguous range of nodes can be processed independently of all others.

## Goals

1. Two ways to run:
   - `spikke NODES EDGES [OUT]`: new zero-filled graph, result saved to `OUT`.
   - `spikke PATH`: open an existing graph file, process it, and overwrite
     it in place with the results.
2. Pick the storage tier automatically, best first:
   1. **GPU**: everything fits on the GPU at once; one chunk, one dispatch.
   2. **RAM**: both buffers fit in RAM; the GPU processes chunks copied from
      RAM; the file is written at the end.
   3. **File**: work directly inside the output file, chunk by chunk (no
      temporary files: the result file's layout already holds both buffers
      as contiguous regions).
3. Chunk size computed from GPU limits and the data's per-node size.
4. One result file per run: header + all node records + all edge records.
5. A clear warning whenever a user's file is about to be overwritten, saying
   that interrupting will corrupt it.
6. Progress for loading, processing and overwriting: bytes done/total,
   percent, speed, time left.
7. Interrupted or corrupt files are detected on open and refused with a
   clear message.

## Non-goals (for this iteration)

- The real per-node computation. The shader stays a placeholder (see
  "Placeholder work and checking").
- Overlapping disk I/O, GPU copies and compute (double buffering). The loop is
  sequential first; overlap is added later only if measurements justify it
  (user agreed).
- Resuming an interrupted run.
- Windows. Positioned file I/O uses Unix APIs (macOS, Linux). *(My call.)*
- Multiple GPUs, compression, endianness other than little-endian.

## Anti-goals (failure even if it "works")

- Silently leaving a half-processed file that looks valid.
- Silently using swap or thrashing because the RAM tier was chosen for data
  that doesn't really fit.
- Panicking or dying on a signal for disk errors (disk full, drive removed):
  these must be error messages.
- Introducing `unsafe` code (project rule: the crate has none).
- Progress that lies, e.g. reporting "overwritten" before bytes were handed
  to the OS.

## Approaches considered

- **A. One chunk loop over a storage type, explicit positioned reads/writes
  (chosen by the user).** Storage is GPU-resident, two RAM buffers, or two
  regions of the file. The same loop serves all tiers. Progress counts real
  writes, disk errors become `Result` errors, memory use is bounded by one
  chunk, no `unsafe`.
- **B. Memory-map the file for the disk tier.** Less code, OS read-ahead, but
  the OS decides when writes reach disk (progress would not be truthful),
  disk errors arrive as `SIGBUS`, mapping fights for RAM when the data is
  larger than RAM, and mapping needs `unsafe`. Rejected.
- **Always work in the file, let the OS page cache act as RAM tier.**
  Simplest, but a RAM-sized input would be modified during the run instead of
  at the end, and there's no real RAM tier. Rejected: contradicts the user's
  requirements.

## File format (version 1)

All integers little-endian. Fixed 64-byte header, then the two sections back
to back, no padding.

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
- Edge section: offset `64 + 12·node_count`, length
  `14 · node_count · edges_per_node`. Edge `j` of node `i` at
  `edge_offset + 14·(i·edges_per_node + j)`.
- File length must equal `64 + 12·N + 14·N·E` exactly.

On open, refuse with a specific message if: magic is wrong ("not a spikke
graph file"), version is unknown, record sizes aren't 12/14, the length
doesn't match ("truncated or damaged"), any count is 0, or status is `1`
("an earlier run was interrupted while overwriting this file; its contents
are corrupted").

## Command line

```
spikke NODES EDGES [OUT] [--ram-budget SIZE] [--gpu-budget SIZE]
spikke PATH [--ram-budget SIZE] [--gpu-budget SIZE] [--allow-low-disk]
spikke info
```

- `NODES`: u64 ≥ 1. `EDGES`: edges per node, ≥ 1.
- `OUT` defaults to `graph.bin` in the current folder. If `OUT` already
  exists, refuse ("OUT exists; pass it alone to process it in place, or
  choose another name"): never replace a file the user didn't name as input.
- A single argument that isn't `info` is `PATH`. It must exist.
- `SIZE` accepts plain bytes or `K`/`M`/`G` suffixes (powers of 1024).
  Budgets exist mainly to force the RAM and file tiers in tests and on big
  machines; defaults below.
- `--allow-low-disk`: overwrite a file in place even when free disk space is
  below the file's size (see "Free disk space").
- Disambiguation: one positional → `PATH` (or `info`); two or three
  positionals → `NODES EDGES [OUT]`.

## Tier selection and chunk planning

Pure functions (no I/O, unit-testable): given `N`, `E`, GPU limits, GPU budget
and RAM budget, return the tier and the chunk size.

Definitions:
- `node_bytes = 12·N`, `edge_bytes = 14·N·E`, `total = node_bytes + edge_bytes`.
- Per-node footprint `P = 12 + 14·E`.
- `binding_cap = min(max_storage_buffer_binding_size, max_buffer_size)`.
- **GPU budget** default: `max_buffer_size` (on Metal this is
  `MTLDevice.maxBufferLength`, ≈ 75 % of VRAM on the Radeon). wgpu doesn't
  report total VRAM, so this is the best available proxy. Overridable with
  `--gpu-budget`. *(My call.)*
- **RAM budget** default: 50 % of total physical RAM (via `sysinfo`), leaving
  room for the OS, other programs and the file cache. Overridable with
  `--ram-budget`. *(My call.)*
- **Shared memory.** The adapter shares RAM with the CPU when wgpu reports its
  `device_type` as `IntegratedGpu` or `Cpu` (Apple Silicon, Intel graphics,
  software adapters). The planner must be safe there too *(my call; the user
  may restrict support to discrete GPUs)*: GPU buffers then count against the
  RAM budget, and the default GPU budget becomes
  `min(max_buffer_size, RAM budget / 4)`.
- **Host bytes per chunk node**, `H`: wgpu's upload and read-back staging copies
  live in system memory on every GPU, so `H = 2·P`; plus `P` in the file tier
  (the host chunk buffer); plus `P` on shared-memory adapters (the GPU
  buffers themselves).

Chunk size in nodes, `C`: the largest count with
`12·C ≤ binding_cap`, `14·C·E ≤ binding_cap`, `C·P ≤ GPU budget` and
`C·H ≤ RAM budget`, rounded **down to an even number** (unless only one node fits: then
`C = 1`, and every chunk pads its upload as described for the last chunk),
and at most `N`. *(My call.)*
- Even `C` makes `14·C·E` a multiple of 4, so chunk boundaries in the edge
  section never split a 4-byte word and GPU copy sizes are 4-aligned. Only the
  last chunk may be odd; pad its upload to a multiple of 4 and write back
  exactly `14·count·E` bytes.
- If `C < 1` (one node's edges exceed the GPU limits, i.e. `14·E > binding_cap`
  or `P > GPU budget`), stop with an error naming the limit.

Tier:
- **GPU** if `C ≥ N` (everything fits in one chunk) and the RAM-tier
  condition holds.
- **RAM** if `total + C·H ≤ RAM budget` (the data plus the per-chunk
  overhead; `H` without the file-tier term). Plan `C` for the RAM tier first;
  if the condition fails, re-plan `C` for the file tier.
- **File** otherwise.

(GPU tier still stages through RAM for loading and saving; its distinction is
one dispatch and no chunk loop, which the output reports.)

Before starting, print the plan: sizes, tier, chunk size, chunk count.

### Free disk space

Checked before any work, via `sysinfo` (the disk holding the file):
- **New `OUT`:** needs `64 + total` bytes free; otherwise refuse.
- **Overwriting an existing file (any tier):** needs free space at least the
  file's size. On APFS, blocks shared with a snapshot (Time Machine takes
  local snapshots automatically) or with a cloned copy get new blocks when
  overwritten, so an in-place overwrite can need as much free space as the
  file. Without it the disk can fill midway and leave the file corrupted. The
  program can't cheaply tell whether snapshots exist, so it refuses
  (user's choice):
  `big.bin needs up to 116.9 GB free to be overwritten safely (macOS snapshots
  can keep the old blocks); 92.0 GB free. Free up space, or pass
  --allow-low-disk to overwrite anyway.`
  With `--allow-low-disk` the run proceeds, and the overwrite warning adds that
  the disk may fill up.

## Run flow

Shared: GPU chunk buffers (`nodes`, `edges`, uniform params) are allocated
once at chunk size and reused. For each chunk `[first, first+count)`:
upload node and edge bytes (`queue.write_buffer`), dispatch
`group_count(count, WORKGROUP_SIZE)` workgroups (2D spread already exists),
read back both, put them back into storage, check the placeholder result.

1. **New graph, GPU or RAM tier:** allocate zeroed buffers in RAM, run all
   chunks, then write `OUT`: header with status `1`, sections, `fsync`, set
   status `0`, `fsync`. Ctrl-C before the write: nothing written. During the
   write: delete the incomplete `OUT`.
2. **New graph, file tier:** create `OUT`, write header (status `1`),
   `set_len` to full size (zeros, sparse where supported), run chunks in
   place, `fsync`, set status `0`, `fsync`. On Ctrl-C/error: delete the
   incomplete `OUT` (it's ours, nothing of the user's is lost). *(My call.)*
3. **Existing file, GPU or RAM tier:** read both sections into RAM
   ("loading"), run all chunks ("processing"), print the overwrite warning,
   then set status `1` + `fsync`, write sections ("overwriting"), `fsync`,
   status `0`, `fsync`. Ctrl-C before overwriting: file unchanged, say so.
4. **Existing file, file tier:** print the overwrite warning first, set
   status `1` + `fsync`, then for each chunk read it from the file, process,
   write it back ("overwriting", one bar). At the end `fsync`, status `0`,
   `fsync`.

### Interruption and errors

- Install a Ctrl-C handler (`ctrlc` crate) that sets an atomic flag. The loop
  checks it between chunks. While a user file is being overwritten, finish the
  current chunk's write, then stop and print
  `interrupted: PATH is corrupted (38 of 84 chunks done)`; exit non-zero.
  Status stays `1`, so the file is refused on the next open.
- A second Ctrl-C exits immediately (default handler behaviour restored).
- Crashes and power loss can't be caught; the status flag covers them.
- Every I/O failure returns an error with the path and the operation
  ("writing edge section of big.bin at offset …: No space left on device").

## Output and progress

Plan and results go to stdout; warnings and progress bars go to stderr
(`indicatif`), so redirected output stays clean. Sketch:

```
$ spikke big.bin
Using AMD Radeon Pro 555X (Metal, DiscreteGpu)
big.bin: 400000000 nodes × 20 edges per node = 116.9 GB
tier: file (RAM budget 8.0 GB), 1.4 GB per chunk, 84 chunks
WARNING: big.bin is now being overwritten. Interrupting (Ctrl-C, crash,
         power loss) leaves it corrupted.
overwriting  [#########-----------]  45%  52.6 / 116.9 GB  410 MB/s  ETA 2m 37s
done: big.bin overwritten in 4m 46s, all 400000000 nodes processed
```

Phases with their own bar: `loading` (RAM tiers, existing file), `processing`
(chunk loop when not writing a user file), `overwriting` / `writing`
(file writes). Bars count bytes; for the file tier one bar covers
read+process+write per chunk, counting bytes written.

## Placeholder work and checking

The shader stamps node records so every run leaves a visible, checkable
change, including runs over an already processed file *(my call)*:

- word 0 of node `i`'s record = low 32 bits of `i` (global index);
- word 1 = word 1 + 1 (wrapping): a per-node run counter, 0 in a new graph.

Params gain `first_node_low: u32` (low 32 bits of the chunk's first global
index) and `node_count` becomes the chunk's count. After each chunk's
read-back, the host checks every node: word 0 is its index and word 1 is one
more than the value uploaded. A mismatch is an error naming the node. Edge
records are not touched yet, but every chunk's edges are still uploaded and
written back, because the real computation will change them.

Integration tests use the counter: processing a file `k` times leaves word 1
= `k` in every node, whatever tiers the runs used.

## Code layout *(my call; builder may adjust)*

- `src/main.rs`: CLI parsing (positional rules, budgets, sizes).
- `src/format.rs`: `Header` encode/decode/validate, section offsets.
- `src/plan.rs`: tier and chunk planning (pure).
- `src/store.rs`: storage (`Ram { nodes, edges }` / `File`), positioned
  reads/writes of a node range, status flag updates, fsync.
- `src/compute.rs`: GPU chunk buffers, the chunk loop, placeholder check.
- `src/progress.rs`: thin wrapper over `indicatif` for the phase bars.
- `src/gpu.rs`: existing; add range read-back (read only `count` records of
  the last chunk) and a chunk upload helper.

New dependencies: `indicatif`, `ctrlc`, `sysinfo` (RAM size, free disk space).

## Testing

- Unit: header round-trip and every rejection case; planning for tiers on
  both discrete and shared-memory adapters, even rounding, last-chunk sizes, `C < 1` error, overflow-safe arithmetic
  near `u64` limits; size-suffix parsing.
- Integration (run the binary): the **same graph processed through all three
  tiers produces byte-identical files** (force tiers with small
  `--ram-budget` / `--gpu-budget`); odd `N` and odd `E` (last chunk odd,
  padding); existing-file round trip (create, then process in place);
  refusing an existing `OUT`, a low-disk overwrite without the flag (force it
  with a test hook or a small RAM disk), a truncated file, a wrong magic, and a file with
  status `1`; Ctrl-C during overwrite leaves status `1` (send SIGINT to the
  child process).
- Manual: one run larger than RAM on the development Mac (16 GB RAM, ~209 GB
  free disk), e.g. `spikke 400000000 20` (~117 GB), watching progress and
  memory. Processing that file again in place needs another ~117 GB free, or
  `--allow-low-disk`.

## Left to the builder

- Exact progress-bar styling and refresh rate.
- Internal naming and module boundaries beyond the layout above.
- Whether the GPU tier skips per-chunk staging copies as an optimisation.
- `fsync` granularity in the file tier (per chunk or only at the end) as long
  as the status flag is set and synced before the first data write and cleared
  only after the final sync.
