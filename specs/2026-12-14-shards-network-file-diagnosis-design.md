# Shards of any size, the network file, and a run that diagnoses itself

Design, 14 December 2026. Status: approved on 15 December 2026. The plan that implements it is
`specs/2026-12-15-shards-network-file-diagnosis-plan.md`.

## Why

A network is split into shards so that different machines can each compute a part of it. Today
every shard holds the same number of neurons (the space divided by the shard count), which only
suits machines of equal speed. A fast machine waits for a slow one in every tick, because no
shard starts the next tick before every shard has finished the current one.

Three things follow from that, and this design covers all three:

1. The user chooses how many neurons each shard holds.
2. One YAML file describes the whole network and its run, so a machine is started with that
   file and little else. It replaces the manifest.
3. A run measures itself and says which shard should hold fewer neurons and which could hold
   more, and which machine is slower than the others that compute the same shard.

Terms used below, as the code uses them:

- A **neuron** is a node of the graph. The code says "node", and what the user reads and writes
  says "neuron".
- A **shard** is a run of consecutive neurons of the space, held in one graph file.
- A **replica** is one process that computes one shard in a run of several processes. A shard
  has one replica or several. Several replicas of one shard compute the same ticks and vote on
  the result, and a tick counts when the shard's **quorum** of them agree.
- The **network file** is the new YAML file.

## Goals

- A shard can hold any number of neurons from 1 up, as long as the shards of a network cover
  its space without gaps or overlap, in shard order.
- A network with unequal shards gives the same bytes and the same `spikke digest` as the same
  network in one file, in every tier, run in one process or as replicas.
- One network file, the same on every machine, says everything a machine needs to create its
  shard file and to run or sync its replica. `--shard K` alone is enough when shard `K` has one
  replica.
- The command line without a network file works as it does today: `spikke SPACE EDGES [OUT]`
  with `--shard K/N` (equal shards), `spikke PATH…`, `digest`, `monitor`, `key`, `info`.
- A replica warns when its shard holds the network back, when its shard waits for the others,
  and when it is slower than the other replicas of its own shard. The first two warnings carry
  suggested neuron counts for every shard.

## Non-goals

- Changing the sizes of the shards of a network that exists. A shard's size is fixed when its
  file is created. The user acts on a warning by creating the network again with new sizes.
  A command that re-splits existing files and keeps their state is a possible later project.
- Unequal shards from flags alone. Flags keep the equal split.
- Running all shards in one process from the network file. That stays `spikke a.bin b.bin …`.
- The monitor reading the network file. `--peers` stays as it is.
- New parts of the monitor's page for the diagnosis. The warnings appear in the page's event
  list, which needs no page work.
- Settings in the network file for the diagnosis (window, thresholds). They are constants.
- A diagnosis for shards run together in one process. They take turns on one GPU, so none
  waits for another.

## Anti-goals

These would make the work a failure even if everything above worked.

- The diagnosis changes what a tick computes, when a tick is committed, or what a vote holds.
  It only reads the clock, and a replica never waits because of it.
- A replica believes what another replica says about its own speed.
- Two places say how big a shard is and may silently disagree. The file's header and the
  network file are compared at every start.
- YAML's guessing of types changes a value: a network id `1e5` read as a number, a replica
  named `01` read as `1`.
- A machine's own settings (its file path, its GPU) change the hash that replicas compare, so
  that two machines with different disks could not run together.
- A second file format for the same thing. The manifest's line format goes away entirely.

## Constraints

From `CLAUDE.md` and the code. The builder should read `CLAUDE.md` first; these are the ones
this work touches.

- A change to the file layout bumps `VERSION` in `rust/src/domain/format/layout.rs`, so older
  files are refused.
- `rust/src` is five layers. `domain` is pure: no file, no GPU, no socket. The CLI parser reads
  no files. No command calls another, and what two commands share is in `engine`. No file is
  longer than 300 lines. `rust/tests/structure.rs` holds these rules.
- Nothing in `commands/replica/` trusts an answer from another replica.
- Each tick is judged by the manifest that held for it (`Members`, `Shared::rule`).
- `Shared::tell` and `Shared::note` may not be called while the state's lock is held.
- Every `#[test]` of `rust/tests/cli.rs` has an entry in the site's coverage catalogue, and a
  change to that file is followed by `cd site && npm test && npm run build`, with `docs/`
  committed. `docs/` is the build of `site/` and is never edited by hand, which is why this
  document is in `specs/`.
- The guide in `site/` is the one detailed description of what is built and changes with the
  code it describes.
- The project builds on stable Rust (1.96.1 here). A new dependency must build on it.
- Done means `cargo fmt`, `cargo clippy --release --all-targets -- -D warnings` and
  `cargo test --release` are clean, and for `web/` and `site/` their `check`, `typecheck` and
  `test` scripts.

## Approaches

### Where the sizes of the shards live

| Approach | Trade-off |
| --- | --- |
| **Chosen: each file's header stores its own first neuron; the table of all sizes is in the network file** | A small header change. Replicas already hash and compare the file that describes the run, so the table is agreed on by the existing check. A file alone does not know the other shards' sizes, which only replicas need. |
| The whole table in every graph file | Files describe the whole split by themselves. It needs a section of variable length in every file, the same table is stored once per shard, and the copies still have to be compared. |
| Weights in the header from which every file derives every range | Keeps a formula, but the header has no room for a value per shard without a limit on the shard count. |

### How the YAML is read

| Approach | Trade-off |
| --- | --- |
| **Chosen: a YAML parser that gives every scalar as the text written and the line it is on, with our own checks on top** | The key decides what a value is, so `1e5` stays an id and `01` stays a name. Errors name the line, as the manifest's do today. More code of our own than typed deserialization. |
| Typed deserialization (serde and a YAML crate) | Least code. The crate decides types before we see the text, error messages are generic, and the best-known crate (`serde_yaml`) is archived. |
| A parser of our own for a subset of YAML | No dependency. It would not be YAML: a user who writes a valid file another way gets an error. |

### How a replica learns how fast the others are

| Approach | Trade-off |
| --- | --- |
| **Chosen: it times its own tick and notes when each other replica's signed vote reaches it** | No new message and nothing believed: a vote is signed, and when it arrived is this replica's own observation. The times include the delay of the link, so the suggested sizes are an estimate. |
| Every replica reports its own times in `/replica/status` | Exact numbers. They are unsigned claims, and they need polling that the run does not do today. |
| The time goes into the signed vote | Exact and signed. It changes the vote's bytes for something that is not a result, and votes of one shard would no longer be equal bytes. |

The user left these three choices to the builder of this design. The user decided what is
listed under "Who decided what" at the end.

## Design

### 1. Shards of any size

**The file, format v9.** The header stays 360 bytes. It has two unused `u32` slots today, at
bytes 68 and 92. The channel count moves from byte 88 to the slot at 68, and the new field, the
index in the space of the file's first neuron, is a `u64` at bytes 88 to 96. Everything else
stays where it is, including the shard index and the shard count. `VERSION` becomes 9, so v8
files are refused. (An earlier draft of this design grew the header to 368 bytes. Keeping 360
leaves every offset after the header, and everything that repeats them, as it is.)

A header is refused when:

- the first neuron plus the neuron count passes the end of the space;
- the shard count is 1 and the file is not the whole space;
- the index is 0 and the first neuron is not 0, or the index is the last and the file does not
  end where the space ends;
- the shards before it or after it could not each hold a neuron (the first neuron is below the
  index, or fewer neurons follow the file than shards do).

The check that the neuron count equals the equal split is removed.

**In the code.** `Shape` already carries `first_node` and `nodes`, and almost everything goes
by them: routing between parts (`engine/barrier/route.rs`), the incoming lists, the edits, the
digest, the recorder, the monitor's answers and the page's stitching (`web/src/domain/network`).
What assumes the equal split, and changes:

- `Shape::try_new_shard` computes the range from `Shard::nodes`. A `Shape` is made from an
  explicit range instead. `Shard::nodes` stays as the rule of the equal split, used by
  `--shard K/N` and by a network file that gives no sizes.
- `Header::decode` (`domain/format/header.rs`), as above.
- `batch::shard_ranges` (`commands/replica/batch/encode.rs`) derives every shard's range from
  the replica's own header. It goes away. A replica takes the ranges from the network file
  (`ReplicaRun::ranges` in `main_thread/loaded.rs`, and `sync.rs`).
- `graph_file::check_parts` (`engine/graph_file/parts.rs`) compares shard counts. It also
  checks that the parts, in shard order, start at neuron 0, each start where the one before
  ends, and end where the space ends. The error names the two files and their ranges.
- `replica::options::check_shard` compares the file's shard with the manifest's. It also
  refuses a file whose range is not the one the network file gives its shard, and says both
  ranges.

A file's neuron count must fit in a `u32` today (`chunk_processor/construct.rs`). That bound
stays and nothing new is added.

**Creating with flags** is unchanged: `--shard K/N` is the equal split, and the network id is
random or `--network ID`.

### 2. The network file

One YAML file, the same on every machine of a run.

```yaml
network: 5f3a9c0e11d2b7a4    # optional: the network's id, up to 16 hex digits
space: 64x64x16              # as SPACE on the command line
edges: 3                     # as EDGES
model: lif.wesl              # optional: the model; default the built-in one
setup: [kinds.wesl]          # optional: one set-up file or a list, applied in order

shards:                      # optional: a count, or a list; default 1
  - neurons: 40000
    quorum: 2                # optional: this shard's quorum
  - neurons: 20000
  - {}                       # no number: takes what is left

quorum: 1                    # optional: for every shard that sets none; default 1
checkpoint: 100              # optional: default 0, write only when the run ends
retries: 2                   # optional: default 0, at most 8
log: 4                       # optional: default 4, at most 1 048 576
from: 70                     # only in a `.next` file: the tick it holds from

replicas:                    # optional for create, required for run and sync
  - name: 0a
    shard: 0
    address: 10.0.0.1:7701
    key: MCowBQYDK2VwAyEA…   # its public key, as `spikke key show` prints it
    # This machine's own settings, all optional:
    file: /data/p0.bin
    identity: keys/0a.key
    listen: 0.0.0.0:7701
    adapter: nvidia
    ram-budget: 48G
    gpu-budget: 8G
```

**Reading it.**

- Every scalar is taken as the text written. The key decides what it is. `network: 1e5`,
  `network: 0010` and `network: "5f3a"` are hex ids, and `name: 01` is the name `01`.
- A key the file format does not know is refused, with its line. So is a key given twice.
- Anchors, aliases, tags and more than one document in the file are refused.
- Every error names the line, as the manifest's errors do today.
- `ram-budget` and `gpu-budget` take a SIZE as the flags do.

**The shards.**

- `shards: 3` is three shards of equal size, by today's rule (`Shard::nodes`).
- A list has one entry per shard, in shard order. `neurons` is the shard's size.
- If every entry gives `neurons`, they must add up to the space exactly. The error says the sum
  and the space's count.
- Entries without `neurons` share what the others leave, split equally among them in their
  order by the same rule as the equal split. A list of entries that are all empty is therefore
  the same as a count.
- No shard is empty. A shard's quorum can't be more than the replicas it has.
- A shard's own quorum needs the list form: `shards: [{quorum: 2}, {}, {}]` is three equal
  shards, the first with a quorum of 2.

**The run's settings and replicas** are those of today's manifest with the same rules: every
shard has at least one replica when any replica is listed, a quorum can't ask for more replicas
than its shard has, and no two replicas share a name, an address or a key. A replica's `shard`
must be below the shard count, which `shards` now gives.

**The network id.** When `network` is left out, the id follows from the file: the first eight
bytes of the SHA-256 of a labelled text of the space's sizes, the edges per neuron and every
shard's neuron count. Machines that create their shards from the same file therefore make parts
of one network without passing an id around. Two networks of the same shape that must be told
apart each get a `network` line. Written or derived, it is the id `create` puts in the headers,
the id votes are signed for, and the id a replica's file must have.

**What replicas compare.** A hash takes the place of today's `Manifest::hash`, with a new label.
It covers the id, the space, the edges per neuron, every shard's neuron count and quorum,
`checkpoint`, `retries`, `log`, `from`, and each replica's name, shard, address and key. It
does not cover `model` and `setup` (they are paths, and the header of every file holds the
hashes of their contents), nor a replica's own settings (`file`, `identity`, `listen`,
`adapter`, `ram-budget`, `gpu-budget`). The same file with other paths on another machine is
the same run.

**Paths** in the file (`model`, `setup`, `file`, `identity`) are relative to the folder the
network file is in.

**Commands.**

```
spikke create NETWORK [OUT] [--shard K | --replica NAME]
              [--adapter NAME] [--ram-budget SIZE] [--gpu-budget SIZE]
spikke run NETWORK [FILE] [--shard K | --replica NAME] [--identity FILE]
           [--listen ADDRESS] [--ticks NUMBER]
           [--adapter NAME] [--ram-budget SIZE] [--gpu-budget SIZE] [--allow-low-disk]
           [--input FILE] [--record FILE] [--record-outputs FILE] [--record-nodes FIRST..END]
spikke sync NETWORK [FILE] [--shard K | --replica NAME] [--identity FILE]
```

- `create` makes the file of one shard as the model and the set-up files of the network file
  make it. Without `--shard` and `--replica` it makes the file of every shard, one after the
  other, each under its default name and with no replica's settings, and refuses `OUT` when
  there is more than one. It refuses a file that exists, and checks that for every file before
  it creates any. It needs no `replicas` in the file.
- `run` runs this machine's replica, as `spikke PATH --manifest FILE --identity FILE` does
  today. `sync` is today's `spikke sync PATH --manifest …`. The model is the file's `model`,
  where today a run of a file made with a model of the user's is given `--model` again. `setup`
  only matters to `create` and is ignored by `run` and `sync`.
- `--shard` takes a bare index beside a network file, since the file knows the count.
- `--model`, `--setup`, `--network` and the `K/N` form of `--shard` are refused beside a
  network file: the file says those.
- `--manifest` is removed. Giving it is an error that names `spikke run NETWORK`.

**Which replica this machine is**, for `run` and `sync`, and for `create` to find a replica's
settings:

1. `--identity FILE`: the replica whose `key` is that file's public key, as today.
2. Else `--replica NAME`: that replica.
3. Else `--shard K`: the only replica of shard `K`. When the shard has several, `run` and
   `sync` give an error that lists their names and asks for `--replica` or `--identity`.
   `create` then makes the shard's file under its default name with no replica's settings, as
   it does when the file lists no replica of the shard.
4. Else, for `run` and `sync`: an error that asks for one of the three.

What is given more than once must agree. The key file comes from `--identity` or from the
replica's `identity`, and its public key must be the replica's `key`.

**A machine's own settings.** A flag given beside the network file wins over the replica's
setting of the same name (`--adapter` over `adapter`, and so on).

**The shard file** is `FILE` or `OUT` when given, else the replica's `file`, else the default
name: the network file's name without its extension, then `.KofN.bin` (or `.bin` for one
shard), in the network file's folder. `create` and `run` use the same default, so a network
file with no `file` lines works from one folder. For a `.next` file the name is that of the
file it follows: `net.yaml` and `net.yaml.next` both give `net.1of3.bin`.

**Going on with other replicas.** `<manifest>.next` becomes `<network file>.next`, with the
same meaning and the `from` key. Today a next manifest must name the same network and the same
number of shards (`can_follow` in `main_thread/manifests.rs`, `previous_manifest` in
`options.rs`). It must now also give the same space, edges and neuron count of every shard. It
may change the replicas, the quorums, `checkpoint`, `retries` and `log`, as today. A replica
that only the next file lists is started with `spikke run NETWORK.next`, as it is started with
`--manifest FILE.next` today.

**In the code.** The parsed file is a value of `domain` (text in, value out). `Manifest` stays
the object the protocol uses and gains what the network is (space, edges, the range of every
shard). The line parser in `domain/manifest/parse.rs` is replaced, not kept beside the new one.
Reading the file from disk and resolving its paths is shared by `create` and the replica
commands, so it belongs in `engine`.

### 3. A run that diagnoses itself

Only in a run of replicas. Each replica judges itself from its own clock.

**What a replica measures.** For each tick it computed in step with the run, it notes, from the
moment it began computing the tick:

- when it cast its own vote;
- when the vote of each other replica for the committed result first reached it, for the
  replicas of every shard, its own included;
- when the tick of each shard was first committed here, its own shard included;
- how long it then waited: from its own vote until every shard's tick was committed, and which
  shard was committed last.

A tick is in step when the replica began it right after it finished the barrier of the tick
before in this run, as its first attempt, and finished it. The first tick of a run, a tick
replayed from the log, a tick computed again, and a tick dropped for a result taken from the
group are not in step. The test hook `SPIKKE_TEST_REPLICA_DELAY_MS` counts as computing.

The replica keeps the last 100 ticks that were in step. The typical value of a measure is its
median over those ticks, so that a checkpoint or one slow tick does not count.

**What it reports**, once it has 100 such ticks:

| Finding | When |
| --- | --- |
| **Its shard holds the network back** | There are two shards or more, and its shard's typical time to be committed is more than a quarter above the average of the other shards' typical times. |
| **Its shard waits for the others** | Its typical wait is more than a third of the typical time until every shard is committed, and in more than half of the ticks the shard committed last was another one. |
| **It is slower than the other replicas of its shard** | Its shard has two replicas or more, and its typical time to vote is more than a quarter above the average of the others' typical times as it saw their votes arrive. Also when, in more than half of the last 100 ticks of the run, its shard's tick was committed before its own vote or without it. |

The first two carry **suggested sizes** for every shard. A shard's speed is its neuron count
divided by its typical time to be committed. The suggested count is the space's neuron count
shared out in proportion to the speeds, in whole neurons that add up to the space, at least one
each. It is an estimate: the times include the delay of the link, and a tick's time is not
exactly in proportion to its neurons.

When the first finding holds on a replica whose shard has several replicas, the warning also
gives that replica's own time, so the reader sees whether the shard or one machine is slow.

```
WARNING: shard 1 holds the network back: its ticks take 212 ms, the other shards'
95 ms on average (last 100 ticks). It should hold fewer neurons. Sizes that would
even the ticks: shard 0 31400, shard 1 9300, shard 2 24836 (now 20000, 20000, 25536).

WARNING: shard 2 waited for the other shards 61% of the time (last 100 ticks): it
could hold more neurons. Sizes that would even the ticks: …

WARNING: replica 1b is slower than the other replicas of shard 1: its ticks take
212 ms, theirs 90 ms on average (last 100 ticks), and 64 of them were committed
without it. This machine is slow for the shard: the shard's size is not the cause.
```

**When it says so.** A finding is told when it first holds. It is told again when the number it
leads with differs by more than a tenth from what was last told: the suggested size of the
replica's own shard for the first two, the ratio of the two times for the third. What holds
when the run ends is repeated after the closing summary. A finding that stops holding is not
announced.

**Where it shows.** Through `Shared::tell` with `events::Kind::Warning`: on the replica's
standard error and in its events, which the monitor's page already lists.

**In the code.** The window, the medians, the three findings, the suggested sizes and the texts
are pure and belong in `domain`, taking times as numbers. `commands/replica/` records the
moments: when a vote is first held (`Shared::take_votes`, and the replica's own in `cast`),
when a tick of a shard is first committed here, and the sample of a tick at the end of its
barrier.

## What changes outside `rust/src`

- **`rust/tests/cli.rs`.** `TestRun` writes a network file with `file` and `identity` for each
  replica and starts replicas with `run`. Existing replica tests keep what they assert. New
  tests, each with a catalogue entry:
  - a network in unequal shards created from a network file gives the bytes and the digest of
    the whole network, run together in one process and run as replicas, in the tiers the
    existing tests of parts use;
  - `create` without `--shard` makes every file, and `--shard K` alone finds the file, the key
    and the settings;
  - refusals: sizes that don't add up, a shard file whose range is not the network file's,
    parts of two different splits named together, a v8 file;
  - the diagnosis: with one shard's replica delayed, that replica says its shard holds the
    network back and another says its shard waits, with sizes that add up to the space; with
    one replica of a group delayed, it says it is slower than the others of its shard.
- **A test hook** that shortens the window of 100 ticks, listed with the others in `CLAUDE.md`.
- **`web/`.** The mock data gets a network in unequal shards, and the tests of
  `domain/network` cover it. The header's length does not change, so the page's offsets stay. No request path and no shape of an answer changes: the monitor
  and a run already answer with `shard`, `shardCount`, `firstNode` and `nodeCount`.
- **`site/`.** The guide's sections on the file, the shards, the replicas and running them, and
  its reference, describe v9, the network file in place of the manifest, the new commands and
  the diagnosis. `src/model/space.ts` and `header.ts` follow the format. The labs that show a
  header or a manifest follow. The coverage catalogue gets every new and renamed test. Then
  `docs/` is built.
- **`rust/src/app/usage.rs`, the READMEs and `CLAUDE.md`** describe the new commands, the
  network file and format v9, and no longer mention `--manifest`.

## Order of work

Each step leaves formatting, lints and every test clean.

1. Format v9 and explicit ranges: the header, `Shape` and `check_parts`. Nothing the user types
   can make unequal shards yet, so this step is tested inside the crate, and replicas keep the
   equal ranges until the next step.
2. The network file: the parser and its checks, the id and the hash, `create`, `run` and
   `sync`, replicas taking every shard's range from it, the removal of `--manifest` and the
   line parser, and the tests moved to it.
3. The diagnosis.

The guide, the coverage catalogue and `docs/` change in the step that changes what they
describe.

## Left to the builder

- Which YAML crate. It must be maintained, build on stable Rust 1.96, and give scalars as
  written with their lines. Parsers that work at the level of events do; `yaml-rust2` and
  `saphyr-parser` are candidates. Check their state on crates.io when building.
- The names of the new modules, types and functions, and how the files are split within the
  300 lines.
- The exact layout of the labelled texts that the network id and the hash are made from, and
  the new labels.
- The exact wording of errors and warnings. The examples above show what each must say.
- How the moment a shard's tick is committed is noticed (when a vote is taken in, or by the
  thread that waits for it), as long as it is within a few milliseconds.
- Whether the flags pass reads `--shard` as text and each command parses the form it takes, or
  another way of having both forms.
- The name of the test hook for the window.

## Who decided what

The user decided:

- Each shard's neuron count is set by the user.
- A YAML file describes the whole network, a machine needs little more than its shard index,
  and flags stay for the basic case.
- The YAML replaces the manifest.
- The run warns a shard that is slower than the network to shrink and a shard that waits to
  grow, and also a replica that is slower than another replica of its shard.
- The warnings are advice only. Nothing moves neurons in a network that exists.

Everything else here is the designer's proposal and is open to correction. The ones most worth
a look:

- The schema and the key names of the network file, and that a machine's own settings may be
  in it without affecting the hash.
- The words `create` and `run`, the flag `--replica NAME`, and the order in which a machine
  finds its replica.
- `create` without `--shard` makes the file of every shard.
- The network id that follows from the space, the edges and the shard sizes when none is
  written.
- Shards without `neurons` share what is left.
- The header's new field taking the place of the channel count, which moves to an unused slot.
- The window of 100 ticks, the thresholds (a quarter, a third, a half), the median, and when a
  warning repeats.
- Each replica reports on itself only.
- No new part of the monitor's page: the warnings show in its event list.
