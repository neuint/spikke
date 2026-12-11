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
cargo run --release -- monitor PATH…       # web page over graph files, on 127.0.0.1
cargo run --release -- key new FILE        # this machine's key pair, to link monitors
cargo run --release -- --help              # all options
WGPU_BACKEND=vulkan cargo run --release -- 1000 3  # force a backend
```

## Commands

```
spikke SPACE EDGES [OUT] [--shard K/N] [--network ID] [--ram-budget SIZE] [--gpu-budget SIZE]
                         [--adapter NAME]
spikke PATH [--ram-budget SIZE] [--gpu-budget SIZE] [--adapter NAME] [--allow-low-disk]
spikke info
spikke key new FILE | spikke key show FILE
spikke monitor [PATH…] [--port NUMBER] [--dev-origin URL]
               [--identity FILE [--listen ADDRESS] [--peers FILE] [--name NAME]]
```

- **`--shard K/N`** (when creating) makes only part `K` of `N` of the network, numbered from 0:
  the file holds the nodes `total·K/N .. total·(K+1)/N`, so each machine can create and process
  its own part. **`--network ID`** names the network the part belongs to: creating a file prints
  its network id (16 hex digits, random unless given), and the other parts are created with it.
  Without `OUT` a part is named `graph.KofN.bin`.

  ```bash
  spikke 64x64x16 3 net.0of2.bin --shard 0/2                    # prints: network 5eed…
  spikke 64x64x16 3 net.1of2.bin --shard 1/2 --network 5eed…    # on this or another machine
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

## Monitor

`spikke monitor PATH…` serves a web page on `127.0.0.1` that shows the graph files: their space
drawn in 2 or 3 dimensions (4 and 5 projected), and any range of nodes and edges as bytes with
the fields decoded. It prints the link to open, which carries a random token, and runs until
Ctrl-C.

```bash
(cd ../web && npm install && npm run build)   # once, and after changes to the page
cargo build --release                         # embeds ../web/build in the binary
cargo run --release -- monitor g.bin
```

- **It only reads.** Each request opens the file read-only under a shared lock and closes it
  again, so a monitor never keeps a run off a file. While a run has the file, the monitor
  answers "in use"; a file that is missing, damaged or was interrupted is listed with the reason.
- **The page is local only.** It binds the loopback address, refuses requests whose `Host` is
  not that address or whose `Origin` is another site, and every `/api/` request needs the token.
  To look from another computer, forward the port over SSH, or link the monitors (below).
- **The page is embedded** at build time from `../web/build`. A binary built without it serves a
  page that says how to build it; the API works either way.
- **`--dev-origin http://localhost:3000`** lets the web application's development server
  (`npm start` in `web/` with `PUBLIC_MONITOR_URL=http://127.0.0.1:PORT`) read the answers.

| Request | Answer |
|---|---|
| `GET /` and other paths | The page and its files. No token needed. |
| `GET /api/machines` | This machine and its peers: name, address, key, and whether each answers right now (`error` says why not). |
| `GET /api/replicas` | The files of this machine and of every peer that answers: name, `machine`, path, the network's id and whole space, edges per node, which shard the file is (`shard` of `shardCount`, `nodeCount` nodes from `firstNode`), and `error` if unreadable. |
| `GET /api/replicas/NAME/bytes?machine=M&section=neurons\|synapses&first=N&count=N` | `count` whole records from record `first` of that file, as raw bytes; at most 1 MiB; records past the end are left out. Without `machine`, or with this machine's name, the file is this machine's; otherwise the request is passed to that peer. |
| `GET /api/replicas/NAME/traffic?machine=M` | Empty: files have no traffic. |

### The whole network, from any machine

A network split into shards lives on several machines. Linked monitors show it as one: each
lists the files of the others next to its own, and the page puts the parts with the same network
id together, draws the whole space, and reads any record from whichever machine holds it. No
monitor is the centre: every machine runs the same program with the same kind of peers file, and
any of them shows everything it can reach. Neurons of a shard that no reachable machine holds are
drawn as gaps.

```bash
spikke key new fra.key          # on each machine, once: prints its public key, ed25519:…
cat > peers.txt <<'END'         # on each machine: the others, one per line as NAME ADDRESS KEY
iad  iad.example.net:7701  ed25519:71d0…
sgp  sgp.example.net:7701  ed25519:b842…
END
spikke monitor net.0of3.bin --identity fra.key --listen 0.0.0.0:7701 --peers peers.txt --name fra
```

- **Encrypted, with keys.** The link is TLS 1.3 (with the post-quantum hybrid key exchange),
  and both ends prove an Ed25519 key. A monitor answers only machines whose key is in its peers
  file, and believes an answer only from the key listed for that address. There is no
  certificate authority, and names and addresses are trusted for nothing. `--listen` is the only
  socket that is reachable from other machines, and it speaks nothing else.
- **The key file** is this machine's identity: `key new` writes it readable by its owner only
  and never overwrites one; the monitor refuses a key file that other users can read. The public
  key (`key show FILE` prints it again) is what goes into the other machines' peers files.
- **Peers are asked directly, and only about their own files**, so a question never travels
  further than one machine: list every machine you want to see in the peers file. A monitor
  without `--listen` can ask but is never asked (a laptop looking at servers).
- **Still read-only.** A peer can read the records of the files a monitor was started with,
  nothing else, and can change nothing. A peer that is down or refuses costs one short timeout
  (peers are asked at the same time) and is shown as not answering.

Running replicas, traffic, inboxes and outputs are not built yet (see
`../docs/architecture/web-monitor-proposal.html`): files are listed as "not running" and the
`inboxes` and `outputs` sections answer "not found".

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

## File format (version 3)

All integers little-endian. A fixed 80-byte header, then the node section and the edge section
back to back, no padding.

| Offset | Size | Field | Value |
|---|---|---|---|
| 0 | 8 | magic | ASCII `SPIKKEGR` |
| 8 | 4 | version | `3` |
| 12 | 4 | status | `0` = complete, `1` = being written |
| 16 | 8 | node_count | u64, the nodes in this file: the shard's part of the space |
| 24 | 8 | edges_per_node | u64 |
| 32 | 4 | node_record_bytes | `17` |
| 36 | 4 | edge_record_bytes | `16` |
| 40 | 20 | dimensions | 5 × u32, the size of dimensions 0 to 4 (unused ones are `1`) |
| 60 | 4 | shard_index | u32, which part of the network this file is, from 0 |
| 64 | 4 | shard_count | u32, how many parts the network is split into; `1` = the whole network |
| 68 | 4 | reserved | zeros |
| 72 | 8 | network_id | u64, the same in every part of one network |

- Shard `k` of `n` holds the nodes `total·k/n .. total·(k+1)/n` (rounded down), `total` being
  the product of the dimension sizes: the parts cover the space without gaps and differ by at
  most one node. Record `r` of a file is node `first + r`, `first` being the shard's first node.

- Node `i` is at the position whose coordinates are the digits of `i` in mixed radix, dimension 0
  the least significant: in a `7x11x13` space node 1000 is at `(6, 10, 12)`.
- Neither record stores where it is: a node's position follows from its index, and so does an
  edge's source node ("from"): edge `j` of the file's node record `r` is edge record
  `r·edges_per_node + j`.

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
