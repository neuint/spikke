# synapseTarget: design

Agreed on 2026-12-12 from two animated walkthroughs: the layout
(https://claude.ai/artifact/8HeMD2WUZ6C1cJRQ8zm3Fv) and the shards, runs and replicas
(https://claude.ai/artifact/BJLaacB915eWYUGrWZyZYE).

## What it is

Every file gets a fourth data section, `synapseTarget`: for each neuron of the file, the list of
the neurons that have a synapse to it, in a fixed order. On the GPU it is an array of `u32` words.

- Words [0][1] (bytes 0..8): a `u64`, little-endian, low word first: the first empty byte. That
  is also the length of the section in use.
- Words [2+2r][3+2r] (bytes `8 + 8r`..): the list head of the file's record `r`, neuron
  `first_node + r`. It holds the byte where its first entry starts, or 0 for no entry. 0 can't be an
  entry, because byte 0 is word [0].
- The heap starts at `8 + 8·nodes`. An entry is `2·D + 4 + 8` bytes: the source's position, a `u16`
  per dimension the space uses (as an edge's "to" stores it); the synapse's index among its
  source's synapses, a `u32` (`NO_INDEX` = `0xFFFFFFFF` for a synapse added by `connect`, which has
  no record); then a `u64` with the byte of the next entry of the same target, or 0 at the end.
  Entries are not word-aligned when `D` is odd. (Amended 2026-12-12 with the removal of `learn`,
  so that a neuron can name a synapse into it: see plans/2026-12-12-no-learn-design.md.)
- Adding source S to target T (`append`): read P from [0][1], write S's coordinates at P, leave the
  next 8 bytes 0, then either write P into T's head if it is 0, or follow the links to the entry
  whose link is 0 and write P there. Finally, write `P + 2·D + 12` into [0][1].
- Removing synapse (S, index) from T's list (`remove`, when a synapse moves): the link that points
  at its first matching entry gets that entry's link, and the entry's bytes are zeroed, a hole.
  The free pointer moves back, and holes are taken back, only when the heap compacts: a hole is
  never reused between compactions (see the amendment of 2026-12-14).

## Where synapses come from

- **`create`**: every synapse `create` makes is in its target's list. Each shard goes over every
  neuron of the space in index order, asks the model only where its synapses lead (the seed is
  enough), and appends the ones that lead into its own neurons. A shard needs no other shard's file.
- **A tick**: a model with a `connect` function may ask, for each neuron in each tick, for one new
  synapse from that neuron to a destination. The GPU never appends itself. It writes connect
  records, which the host sorts at the barrier and appends there.
- **An added synapse exists only in synapseTarget.** The edges section keeps exactly `EDGES` per
  neuron, and signals still go only through edges. A model uses the lists through `api.wesl`
  helpers, starting from `NeuronContext.firstIncoming`.

## Order: the one rule

The appends of a file are always in one global order: by tick, then by source's index in the
space, then by the order the source's synapses were asked for. As a result:

- every tier gives the same bytes;
- every replica of a shard has the same bytes;
- the whole file and its parts have the same list for every neuron, but different bytes (each file
  counts its own bytes). So `spikke digest` hashes the lists, never the raw section.

## Shards, runs, replicas

- **Connect records:** what a connect to a neuron of another shard needs travels like a signal. On
  the GPU it goes into a connect outbox, the host drains it after every dispatch, `route` sorts it
  per shard by source, and the shard appends after `deliver` and before `end_tick`. Connects within
  one shard take the same path, so one file and its parts make the same lists. A new synapse counts
  from the next tick.
- **A shard run alone** drops the connects to other shards, as it drops signals.
- **Batches:** a replica's batch to another shard carries the connect records after the signal
  records, so `Batch::of` hashes both, and the log and replaying keep working.
- **Votes:** the digest words gain a fourth family: for each neuron, a hash of its list in order,
  summed per block. `Components` gains `targets`. The words are computed on the host, which holds
  the array. They are zeros for a model without `connect`, whose ticks never change the section.
- **Catching up:** a replica outside the committed group takes the whole section (one digest block's
  lists are spread over the heap) and checks its words against the committed vote before use.
- **When it is written:** a replica writes the section with the rest of its file, at barriers.

## Limits

- The section stays whole in RAM (the host's copy, which is the one that counts) and on the GPU for
  the run, like the inboxes, in every tier.
- It must be smaller than 4 GiB (the shader addresses bytes with `u32`) and fit the device's binding
  limit: past either, the run stops with an error.
- The `file` tier streams nodes and edges as before. Only this section must fit in memory.

## Amendment (2026-12-13): moves, after `learn` was removed

Since `learn` is gone, a synapse's destination changes in a tick in two ways: its own `synapse`
result (`SynapseResult.destination`), and edits from any neuron (`SynapseChange`, applied at the
barrier in `Edit` order, later ones winning). Its entry must then leave the old target's list
and join the new target's. The bindings 13 to 15 went to the write-back and the edit outbox, so
this section's are 16 (`synapseTarget`, read in `tick`), 17 (`connects`, the connect outbox)
and 18 (`destinations`, written by the entry point of the same name in `create`).

- **A destination change** is `(source, index, by, destination)`: `by` is none for the synapse's
  own result and `(requester, k)` for an edit. Sorted by source, index, then `by` (own result
  first), the last one of a synapse is its destination after the tick: the order rule the edges
  already follow. Only changes to another destination count; an edit that the barrier drops
  (a synapse that doesn't exist) is dropped here too.
- **Everyone learns every change before the barrier.** The shard that holds the synapse knows its
  own result; the shard of the neuron that asked knows the edit. Neither knows the other's, and
  the shards of the old and the new target need both. So each shard sends every destination
  change it knows to every shard, in the same batches as signals and edits, and each shard
  computes the final destinations itself. Nothing waits for a second round, and a vote covers
  the changes through its batch hashes, as it covers edits.
- **At the barrier**, after the signals and edits and before `end_tick`, each shard changes its
  own lists: for each synapse whose final destination differs from the target whose list holds
  it, `remove` from that list; then `append` to the new target's list, if it is in the shard,
  with the synapse's index. The appends of one barrier, moves and connects together, go in
  order of source, then index, with a connect's `NO_INDEX` after its source's synapses. A list
  changed in tick `t` is read from tick `t + 1`, like the edges.
- **Which list holds a synapse**: a shard knows the targets of its own lists, not where another
  shard's synapse used to lead. It finds the entry of `(source, index)` through a map it builds
  from its lists the first time a synapse moves, and keeps with every append and remove.
- **A shard run alone** applies only the changes of its own synapses, as it drops edits of other
  shards' synapses.
- **Votes**: the fourth digest family covers the lists as they are when the tick starts (a vote
  is signed before the barrier). The changes a tick makes are covered by the batch hashes.

## Amendment (2026-12-14): compaction, and lists by chunk on the GPU

Two limits of the first build, lifted at the user's request ("implement all what is left").

### Compaction: holes are taken back by a rule of the lists alone

A move leaves a hole and appends, so a model that keeps moving synapses grew the section without
bound, and every run stopped each time it doubled. Now:

- **The rule.** At a barrier, after the list changes, a file whose holes take more bytes than its
  entries in use (`holes > live`, both in bytes of the heap) compacts its heap:
  - every list is written again, in record order, its entries in list order, one after the other
    from `8 + 8·nodes`;
  - the heads point at the new places, and the free pointer at the end of the last entry;
  - the `located` map is kept: it maps each synapse to the record of its list, not to a byte,
    and a compaction moves no entry to another list.
- **Why a rule of the lists alone.** The holes and the live entries follow from the lists'
  history, the same in every tier, for every budget, for a run in one piece or in many, and for
  every replica of a shard. So a compaction happens at the same tick everywhere, and the bytes
  stay the same everywhere. It never happens at the start or the end of a run, or because a run
  is short of room.
  - The whole network and its parts compact at different ticks, since each file counts its own
    holes. That's fine: they already have the same lists in different bytes, and `spikke digest`
    and the vote's `target_words` hash the lists, not the bytes.
- **What it bounds.**
  - Between two barriers the heap holds less than twice the live entries, plus one barrier's
    appends.
  - A whole network of a model that only moves synapses keeps a constant number of live entries,
    and so does any file whose incoming synapses don't grow in number. Its section, started
    compact (as `create` makes it), stays within the room a run plans: `2·section`. A part of a
    network can gain entries from the moves of other parts' synapses into it (a model that moves
    every synapse to node 0 fills part 0), and then outgrows the room as a model that connects
    does.
  - A model that connects still grows its live entries. Its runs still stop when the lists
    outgrow the room, and the next run plans for them as they are.
- **Writing it.** A compaction changes the whole heap:
  - the file tier writes the whole section and its length, with the tick, as it writes a list
    change, inside the overwrite window;
  - the gpu and ram tiers write it at the end, through `save_targets`;
  - a replica writes it at its barrier.
  The GPU copy is uploaded again whole.
- **Format.** None changes. A compacted section is a valid v8 section, the holes rule ("a hole is
  never reused") holds between compactions, and older v8 files read the same. `VERSION` stays 8.

### Lists by chunk: the GPU holds only the lists of the chunk it runs

The section was kept whole on the GPU, which capped a network at what one binding holds:
`max_storage_buffer_binding_size`, at most 4 GiB less a word. That is
`4 GiB / (8 + EDGES·(2·D + 12))` nodes: about 69M for 3 edges in 3 dimensions with the room to
double, and about 536M for a network with no edges. Networks larger than GPU memory are what
spikke is for, so now:

- **The view.** The GPU's binding 16 holds a *view* of the lists: the section's own layout,
  made only for the records of one chunk.
  - Bytes 0..8 hold the view's length.
  - The head of the chunk's record `j` (the file's record `chunk first + j`) is at `8 + 8j`.
  - The entries follow, compact: each list in record order, in list order, linked within the
    view.
  A model reads it through the same `api.wesl` helpers, and `NeuronContext.firstIncoming` is a
  byte of the view. The shader's `getIncomingHead` takes the record within the chunk.
- **Where views live.**
  - A graph of one chunk (the gpu tier keeps it on the GPU for the run) has one view, the whole
    file's lists compacted. It is uploaded at the start and again after a barrier that changed
    a list.
  - A graph of several chunks is streamed: each chunk's view is built on the host when the chunk
    is uploaded (from the host's section, which stays whole in RAM and is the one that counts),
    and uploaded with the chunk's records.
  - The GPU never writes a view.
- **The plan.** The GPU budget no longer holds the section. It holds the view buffer, sized for
  the largest view of the run's chunks, and as much again for the lists to grow into
  (`SECTION_RESERVE`).
  - The plan takes the list bytes of every record (`ListSizes`: a prefix sum, `u64` per record,
    computed from the section when the run starts). For a chunk size `n` it computes the largest
    view, `8 + 8n + (the list bytes of the n records)`, over the chunks.
  - The largest view, doubled, must fit the GPU budget with the chunks, and the binding cap.
  - The RAM budget still holds the whole section and its room, as before.
  - `create` has no lists to read: its views are empty, and `ListSizes` is all zeros.
- **Out of room.** A barrier can make a chunk's view larger than the view buffer. That stops the
  run like lists that outgrow the section's room: the run finishes the tick, writes the file
  whole and complete, and exits non-zero saying to run again. The view buffer's size follows
  from the chunk size, so where a run stops can depend on its budgets. What it writes doesn't:
  a run in pieces gives the same bytes as a run in one piece, and the next run plans for the
  lists as they are.
  - A replica stops as it does when its section outgrows its room.
- **What it lifts.** Only the GPU limit. The section stays whole in RAM, so a network's lists
  must fit the RAM budget. The 4 GiB limit of `u32` addressing now binds a view, not the
  section.
- **What doesn't change.** The bytes of a file, every tier giving the same bytes, the order
  rule, `target_words`, the batches and the votes. Views exist only on the GPU.

### Note (2026-12-14, after the final review): what a run keeps for the lists

The fixes of the final review changed how the lists are counted and stopped, not the format or
the order rule:

- **Compaction is in place**, on the rule above, so it needs no second copy of the heap and no
  tick's bytes change.
- **The RAM a run keeps** for the lists is `plan::list_reserve` of a `plan::Barrier`:
  - the section as it may grow (`lists_bound`: the section, its room, and the appends of the
    barriers that may pass the room, one for a run of one process and two for a replica, whose
    common stop runs one more), twice on memory the GPU shares;
  - the `located` map (a `u32` a synapse for a whole network, a hash map entry a list entry for
    a part);
  - what a barrier holds for each synapse that moves, each edit that sets a destination and each
    synapse to add;
  - a replica's logged changes of destination.
  It is checked from the header's lengths before a section is read. The chunks get what it
  leaves.
- **Lists that outgrow their room** are a common stop of all the replicas of a run, at the same
  tick, as parts run together already were.
- **A replica bounds the lists another names** by what its run may hold (`spikke sync` by its
  default RAM budget), and ends rather than download more.
- **`create`** builds the section in RAM and plans its chunks in what it leaves (`Barrier::NONE`):
  - a whole network's section is exact and refused past the budget before any GPU work;
  - a part's is checked as it grows;
  - a file whose run would keep more than the budget is created with a warning.
- **A run in place** needs the file's length free on disk and what the section may grow by
  (`plan::section_growth`).
