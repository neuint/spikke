# CLAUDE.md

Guidance for Claude Code (and humans) working in this repository.

## Layout

Three applications in one repository:

- `rust/`: the `spikke` binary (Cargo project). Everything from "Project" to "Rust style guide"
  below is about it; run every `cargo` command from `rust/`.
- `web/`: the monitor's web page (React, TypeScript, Rsbuild). See "Web application" at the end.
- `site/`: the documentation site (React, TypeScript, Rsbuild): the interactive
  guide to everything that is built, from the space down to the shader, and the coverage page
  that lists every end-to-end test. See "Documentation
  site" at the end.
- `docs/`: what GitHub Pages serves (branch `main`, folder `/docs`). All of it is the build of
  `site/`: `index.html` (the guide), `coverage.html` and `static/`. Never edit it, and commit it with the change that made it.

## Project

`spikke` creates node/edge graphs (networks) larger than GPU memory and RAM and runs
ticks of a node model over them, on WebGPU from
Rust through the [`wgpu`](https://crates.io/crates/wgpu) crate, with a WGSL compute shader. It
is application code, not a library: API-design rules below are strong recommendations, and
simplicity beats generality. macOS and Linux only (`std::os::unix::fs::FileExt`).

A graph's nodes live in a space of any number of dimensions (sizes up to 65 536, `SPACE` like
`64x64x16`; the only bound is fewer than 2^64 nodes, so a header has room for 64 sizes,
`MAX_DIMENSIONS`: never add a limit of its own), one node per point, numbered in mixed radix with dimension 0 the least significant.
A node record is 17 bytes (version byte + 16 info bytes) and an edge record 8 bytes or more
(version byte + "to", the target's position as a u16 for each dimension the space uses, + 5 info
bytes: `6 + 2·D`, so never use a constant for it: `Shape::edge_bytes`, `getEdgeSize()` in the
shader, `edgeBytes(dimensions)` on the page), `EDGES` per node. Positions and
an edge's "from" aren't stored: they follow from the record's index. All in one binary graph file
(format v9: 360-byte header with the dimension count, the hash of the set-up files, the shard, the file's first node, the network id, the tick count,
the model's channels and hash, the length of the last section and the 64 dimension sizes, then the node, edge, inbox and
`edgeTarget` sections, the lists of the edges that lead to each node; see the guide's "file"
section). `create` builds every file's lists from the whole space (`build_targets` in `commands/create/lists.rs`,
over the shader's `destinations`): an edge of another shard may lead into the file, and an
entry goes in by its source's index in the space, then its index. It builds the section in RAM
and plans its chunks in what it leaves (`Barrier::NONE`, `plan::chunks_ram`): a whole network's
(`edge_target::new_section_bytes`, exact) is refused before any GPU work when it passes the
RAM budget, a part's is checked as it grows (`TargetsBuilder`), and a file whose run would keep
more than the budget for its lists is created with a warning. A run reads the section
(`sections::read_targets`, refusing a damaged one) before it plans, keeps it whole in RAM, and gives
the GPU only the lists of the chunk it runs: a view (`EdgeTargets::view`: a length word, a
head for each record of the chunk and their lists, linked within it; binding 16, which
`getIncomingHead` reads at `record - params.firstNode`), so no network is bounded by one storage
binding. `ChunkProcessor::set_view` puts a view in the view buffer and refuses one past it; a file
of one chunk uploads its view at the start and after a barrier (`barrier::upload_lists`), and a
streamed chunk builds its own at its upload (`ChunkProcessor::tick_chunk` takes the lists). The
plan (`plan::plan`, from `ListSizes`: the list bytes of every record, and the section's length)
takes twice the section off the RAM budget, and gives the GPU budget the chunks with a view
buffer of twice the largest view of the run's chunks (`plan::view_capacity`; the largest view of
`n` records is that of the `n` consecutive records whose lists take the most bytes, wherever
they start, so it grows with `n` and a bisection finds the chunk), which one binding must hold;
parts run together split what their sections leave of the RAM budget, and each has its chunks'
views on top of an equal share of the GPU budget (`planning::plan_parts`). The lists are written back
where the file is (`sections::save_targets`, only when they changed). The lists
follow the edges that move: an edge's own result that leads elsewhere
(`ChunkProcessor::take_destinations`, from the "to" the host held: an `OwnMove` of 16 bytes,
the edge's index in the space and its destination) and a valid edit that sets a destination
(a `DestinationChange`, with who asked) are a tick's `Moves` (`barrier::destination_changes`, which
drops those of edges of no part being run; both sorted in place, and merged in the order rule
by `Moves::in_order` and `final_destinations`), and at the barrier, after the edits and before
`end_tick`, every part being run applies them all to its own lists (`barrier::move_lists`:
`apply_barrier`, then `upload_lists`; the record of each edge's entry is found in a map,
`located`, a `u32` an edge of the space for a whole network and a hash map for a part, built
at the first barrier with changes and kept by every append and remove); the `file` tier writes only the bytes that changed, and the length, with the
tick (`sections::write_list_changes`). A move leaves a hole (zeros: `check` refuses a section whose
holes aren't, since compaction reads them) and appends, so the section grows; holes are not reused, but a barrier (every barrier, with changes or without, in every mode) whose
holes take more bytes than the entries in use compacts the heap after the list changes, in
place (`EdgeTargets::compact`: every list in record order, its entries in list order, from the
heap's start; the bytes of `view` of every record). The rule depends on the lists alone, so every tier, a run in pieces and every
replica of a shard compact at the same tick to the same bytes; never compact for any other
reason (room, the start or end of a run). A compaction alone leaves the views as they are (they
are always compact), and in the `file` tier the section is written with its shorter length
(`Applied::written`). The whole network and
its parts compact at different ticks: same lists, other bytes, which `spikke digest` and the
votes don't see. A run keeps twice the length it found in RAM
(`plan::SECTION_RESERVE`), the section and room for it to double (`plan::section_room`,
`planning::section_cap`; a run in place needs the file's length free on disk and what the section may
grow by, `plan::section_growth`, in `planning::check_disk_to_overwrite`), with what its barriers hold of the lists on top (`plan::list_reserve` of a
`plan::Barrier`: the entries the barriers that may pass the room append, one for a run of one
process and two for a replica, read into a section of that capacity by `sections::read_targets`;
`located`; `MOVE_HOST_BYTES` for every edge that may move, `EDITED_HOST_BYTES` for every
edit's destination, `CONNECT_LIST_BYTES` for every edge to add; and a replica's batches of
`log` ticks, `DESTINATION_RECORD_BYTES` a change), and on the GPU twice the largest view
(`plan::view_room`). The lengths in the headers are checked against the RAM budget with all of
it before a section is read (`planning::check_lists_fit_ram`, `plan::check_sections_in_ram`). That
room is enough for a
file whose incoming edges don't grow in number (a whole network of a model that only moves
edges), whose heap stays under twice its entries. Lists that outgrow the room at a barrier,
the section in RAM or the view of a chunk on the GPU (`barrier::outgrown_lists`, the section first),
as those of a model that adds edges with `connect` do, or of a part that other parts'
edges move into (`barrier::Moved::outgrown`, an `Outgrown`), end the run there, as a Ctrl-C does:
it finishes the tick, writes the file whole and complete at it, and exits with an error
(`barrier::outgrown`, naming the chunk and the GPU's room for its lists when a view outgrew it) that
says to run again; parts run together all stop at that tick. A replica's lists move too (see the replicas below). A file holds one shard of a network: a run of consecutive nodes,
`Shape::first_node` on; record `r` of the file is node `first_node + r`. A shard is of any size
from one node: `--shard K/N` makes the equal split (`Shard::nodes`), a network file's `shards`
any sizes that add up to the space (`domain/manifest/shards.rs`), and the files named together
must follow each other from node 0 to the end of the space (`graph_file::check_parts`). Never
derive a shard's nodes from `K/N` outside those two places: every other part of the code goes by
a file's `first_node` and `nodes`, and a replica by the ranges of its network file
(`Manifest::ranges`).
`spikke SPACE EDGES [OUT]` creates a graph file; `spikke PATH [--ticks N]` runs ticks of one in
place. Chunks of consecutive nodes are streamed through the GPU from RAM (`gpu`/`ram` tiers) or
from the file (`file` tier), as planned from the GPU limits and the RAM and GPU budgets.

A model (`shaders/model.wesl`, or `--model FILE` in its place) says what a new node and edge
hold, what a node does in a tick (`node`: info and inbox in, info and output out) and what an
edge does (`edge`, run for every edge in every tick, fired or not: it returns an
`EdgeResult { signal, info, destination }`, what it sends now and what it is from the next
tick on). In a tick the nodes read `inbox` and edges add to `nextInbox`
(atomically); the host swaps the two after every tick (`ChunkProcessor::end_tick`), so a signal
sent in tick `t` is read in `t + 1` and every tier gives the same bytes. Keep that: a model's
functions are pure and use integers, and nothing in a tick may depend on the order of chunks or
invocations. A list position (`NodeContext.firstIncoming`, what `nextIncoming` returns) is a
byte of the chunk's view, which differs by tier and chunk size: a cursor that holds only within
the tick and for the node that read it, kept in no info or output, with no arithmetic on it
but passing it to the helpers of `api.wesl`, as `api.wesl` and `structs.wesl` say too. Both inbox buffers hold the whole file and stay on the GPU for the run. A model
may also declare `const CHANGES` (1 to 16, `model::MAX_CHANGES`) and `change`, which a node
calls right after `node` for `k` in `0..CHANGES` to edit any edge of the network
(`EdgeChange`: info, destination or both); `changing.wesl` is the module of a model without
it. A model may also declare `connect`, which a node calls once a tick right after `change` to
add an edge of its own to any node (`Connection`, `Model::connects`): it has no edge record
and sends nothing, and the host adds it at the barrier to the end of its destination's list,
source the node that asked and index `NO_INDEX`, read from the next tick on. `tick` leaves
them in the connect outbox (binding 17, a record per node of the chunk), drained after every
dispatch (`ChunkProcessor::take_connects`); at the barrier `barrier::route_barrier` routes each to
the part that holds its destination (`route_connects`) and every part adds its own with the
moves (`move_lists`: `apply_barrier`), so they grow the section and go through the same room
check. A part run alone drops those to other parts, and replicas carry them in their batches;
`connecting.wesl` is the module of a model without it. `learn` is gone, and a model that
declares it is refused. The order rule, kept by every tier and split:

1. An edge sends with the info, and to the destination, it had when the tick began.
2. Its own `edge` result is written first, in the tick, into the words its invocation owns
   (a destination outside the space is brought back into it, `% dimensions`).
3. Then come the edits from nodes, sorted by edge (its source's index in the space, then its
   index), then by the node that asked (its index, then `k`); each sets only the fields it
   marks, and later ones win. The GPU never writes them into words other invocations own:
   `tick` leaves them in the edit outbox (binding 15), drained after every dispatch, and the
   host applies them at the barrier (`barrier/edits.rs`, by `domain/edit.rs`), after `deliver` and before `end_tick`. An edit
   of an edge that doesn't exist (index ≥ `EDGES`, or a source outside the space) is dropped
   and counted in the run's summary.
4. Everything is read from tick `t + 1`.

Only what changed is written: an edge whose new info and destination equal the old ones writes
nothing; one that changed writes its record and its index into `changed` (binding 13), and
`gather` copies those records, a batch at a time, into a staging buffer of at most 16 MiB
(`packed`, binding 14) that the host reads back. The host marks them, and the edges an edit
changed, in an `EdgeChanges` bitmap (`domain/edge_changes.rs`), and every write of the edge section
(end of a run, checkpoint, a replica's barrier, every tick in the `file` tier) writes only those
records, adjacent ones together. A tick that changes nothing writes no edges.

A record's version byte is the user's: which kind of node or edge it is. `create` writes it (0,
or what the set-up files return) and a tick never does, of a node or an edge, nor does an edit:
keep that. The model reads it (`NodeContext.version`, `EdgeContext.version` and
`nodeVersion`). A set-up file (`--setup FILE`, any number, only when creating) is a WESL
module with `setupNode`, `setupEdge` or both, each from the record the model made (version
and info) to the one the file gets; `create` calls them through the `setup` module, which
`domain/model/generated.rs` makes to call the files' (modules `setup0`, `setup1`, …) in order. It can't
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
sends. `spikke digest PATH…` (`commands/digest.rs`) hashes a network's state, the same for a whole file and
for its parts; change `DIGEST_LABEL` with what it covers.

A **network file** is one YAML file that describes a network and its run, the same on every
machine: `space`, `edges`, `model`, `setup`, `shards` (a count, or a list with each shard's
`nodes` and `quorum`), `quorum`, `checkpoint`, `retries`, `log`, `from`, `delay` (the wait before every
tick: see the delay below), `inputs`, `outputs`
and `socket` (only without replicas: see the live socket below), and `replicas` (each
`name`, `shard`, `address`, `key`, and its machine's own `file`, `identity`, `listen`, `adapter`,
`ram-budget`, `gpu-budget`). It replaces the manifest file and `--manifest`, which is refused
with the command to use. `domain/manifest/` reads it as the text written (`yaml.rs`: the key
decides what a value is, never YAML's guess; an unknown or repeated key, an anchor, an alias, a
tag and a second document are refused, every refusal with its line) into a `NetworkFile`: the
`Manifest` the protocol uses, the model and set-up paths, and each replica's `Own`. When
`network` is left out the id follows from the space, the edges and every shard's node count
(`shards::derived_network`), so machines that create from the same file make parts of one network.
`Manifest::hash` is what replicas compare: it covers the network, every shard's nodes and
quorum, the settings and each replica's name, shard, address and key, and not the paths nor a
machine's own settings; change its label with what it covers. `engine/network_file/` is the
file on disk (`OnDisk`): paths relative to its folder, the default shard file
(`net.1of3.bin` for `net.yaml` and for `net.yaml.next`), and which replica a machine is
(`Selection`, `OnDisk::own_replica`: `--identity`'s key, else `--replica NAME`, else the only
replica of `--shard K`; what is given more than once must agree, and a flag wins over the
entry's setting). `spikke create NETWORK [OUT]` (`commands/create/from_network.rs`) makes the
file of every shard, or of the one `--shard K` or `--replica NAME` names, and checks that none
exists before it creates any. Beside a network file `--model`, `--setup`, `--network` and the
`K/N` form of `--shard` are refused: the file says those.

**The live socket.** `spikke run NETWORK` of a network file that lists no replicas
(`app/dispatch.rs` reads it to choose) runs every shard in this process from the default files
beside it (`commands/ticks/network_run.rs`, then `run_parts`, the loop of `run_shards`), and
refuses `FILE`, `--shard`, `--replica`, `--identity` and `--listen`
(`ReplicaOptions::check_one_process`). Its `inputs` and `outputs` (`FIRST..END`, an index, or a
list of those, in the whole network: a `NodeSet`, `domain/node_set.rs`, in the order written)
and `socket` (a loopback address only, `127.0.0.1:9100` when left out) are read by
`domain/manifest/live_io.rs` into `NetworkFile::live` (`LiveIo`), not into the manifest's hash;
beside `replicas` they are refused, since replicas must add a signal at the same tick. The run
opens a WebSocket (`engine/socket_io.rs`: `SocketIo`, in `Feeds::socket`; the messages are
`domain/socket_messages.rs`; the server is `platform/websocket/`, a thread per client,
`tungstenite`). A client gets a hello, then after every tick `{"type":"outputs","tick":T,
"outputs":[…]}` (the outputs of the `outputs` nodes in the order named, read back as
`--record-outputs` reads them, in every tier); it sends `{"signals":[[node, channel,
amount]]}`, which `part_tick::run_tick` takes once a tick, as the tick starts, and adds to what
that tick reads (`ChunkProcessor::deliver_before_tick`, into the inbox buffer the tick reads,
not `nextInbox`): a tick's frame goes out at its barrier, so what a client answers in the wait
before the next tick is read by it, and nothing is taken after the last tick, so no file holds
one.
**Nothing waits for a client:** a slow one gets the newest frame and misses the others, a
message that can't be written stays the only one on its way, and a signal that comes after the
last tick began is lost. Keep that, and keep the socket on this machine: a handshake whose
`Origin` isn't a page of `localhost`, `127.0.0.1` or `[::1]` is refused
(`platform/websocket/origin.rs`).

**The delay.** `--delay MILLISECONDS` (`Options::delay`), or a network file's `delay`
(`NetworkFile::delay`, not in the manifest's hash; the flag wins, `OnDisk::options`, and
`--delay 0` is no wait), makes a run wait before every tick, the first too
(`platform/pause.rs`: `pause::wait`, which looks every 20 ms). The wait is the tick's first
step, at the top of every tick loop (`tick_in_ram`, `tick_in_file`, `tick_parts`): at each look
the monitor is shown the records as between two ticks (`in_ram::show`, `show_tick`), and a
Ctrl-C ends the wait, after which the tick runs and the run ends with it, as it does with the
tick a Ctrl-C comes in. A replica waits in `ReplicaRun::compute` (`wait_before_tick`,
`ReplicaRun::pace`), only before a tick it computes in step with the run (first attempt, not
from the log), so one that is behind catches up; its wait keeps the monitor's view
(`keep_view`) and ends when the run is being stopped, here or by another replica. The delay of
a `.next` file is not read. Keep the wait out of everything a tick computes: a run with a delay
leaves the bytes the run without one leaves, which a test holds.

`spikke run NETWORK [FILE]` runs this machine's shard as one replica of a run of several
processes (`commands/replica/`): every replica of a shard computes every tick, signs a vote for the
digest of its result (`domain/vote/`: the batch to every shard, its batch to itself included, by
SHA-256, the GPU's digest words of the node records, of what the shard's own edges sent,
and of the edge records as the edges' own results left them, always computed, and the host's
words of the lists as the tick began, `digest::target_words`, which a replica keeps until its
lists change), and a tick of a shard is committed when its quorum (`domain/manifest/`) of replicas
voted the same. A batch is four sections, each a u32 LE count and its fixed-size records: the
signals (12 bytes); the edits of the receiving shard's edges (`EDIT_RECORD_BYTES`, 38), in
`Edit`'s order; every change of destination the sending shard's tick made
(`DESTINATION_RECORD_BYTES`, 33: its own edges' results and the destinations its nodes set,
`barrier::destination_changes`), sorted, the same to every shard; and the edges its nodes
asked to add that lead into the receiving shard (`CONNECT_RECORD_BYTES`, 16), sorted. A shard's
batch to itself holds the edits of its own edges. A batch whose sections aren't whole records
is refused, and `list_changes` refuses a change or a connect its shard can't have made. At
every barrier (live, after taking a result, in replay and in `sync`) the signals are
delivered, then the edits applied, then the lists follow the changes of every batch and get
the connects of those to this shard (`barrier::move_lists`), then `end_tick`, so a vote, and a
result a replica serves or takes, is the state from before the barrier. Lists that outgrow
the room a replica's run reserved for them, at a barrier or with a result it took, stop every
replica, as a Ctrl-C does (`request_stop` with `Stop::Outgrown`: hold, the highest tick in
progress, `/replica/stop?tick=T&outgrown=SHARD`; a stop takes the highest tick asked for). That
is at most one tick past the outgrown lists, since no replica passes a barrier without every
shard: that tick reads them from a view buffer grown once (`barrier::fit_lists`,
`ChunkProcessor::grow_view`, an error if the GPU can't hold it). Every replica writes its file
at the stop tick, whole; those whose lists outgrew exit with `barrier::outgrown`, the others with
one that names the shard (`outgrown_elsewhere`), and a run again goes on from that tick
everywhere. A replica that is behind (it computed the tick as from the log, and another has
completed more ticks: `furthest_peer`) stops nobody: its group committed those ticks without it
and goes on, so it writes its file where its lists outgrew and leaves alone with `barrier::outgrown`,
as any replica may, and catches up when run again. Replicas talk only over the link, and nothing
in `commands/replica/` trusts an answer: votes are signed, and batches and results taken from others are compared with the committed votes before use. Keep that. The
digest words (`digest` buffer, `tick` and `seal`) must stay sums that don't depend on chunks or
invocation order, and `domain/digest.rs` must compute the same words on the host: a test holds both.
A replica writes its file only at a barrier (end of run, checkpoints, the tick a Ctrl-C stopped
everyone at), status flag first.

More of the replica protocol, all in `commands/replica/` unless named (the guide's "replicas" section
has the details):

- A result is taken with its lists, the `edgeTarget` section whole (`/replica/state?…&
  section=targets`, which says its own length), checked as a section and against the vote's
  `targets`; not at all when the lists held are the committed ones. `sync` reads the file's
  lists (`sections::read_targets`; damaged ones are taken whole) and writes them with the rest.
- A replica that isn't in the committed group takes the committed result: of a result it holds
  most of, only the digest blocks that differ (`/replica/words`, `fetch_blocks`), each checked
  against the committed vote like a whole result. The lists come whole, and the length a peer
  names for them (their free pointer) is judged before they do (`lists_length`): none past
  `Client::lists_bound` (the run's `plan::lists_bound`, a sync's default RAM budget) is
  downloaded, and when no replica gives the committed lists within it, the run ends as lists
  that outgrow their room end it (`lists_past_bound`).
- A vote carries an `attempt` (signed). When no group of an attempt can reach the quorum any
  more (`Tally::can_commit`), every replica computes the tick again from the records before it
  (`compute_again`), up to the network file's `retries` times.
- Votes and batches of the last `log` ticks (network file) are kept: a replica that was away
  computes the ticks it missed from them (`replaying`), and takes a result only when the log
  doesn't reach back. One that falls behind during the run takes the result of a tick
  committed without it only when a replica of its group holds it (`result_to_take`), and
  otherwise computes the tick from the log too: a replica keeps a result only when asked before
  its next tick is committed, and its group may be waiting for this one's vote on a later tick.
  Nor does it stop computing a tick half-way for a result nobody holds.
- A replica whose shard doesn't fit in RAM runs in the `file` tier: its file is "being written"
  between barriers, the result it serves the others is an unlinked copy beside the shard, lists too
  (`keep_in_file`), and `retries` is refused with it.
- A replica that gets no answer from another asks a third to pass the question on
  (`Client::through_relay`, `Shared::relay`, `/replica/relay/NAME/replica/…`), which passes it
  on again if it can't reach `NAME` either (`…/NAME/via/A,B/replica/…`: where the question has
  been, never sent there again), through at most `MAX_RELAYS` replicas: keep that bound, since
  the list is only what the senders say. The answer is believed no more than any other.
- A replica measures the balance of its run and only says what it finds, as warnings
  (`Shared::tell`; the guide's "balance" section). `Shared::count` is the one way a vote enters
  the tally: it notes when the vote came and when the tick of its shard was first committed
  here (`shared/seen.rs`). At the end of a barrier `ReplicaRun::balance_end`
  (`main_thread/balance.rs`) takes the sample of a tick computed in step with the run (first
  attempt, not from the log, right after a tick computed the same way), counted from the
  moment the tick could begin, notes whether the shard committed the tick without this
  replica, and tells the findings of `domain/balance/` that are news; `balance_summary` says
  what holds once more after the closing summary. It only reads the clock: never let a moment
  or a finding decide anything about a tick, a vote or a wait, and never resize a shard of a
  network that exists.
- The replicas of a run change only through `<network file>.next`: a network file with a
  `from: TICK` key, which every replica of both files must show (`/replica/status`) before the
  tick. It must describe the same network (id, space, edges, the nodes of every shard:
  `Manifest::same_network`, `can_follow`). Each tick is judged by the `Manifest` that held for it
  (`Members`, `Shared::rule`): never judge an old tick by a new quorum.

- `rust/shaders/core/graph.wesl`: the compute shader (entry points `create`, `destinations`, `tick`, `gather`, `deliver` and `seal`), in WESL (WGSL
  plus `import package::module::item;`). `domain/model/compile.rs` compiles it, the modules it imports and the
  model into one WGSL module with the `wesl` crate when a run starts; `build.rs` compiles it too
  (`$OUT_DIR/graph.wgsl`), so a mistake stops the build. Shader files are `.wesl`:
  `rust/shaders/model.wesl` is the built-in model and `rust/shaders/core/` everything else the
  shader is made of. A module's path is its file's under `rust/shaders/` (`package::model`,
  `package::core::structs`), in `build.rs`, in `compile.rs` (whose `MODULES` are under
  `package::core`) and in the editor. A model or set-up file that imports the framework by its
  old path (`package::structs`) is refused with the new one, and the hash a file keeps of a
  model or a set-up file reads `package::core::` as `package::`, and `node` and `edge` as
  `neuron` and `synapse`, the names the framework had for them before
  (`domain/model/imports.rs`, `NAMES_BEFORE`), so files created before the framework moved into
  `core/` and before the rename still run: keep that. `wesl.toml` is
  the project file wgsl-analyzer needs to resolve the imports in the editor.
  `navigate.wesl` holds the record and space helpers, `bindings.wesl` the buffers (declared once,
  imported elsewhere), `constants.wesl` the record layout (must match `domain/format/layout.rs`) and `DIMENSIONS_COUNT`, the
  dimensions the shader is compiled for: `Model::wgsl_for` replaces that line's text for the
  file's space (`DIMENSIONS_LINE` there: keep the two the same), and `build.rs` and the
  shader tests compile it as written, with 5, `api.wesl`
  what a model is written with, `structs.wesl` its types (`EdgeResult`, `EdgeChange`),
  `model.wesl` the built-in model, `changing.wesl` the `change` of a model without one
  (`CHANGES = 0`; `domain/model` puts a module that calls the model's in its place,
  `changing_module`), `connecting.wesl` the `connect` of a model without one (`CONNECTS =
  false`; `domain/model` puts `CONNECTING_MODULE`, which calls the model's, in its place),
  `setup.wesl` the set-up of a file created without `--setup`. A new framework module must be
  added to `MODULES` in `domain/model/compile.rs`.
- `rust/tests/models/`: `still.wesl` (a tick only counts in a node's first info byte: the end-to-end tests
  use it to tell what a run wrote), `ring.wesl` (results with a closed form), `echo.wesl` (outputs with a closed
  form), `hebb.wesl` (edges that change their own info, with a closed form), `hop.wesl` (an
  edge that changes where it leads, with a closed form), `nudge.wesl` (nodes that edit edges
  with `change`, one of them an edge that doesn't exist, with a closed form), `nudge_echo.wesl`
  (the edits of `nudge.wesl`, with edges that send their info, so the nodes show which info a
  tick read), `nudge_move.wesl` (edits that move edges across the parts of a network, on top of
  edges that change their own info, with a closed form), `kinds.wesl` (a model that does
  what the version bytes say, with the set-up files `kinds_setup.wesl` and `kinds_tenfold.wesl`)
  `incoming.wesl` (nodes that count their incoming lists and sum their sources'
  coordinate 0), `drift.wesl` (every edge moves one node further in every tick, so its lists
  compact every second tick) and `grow.wesl` (every node adds an edge in every
  tick with `connect`, a bijection of the space, so every list grows by one a tick and the
  lists outgrow the room a run plans for them, with a closed form), `funnel.wesl` (the
  edges `connect` adds all lead into shard 0 of three of `SPACE`, so only that shard's lists
  outgrow their room), `tally.wesl` (a node outputs the sum of everything it received, so
  a signal sent over the live socket shows in every later output) and `pulse.wesl` (the model
  of the guide's quick start, which shows the file whole: a pulse that goes around a ring, one
  node a tick).
- `rust/shaders/core/navigate_test.wesl`: test entry points for the helpers, compiled by `build.rs` to
  `$OUT_DIR/navigate_test.wgsl` and run by `src/engine/shader_tests/`.
- `rust/src/main.rs`: entry point (parse, run, print errors). The rest of `rust/src` is five
  layers, a folder each, and a layer names only itself and the layers after it in this list
  ("Code organization" below has the rules, and `rust/tests/structure.rs` holds them). A
  folder's `mod.rs` is its contents page: what the folder is for, and each of its files with
  what it is for. Start there.
- `rust/src/app/`: the program as the user meets it.
  - `cli/`: command-line parsing into a `Command` (`flags.rs` reads every flag, once;
    `parse.rs` and `job.rs` choose the command from the words that are left; `network.rs` the
    commands that take a network file, `create`, `run` and `sync`).
  - `dispatch.rs`: one call into `commands` for each `Command`.
  - `usage.rs`: the text of `--help`.
- `rust/src/commands/`: what the binary does, one module a command: safety checks, plan output,
  then the `engine`. No command calls another.
  - `create/`: `spikke SPACE EDGES [OUT]`, a new file (`new_file.rs` the command, `lists.rs`
    its incoming lists, `build_targets`; `fill.rs` its records), and `spikke create NETWORK`,
    the shard files of a network file, each made the same way (`from_network.rs`).
  - `ticks/`: `spikke PATH… --ticks N`: one file in place (`one_file.rs`: `run_ticks`;
    `in_ram.rs` and `in_file.rs` the chunk loops of the tiers; `overwrite.rs` the in-place
    overwrite; `tick_run.rs`: `TickRun` and `Feeds`), and all the shards of a network together
    (`shards.rs`: `run_shards`; `part.rs`: a part and its loading; `tick_parts.rs`: the loop,
    of `part_tick.rs`, a tick of every part, and `parts_barrier.rs`, its barrier;
    `finish_shards.rs`: the files written); and `run NETWORK` of a network file without
    replicas (`network_run.rs`: `run_network`), its shards together with the live socket.
  - `replica/`: `spikke run NETWORK`, one replica of a run, and `spikke sync NETWORK`
    (`run.rs`, with `options.rs`, the network file and which replica of it this is, and
    `prepare.rs`, what it does before its threads start, and `sync.rs`): `main_thread/` is the run (`ReplicaRun`: the
    tick with its barrier, taking a result from the group, stop), `shared/` what every thread
    knows (`Shared`, `State`), `server/` the questions replicas ask each other (`/replica/…`)
    and the monitor's, `client/` the questions it asks (`Client`), `batch/` a batch as bytes,
    `hooks.rs` the test hooks.
  - `digest.rs`: `spikke digest` (`DIGEST_LABEL`).
  - `monitor/`: what `spikke monitor` answers, as a function from request to response
    (`service.rs`: `Monitor`): the embedded page, the file list, byte ranges (`own_files.rs`);
    the token, `Host` and `Origin` checks (`browser.rs`); the peers' files and requests passed
    on to them (`peers.rs`, through the `Peers` trait, faked in tests). `serve.rs` and
    `browser_socket.rs` are the monitor's HTTP loop (`tiny_http`, one thread) and the token;
    `peer_socket.rs`, with `--identity`, the socket peers connect to (a thread per connection).
    `web_assets.rs`: the web build embedded by `build.rs` from `web/build`, and the page served
    without one.
  - `key.rs`: `spikke key new|show`.
- `rust/src/engine/`: running a graph on this machine: the parts the commands are built from.
  - `options.rs`: `Options`, what the user asked of a run.
  - `graph_file/`: positioned section reads and writes, status flag, fsync, and the advisory
    lock (`flock`) that keeps two runs off one file; `check_parts`, the files of one network.
  - `network_file/`: a network file on disk (`OnDisk`): its paths, the default name of a shard
    file, and which replica of it a machine is (`Selection`, `OwnReplica`).
  - `planning/`: the budgets and the plan of a run (`plan_file`, `plan_parts`, `section_cap`),
    the checks before it starts (`check_lists_fit_ram`, `check_disk_to_overwrite`), and what a
    run of one file starts with (`Setup`, `load_model_of`).
  - `sections/`: the sections between a file and RAM: host reads and writes in 64 MiB slices
    (`IO_SLICE_BYTES`), a chunk's records, and the lists (`read_targets`, `save_targets`,
    `write_list_changes`).
  - `chunk_processor/`: GPU steps for one chunk (`create`; upload, `tick`, read back,
    check, drain the outboxes, `gather` the changed edges) and the two inbox buffers of the
    whole file, swapped at the end of a tick.
  - `barrier/`: what the host does at a tick's barrier: `route` and `route_barrier`,
    `destination_changes`, the edits (`apply_edits_in_ram`, `apply_edits_in_file`) and the
    lists (`move_lists`, `upload_lists`, `fit_lists`, `outgrown_lists`, `outgrown`).
  - `socket_io.rs`: `SocketIo`, the live socket of a run of one process: the signals clients
    sent for the next tick, and the outputs frame of every tick.
  - `inputs.rs`: `--input`, signals from outside by the tick count that reads them. An
    input is never written to a file: `Feeds::deliver_next` in `commands/ticks/tick_run.rs`
    adds it just before the tick that reads it and not after the last tick of a run, so a run
    in pieces reads each once. A replica adds the next tick's at its barrier (after the vote
    and the snapshot) and takes them out of the inboxes it writes (`write_file`); replicas of a
    run compare `Inputs::hash`.
  - `recorder.rs`: `--record` and `--record-outputs`, the node records or the outputs of
    a range after every tick (its own file layout, with its own `VERSION`). The outputs of a
    tick (`outputs` buffer, a word per node of the chunk) are never state: nothing in a tick
    may read them, and no graph file holds them.
  - `report.rs`: what a run prints about itself (`print_graph`, `print_model`, `print_plan`).
  - `live/`: the Unix socket a run answers the monitor of its machine on (status,
    traffic, events, records between two ticks), and the monitor's side of it; and the `.kept`
    file in the user's state directory where a run leaves its traffic history and events for
    the monitor and for the next run of the file (`keep` and `take_up` are the run's, `kept`
    the monitor's and only reads; found again for a file that was moved, by what the file is on
    disk: `Identity::moved_from`). Read-only: never add a request that changes a run. The tests
    give every run `SPIKKE_STATE_DIR`, so none writes into the home directory.
  - `watch/`: what a run of one process (one file, or each part of shards run
    together) answers there: `Watch`, and the view `commands/ticks/in_ram.rs` makes between two
    ticks (`show`). A run in the `file` tier makes none.
  - `shader_tests/`: GPU tests of the `navigate.wesl` helpers, each through one entry point
    of `navigate_test.wesl`, compared with the host's computation.
- `rust/src/domain/`: the rules, in memory: nothing here opens a graph file or uses the GPU.
  - `format/`: file header encode/decode/validation, section layout, `Dimensions` and
    positions.
  - `model/`: compiles a model and the set-up files with the shaders; its `CHANNELS`,
    `CHANGES` and whether it declares `connect`, and the hashes of its source and of the set-up
    files that a file keeps.
  - `plan/`: tier and chunk-size planning (pure, no I/O).
  - `edge_target/`: `EdgeTargets`, the host's copy of the `edgeTarget`
    section (layout, append and remove, the barrier's changes and connects, compaction, a
    chunk's view and `ListSizes`), and the routing of connects to the part that holds the
    destination.
  - `node_set.rs`: `NodeSet`, nodes a network file names, as runs in the order written.
  - `socket_messages.rs`: what the live socket and its clients say (the hello, the signals, an
    error, `OutputFrame`), as JSON text.
  - `edit.rs`: the edits nodes ask for (`Edit`, in the order they are applied), their
    routing to the shard that holds each edge, and applying one to a record.
  - `edge_changes.rs`: `EdgeChanges`, one bit per edge record of a file changed since it
    was last written, and the runs of adjacent ones a write puts in the file.
  - `digest.rs`: the digest words of a tick computed on the host (must match `graph.wesl`).
  - `manifest/`: the network file as text: its YAML (`yaml.rs`), the nodes of every shard and
    the network id that follows from them (`shards.rs`), and the `Manifest` of a run: the
    network, replicas, quorums, checkpoints, `retries`, `log` and `from`; and the live
    socket's `inputs`, `outputs` and `socket` (`live_io.rs`), which are not in the manifest. Its
    hash covers what replicas must agree on: change the label in `hash` with what a manifest
    holds.
  - `vote/`: signed votes, the commit rule and evidence (pure, like `plan/`).
  - `balance/`: what a replica finds out about the balance of its run from the ticks it
    measured, times as numbers: the last 100 ticks (`Window`, `WINDOW`) and their medians, the
    three findings (`findings`: a shard that holds the network back, one that waits for the
    others, a replica slower than its group), the shard sizes that would even the ticks
    (`suggested_sizes`), and the warning's text and whether it is news (`describe`, `Told`).
    Advice only.
  - `traffic.rs`: counters of what a replica exchanged, per peer and kind, and the bytes
    of each of the last seconds and of each minute of the last day in the shape the page reads.
  - `events.rs`: what happened in a run, for the page: the last 500 events, numbered so
    the page asks for those after the last it has. In memory only. A replica adds one with
    `Shared::tell` (prints it too) or `note`: neither may be called while the state's lock is
    held.
- `rust/src/platform/`: the machine under spikke; nothing here knows of graphs.
  - `gpu/`: shared host code (adapter and device pick, pipeline build with shader
    diagnostics, buffer helpers, timed dispatch).
  - `link/`: the encrypted link between machines: TLS 1.3 (`rustls`) where each side
    accepts only the keys it was given (a peers file, or a run's network file), carrying questions
    (`GET`, or `POST` with a body) and their answers one after the other; a connection is kept
    for the next question, and a question on a kept connection that was closed is asked again,
    so every question must be harmless when it arrives twice. The monitor's side takes only
    `GET` (`Link::answer`); replicas use `Link::answer_questions`.
  - `identity.rs`: a machine's Ed25519 key pair (`spikke key new`) and public keys.
  - `interrupt.rs`: Ctrl-C: the stop flag checked between steps, and the file state a second
    Ctrl-C cleans up or reports before it quits.
  - `system.rs`: total RAM and free disk space.
  - `pause.rs`: a wait that its caller can end early and use (`--delay`, the wait before every
    tick).
  - `progress.rs`: progress bars on stderr and byte formatting.
  - `websocket/`: a WebSocket server on this machine (`Hub`): clients' messages parsed and kept
    for the run, the newest message for every client, a thread per client that never holds the
    run up; pages of other sites refused by `Origin`.
  - `hash.rs`: SHA-256. `size.rs`: byte counts as `usize`. `error.rs`: the `Result` of every
    fallible step.
- `rust/tests/structure.rs`: reads `rust/src` as text and holds the rules of "Code
  organization": the layers, the 300 lines of a file, and the contents page of every folder.
- `rust/tests/cli.rs`: end-to-end tests of the binary. Most scenarios run in every tier: they loop
  over `TIERS` (`Tier`: name and the budget options that force it) and assert the printed
  `tier: X` line with `tier.assert_in`, so a budget that stops forcing its tier fails the test.
  The replicas of a `TestRun` loop over `SHARD_TIERS`, the same budgets (`TestRun::new_in` and
  `start_in`); a `TestRun` writes a network file with every replica's `file` and `identity` and
  starts each with `run NETWORK --replica NAME`; a test whose graph needs other budgets has a table of its own (`SMALL_TIERS`,
  `HOP_TIERS`, `EDIT_SHARD_TIERS`, …), and a run in the default plan asserts `tier: gpu`. A
  table's budgets are those of the chunks: `spikke()` and `start_spikke()` set
  `SPIKKE_TEST_CHUNK_BUDGETS` (`CHUNK_BUDGETS`), so the run adds what it keeps for its lists on
  top of each budget given, and `spikke_as_given` passes budgets as they are. A started process
  is a `Spawned`, killed and waited for when dropped still running. Every
  `#[test]` has an entry in the site's coverage catalogue, whose page links each test to its
  line: a change to this file also runs `cd site && npm test && npm run build` and commits
  `docs/` with it (see "Documentation site").

The file format version (`VERSION` in `domain/format/layout.rs`) must be bumped on any change to the file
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
cargo run --release -- g.bin --ticks 100 --delay 250   # the same, waiting 250 ms before every tick
cargo run --release -- p0.bin p1.bin --ticks 100   # every shard of a network, together
cargo run --release -- 64x64x16 3 m.bin --model my.wesl   # with your own model
cargo run --release -- 64x64x16 3 k.bin --setup kinds.wesl   # set versions and info of the new records
cargo run --release -- g.bin --adapter intel   # on the adapter whose info line contains "intel"
cargo run --release -- 64x64x16 3 part.bin --shard 0/2   # only the first half of that network
cargo run --release -- create net.yaml                   # every shard file of the network net.yaml describes
cargo run --release -- run net.yaml --shard 0 --ticks 100   # this machine's replica of shard 0
cargo run --release -- sync net.yaml --shard 0           # catch its file up with a run under way
cargo run --release -- digest g.bin     # the tick and a SHA-256 of the network's state; only reads
cargo run --release -- monitor g.bin    # web page over graph files; needs web/build to show the page
cargo run --release -- key new a.key    # a key pair, to link monitors on different machines
cargo test --release                    # needs a GPU adapter
cargo fmt
cargo clippy --release --all-targets -- -D warnings
```

Before calling work done: `cargo fmt`, `cargo clippy --release --all-targets -- -D warnings`
clean, and `cargo test --release` passing. After a change to `rust/tests/cli.rs`, also
`cd site && npm test && npm run build`, and commit `docs/` with it: the coverage catalogue and
the page's links to the tests' lines follow the file. The same after a change to
`rust/shaders/model.wesl`, to `rust/tests/models/pulse.wesl`, to a function of
`shaders/core/api.wesl` or `navigate.wesl`, or to the declaration of `change` or `connect`: the
guide's quick start, its function tables and its model example follow those files (see
"Documentation site").

Test-only environment hooks (for the integration tests; never set them in real runs):

- `SPIKKE_TEST_FREE_DISK_BYTES=<n>` replaces the measured free disk space.
- `SPIKKE_TEST_CHUNK_BUDGETS` (set) makes the budgets given those of the chunks: a run adds the
  lists' reserve to a given `--ram-budget` (`plan::list_reserve` of each file; `list_reserve` in
  `tests/cli.rs` repeats it) and the view buffers of the chunks those budgets give to a given
  `--gpu-budget` (`plan::view_capacity`), and fails when its chunks then differ
  (`planning::plan_file`, `planning::plan_parts`).
- `SPIKKE_TEST_INTERRUPT_AFTER_CHUNKS=<k>` acts as Ctrl-C right after chunk step `k`. The file
  tier counts one step per chunk (read, processed and written back); the gpu and ram tiers count
  each chunk once when processed and once when written, so `k = 2n` lands after the last write.
- `SPIKKE_TEST_QUIT_AFTER_CHUNKS=<k>` acts as two Ctrl-Cs (a forced quit) right after chunk step
  `k`, counted the same way.
- `SPIKKE_TEST_REPLICA_DELAY_MS=<n>` makes a replica wait before it computes each tick, also
  one it computes again or from the log, as a slow machine would (`--delay` is the run's own
  wait);
  `SPIKKE_TEST_REPLICA_LIE_FROM_TICK=<t>` makes it vote for a result it didn't compute;
  `SPIKKE_TEST_REPLICA_FAULT_AT_TICK=<t>` flips one bit of what it computed in that tick, once;
  `SPIKKE_TEST_REPLICA_TARGET_FAULT_AT_TICK=<t>` flips one bit of an entry's source in its lists
  at the start of that tick, once, after the vote's words of them are taken, so the next vote
  differs;
  `SPIKKE_TEST_REPLICA_UNREACHABLE=<names>` makes its own connections to those replicas fail;
  `SPIKKE_TEST_START_GRACE_MS` and `SPIKKE_TEST_GIVE_UP_MS` shorten a replica's waits;
  `SPIKKE_TEST_BALANCE_WINDOW=<n>` makes it judge the balance of the run from its last `n`
  ticks, not the 100 of `balance::WINDOW`.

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
  (`NodeInfo`: 4 words; `EdgeInfo`: 2, of which only the low byte of the second is kept
  and the rest reads as 0), read and written with `getNodesU32`, `setNodesU32` and the edges'
  twins, which join the parts of two storage words. Don't spread what a model changes one byte
  to a `u32`.
- An entry point's pipeline has only the bindings it uses: `Gpu::dispatch_bindings` takes each
  buffer with its binding number (`create` 0 to 4, `destinations` 2, 3, 4 and 18, `tick` 0 to
  8, 10 to 13, and 15 to 17, `gather` 1, 2, 13 and 14, `deliver` 2, 6 and 9, `seal` 2, 6 and
  10). `tick` binds 15 storage buffers,
  more than WebGPU's portable default of 8: `TICK_STORAGE_BUFFERS` in `chunk_processor/params.rs` is
  checked against the adapter's `max_storage_buffers_per_shader_stage` before anything is
  built, and a debug assertion in `run_tick` keeps it the count of what `tick` binds. Change
  both with the bindings.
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

- `rust/src` is five layers, a folder each, from the user down to the machine: `app`,
  `commands`, `engine`, `domain`, `platform` (the list under "Project" says what each holds).
  A file names `crate::<layer>` only of its own layer and of those after it in that order, and
  only `main.rs` names `app`. What a lower layer needs from a higher one moves down.
  - `app`: the command line. It decides nothing about graphs.
  - `commands`: one module for each thing the binary does. No command calls another: what two
    of them share is in `engine`.
  - `engine`: the parts a command is built from, which read and write graph files and use the
    GPU.
  - `domain`: the rules as pure code: no graph file, no GPU device, no socket, no thread (the
    plan takes the adapter's limits as numbers, `GpuLimits`).
  - `platform`: the machine. Nothing in it knows what a graph is.
- A folder is one abstraction, and its `mod.rs` is its contents page: `//!` text that says what
  the folder is for and names each of its modules with what it is for, then `mod` declarations
  and `pub use` re-exports, and nothing else. Read it before any file of the folder.
- Leaf modules are private (`mod x;`); what the rest of the crate uses is re-exported by the
  folder's `mod.rs` and named through the folder (`crate::domain::plan::Budgets`). Files of one
  folder name each other by leaf (`crate::domain::plan::budgets::Budgets`), and what only the
  folder uses is `pub(super)`. Paths start at `crate::`.
- No file of `rust/src` is longer than 300 lines, tests included. Split a file by what its
  parts are for, each with a name that says it, never at a line count.
- A function reads at one level: that of a command, or of a tick, names its steps, and each
  step is a function of its own in the file its name leads to.
- Name a leaf module and its file after its main item (`Foo` → `foo.rs`); a leaf never has its
  folder's name (`gpu/device.rs`, not `gpu/gpu.rs`).
- Tests are an inline `mod tests` while the file stays within 300 lines, and otherwise the
  leaf's `tests.rs` (`leaf/tests.rs`, or `leaf/<what>_tests.rs` for several), declared
  `#[cfg(test)] mod tests;` in the leaf and starting with `use super::*;`. What the tests of
  several leaves share is the folder's `testing.rs` (`#[cfg(test)] mod testing;`).
- No glob imports, except `use super::*` in a leaf's tests (inline or in its `tests.rs`).
- A `use` imports from one module only: `use a::b::{C, D};` yes,
  `use a::{b::C, E};` no.
- Import traits inside the function that uses them, unless used throughout
  the file.
- Call free functions from other modules qualified by module:
  `use std::mem;` + `mem::swap(..)`, not `use std::mem::swap;`.
- Import types and use them unqualified (`Buffer`, not `memory::Buffer`),
  unless the name is ambiguous (`io::Error`) or would need renaming.
- A constant used as a `match` pattern must be imported: an unresolved upper-case name in a
  pattern compiles, as a binding that matches everything, and shows only as warnings
  (`unreachable pattern`, `unused variable`). Keep the build free of warnings.
- `rust/tests/structure.rs` reads `rust/src` as text and fails when a file is outside the
  layers or over 300 lines, when a layer names one above it, when a `mod.rs` holds more than
  its text, declarations and re-exports, or when it doesn't say what one of its modules is for.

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
of `mockBaseQuery.ts` and `rust/src/commands/monitor/` must stay the same.

The monitor only reads, and must stay that way: no request may change a file or a run. It never
holds a file lock between requests. A request for events may wait for one (`wait=`, at most
`MAX_WAIT_SECONDS`): the monitor polls the run's socket meanwhile, the run never waits, and the
HTTP loop answers such a request on a thread of its own (`Monitor::may_wait`). A file that a run holds is answered for by the run
(`engine/live/`; `Shared::live` in `commands/replica/server/for_monitor.rs`, `Watch` in
`engine/watch/`), which copies its records for
the monitor only between two ticks (`keep_view`, `show`) and only while the monitor asks. The states the page names
(`domain/replica/enums`) are those of `page_state` beside `Shared::live`. The kinds of event it
names (`domain/event/enums`) are those of `Kind` in `domain/events.rs`.

The browser's side of the monitor stays on `127.0.0.1` behind the token. Machines reach each
other only over the link (`platform/link/`): never add a second way in, and never let a peer's answer
reach the browser as anything but JSON or bytes. Monitors are equals: a peer is answered about
this machine's own files only (`/peer/…`), so a request is never passed on twice. The page puts
the shards of a network together (`domain/network`) and draws a space of any number of
dimensions (`domain/space`: every dimension past the third is turned into view or sliced); the
Network page also lists a section as its 32-bit words (`features/wordView`: only the rows in
view exist and only their records are asked for, so keep it free of anything that grows with
the network); a record index in a request counts within
one file, a node index on the page within the whole network.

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
  shared and core. `domain/record/constants` must match `rust/src/domain/format/`.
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

`site/` builds into `docs/` (`npm run build` removes `docs/static` and writes both pages,
`index.html` and `coverage.html`, and their assets again). Every component comes from
`@neuint/system-ui`, re-exported by `src/ds.ts`: import from there, never from the package, and
add a component of our own only when the library has none. `src/site.css` holds the layout and
the drawings the library has no part for (byte rows, bars, lanes), in the library's colours.

- `src/pages/Coverage/`: the coverage page (`coverage.html`), which describes every end-to-end
  test of `rust/tests/cli.rs`: what it sets up, what it asserts, the tiers it runs in and
  whether replicas vote in it, each with a small animation. `catalogue.ts` is the one list of
  them: an entry for every `#[test]` of `cli.rs`, keyed by the function's name, with the real
  numbers of the test (space, edges, ticks, replicas, quorum, budgets). The test in `tests/`
  reads `cli.rs` and fails when a test has no entry or an entry names no test, so adding,
  renaming or removing an end-to-end test means changing its entry in the same commit; a test
  marked `#[ignore = "bug: …"]` has the same reason in its entry's `ignored`, and the page shows
  it as a known bug. `source.ts` finds the tests and their lines in `cli.rs`; `rsbuild.config.ts`
  runs it when the site is built and gives the page the lines as `TEST_LINES`, not the file, and
  the build fails, naming the case, when an entry has no line. `matrixLayout.ts` lays out the
  matrix: a heading row for each group, which sums up its tests, and a row for each test, whose
  cells are those of its own column (`tiers`, `tierUnchecked` and `ignored` say which and how).
  `pictures/` draws a card's animation from its entry's `detail`, a module a picture, and
  `animate.ts` is their one frame loop: only pictures on screen run, and under
  prefers-reduced-motion each shows its last frame.
- `src/model/`: the rules the guide's calculators repeat, pure and tested: `space.ts` and
  `header.ts` (`rust/src/domain/format/`), `plan.ts` (`rust/src/domain/plan/`), `dispatch.ts`
  (`rust/src/platform/gpu/`), `stitch.ts` (`web/src/domain/network`), `node.ts` (`node` of
  `rust/shaders/model.wesl`). Change them with the code they repeat.
- `src/components/`: the page layout and the parts every section uses (`Section`, `Lab`, `Field`,
  `Out`, `DataTable`, …). `Signature.tsx` is a function's declaration whose parameters are
  buttons: a click on one opens what it is in a popup, which is the site's own (the library has a
  one-line tooltip on hover only) and is drawn in the page's body, since a table scrolls in a
  box of its own. `FunctionTable` is a table of functions. `highlight.ts` cuts code into
  pieces to colour (comments, keywords, types, names, numbers; the site's own, since the
  library has no highlighter), and never changes its text. A code block names its language,
  `<Pre lang="…">`: `wesl` (a model, the shader), `shell` (commands; in a block that marks them
  with `$ `, the other lines are what they printed), `yaml` (a network file), `python`, `data`
  (numbers and `#` comments); what a program printed has no language and stays plain.
  `Highlight` does the same for a line of code in a table. The colours are the palette's
  (`.tok-…` in `site.css`).
- A function has a row of its own in every table of the guide, with its declaration as the
  source has it; never put two functions in one row. The rows are data, not text in a section:
  `src/pages/Guide/sections/functions/` holds `model.ts` (the functions a model declares),
  `api.ts` (`shaders/core/api.wesl`) and `navigate.ts` (`shaders/core/navigate.wesl`), each
  function with what it does and what every parameter is, as text in which backticks mark code.
  `sections/example/steps.ts` is the built-in model cut into the steps of the guide's "A model,
  step by step": the lines of each step, and for every line what it does and why. The test in
  `src/pages/Guide/tests/` reads the shader files and fails when a function of `api.wesl` or
  `navigate.wesl` has no row, when a declaration differs from the source, when the steps
  together aren't `model.wesl` line for line, or when a line of a step isn't explained; so a
  change to those files means changing the rows or the steps in the same commit.
- The guide opens with its quick start (`sections/Start.tsx`, section `quick`): a small model
  shown whole, and the commands that create and run a network with it in one process on one
  machine, with what they print. `sections/quick/pulse.ts` is that model,
  `rust/tests/models/pulse.wesl` character for character (a test in `src/pages/Guide/tests/`
  holds the two together), and the end-to-end test
  `the_quick_start_pulse_travels_around_its_ring` types the quick start's commands and asserts
  what the guide shows of them. Change the three together, and keep the quick start to what a
  reader needs for a first run: the details are in the sections it points to.
- `src/pages/Guide/`: the guide, the site's main page. `sections/` is the text, `labs/` the interactive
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
