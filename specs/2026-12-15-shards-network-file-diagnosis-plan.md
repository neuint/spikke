# Shards of Any Size, the Network File and Self-Diagnosis: Implementation Plan

> **For agentic workers:** REQUIRED SUB-SKILL: Use superpowers:subagent-driven-development (recommended) or superpowers:executing-plans to implement this plan task-by-task. Steps use checkbox (`- [ ]`) syntax for tracking.

**Goal:** Let the user give every shard its own neuron count, describe a network and its run in
one YAML file that replaces the manifest, and have a run of replicas say which shard or machine
is too slow or idle.

**Architecture:** The graph file's header stores its own first neuron (format v9), so a file no
longer derives its range from the equal split. `domain/manifest` reads the YAML network file
into the `Manifest` the replica protocol already uses, which now also carries the space, the
edges and every shard's range; `engine/network_file` reads it from disk and resolves a
machine's own settings; three command words (`create`, `run`, `sync`) take it. The diagnosis is
pure code in `domain/balance`, fed by moments `commands/replica` records from its own clock.

**Tech Stack:** Rust 1.96 (stable), `saphyr-parser` 0.4 for YAML events, the existing `wgpu`,
`rustls` and `aws-lc-rs` stack; React/TypeScript with Rsbuild and vitest in `site/` and `web/`.

**Spec:** `specs/2026-12-14-shards-network-file-diagnosis-design.md`. Read it and `CLAUDE.md`
before any task.

## Global Constraints

- Work on a branch (`feat/network-file`), never on `main`. Commit subjects are
  `<type>: <message>` as `CLAUDE.md` says: imperative, lower case, at most 72 characters, `!`
  and a `BREAKING CHANGE:` line for a breaking change. End every commit message with the
  attribution line your session's instructions give.
- Run every `cargo` command from `rust/`. A task is done when `cargo fmt`,
  `cargo clippy --release --all-targets -- -D warnings` and `cargo test --release` are clean.
  The tests need a GPU adapter.
- After any change to `rust/tests/cli.rs`: give every new or renamed `#[test]` an entry in
  `site/src/pages/Coverage/catalogue.ts`, run `cd site && npm test && npm run build`, and
  commit `docs/` with the change. Never edit `docs/` by hand.
- After any change in `site/`: `npm run check`, `npm run typecheck`, `npm test`, then
  `npm run build`. After any change in `web/`: `npm run check`, `npm run typecheck`,
  `npm test`.
- `rust/src` layers: `app`, `commands`, `engine`, `domain`, `platform`; a file names only its
  own layer and those after it. `domain` opens no file. No file is longer than 300 lines,
  tests included. A folder's `mod.rs` is text, `mod` lines and `pub use` lines only, and names
  every module with what it is for. `rust/tests/structure.rs` fails otherwise.
- The build has no warnings. Code that a later task is the first to use carries, as the first
  line of its file, `#![cfg_attr(not(test), expect(dead_code, reason = "used from Task N"))]`,
  and the task that uses it removes that line.
- The header stays 360 bytes. Format version 9. Network id: up to 16 hex digits.
- Limits copied from the spec: `retries` 0 to 8, `log` 1 to 1 048 576 (default 4), `quorum`
  from 1 (default 1), `checkpoint` default 0, `from` from 1 and only in a `.next` file.
- Diagnosis constants: window 100 ticks, "more than a quarter above" (×5/4), "more than a
  third", "more than half", repeat when the leading number differs by more than a tenth.
- Nothing in `commands/replica/` trusts an answer. `Shared::tell` and `Shared::note` are never
  called while the state's lock is held. The diagnosis never changes what a tick computes,
  when it commits or what a vote holds.
- No `unsafe`, no glob imports outside a leaf's tests, paths start at `crate::`.
- On this Mac a multi-process test can hang at GPU start-up (a Metal shader cache hang, rare):
  run the test again before suspecting the change. Stop only processes you started.

## Review Focus

Inputs the spec implies and a person will meet. Each is pinned by a test in the task named.

1. A network file saved by another editor: CRLF line endings, a tab-indented line, an empty
   file. It reads the same or is refused with its line, and never panics. (Task 3)
2. `spikke run` started from another folder than the network file's. Paths in the file still
   resolve against the file's folder. (Task 7)
3. `spikke run` before `spikke create`: the shard file is not there. The error names the file
   and the `spikke create` command that makes it. (Task 7)
4. Ticks too fast to measure, or a run with one shard and one replica. The diagnosis reports
   nothing and divides by nothing. (Task 9)
5. Sizes no space can hold: `neurons: 0`, a 30-digit number, a sum past 2^64. Refused with the
   line, without overflow. (Tasks 4 and 5)

---

## Part 1: Shards of any size

### Task 1: Format v9, the header keeps the file's first neuron

**Files:**
- Modify: `rust/src/domain/format/layout.rs`, `shard.rs`, `shape.rs`, `header.rs`,
  `format_error.rs`, `mod.rs` (the header table and the paragraph on shards)
- Test: `rust/src/domain/format/shard.rs` (inline), `header/tests.rs`,
  `header/refusal_tests.rs`
- Modify: `rust/tests/cli.rs` (it reads the channel count at bytes 88..92, line 207; find
  every other raw header offset with `grep -n "\[[0-9]*\.\.[0-9]*\]" tests/cli.rs`)
- Modify: `site/src/model/header.ts`, `site/src/model/model.test.ts`,
  `site/src/pages/Guide/sections/Data.tsx` (sections `file` and `shards`), `CLAUDE.md`

**Interfaces:**
- Produces:
  - `layout`: `VERSION = 9`, `CHANNELS_OFFSET = 68`, `FIRST_NODE_OFFSET: usize = 88`.
  - `Shard::fits(&self, nodes: &Range<u64>, total: u64) -> bool`
  - `Shape::try_new_part(dimensions: Dimensions, edges_per_node: u64, shard: Shard, nodes: Range<u64>, network: u64) -> error::Result<Shape>`
  - `Shape::try_new_shard` keeps its signature and calls `try_new_part` with
    `shard.nodes(total)`.
  - `FormatError::BadRange { first: u64, nodes: u64 }`

- [ ] **Step 1: Write the failing tests**

In `shard.rs`:

```rust
#[test]
fn a_shard_fits_any_range_that_leaves_room_for_the_others() {
    let shard = |k: u32| Shard::try_new(k, 3).unwrap();
    assert!(shard(0).fits(&(0..900), 1001));
    assert!(shard(1).fits(&(900..1000), 1001));
    assert!(shard(2).fits(&(1000..1001), 1001));
    assert!(!shard(0).fits(&(1..900), 1001), "the first shard starts the space");
    assert!(!shard(2).fits(&(900..1000), 1001), "the last shard ends the space");
    assert!(!shard(1).fits(&(900..900), 1001), "empty");
    assert!(!shard(1).fits(&(0..10), 1001), "shard 0 needs a node before it");
    assert!(!shard(1).fits(&(5..1001), 1001), "shard 2 needs a node after it");
    assert!(!shard(1).fits(&(5..1002), 1001), "past the space");
    assert!(Shard::WHOLE.fits(&(0..1001), 1001));
    assert!(!Shard::WHOLE.fits(&(0..1000), 1001));
}
```

In `header/tests.rs` (use the helpers already there):

```rust
#[test]
fn a_header_keeps_the_first_node_of_an_uneven_shard() {
    let shard = Shard::try_new(1, 3).unwrap();
    let shape = Shape::try_new_part(testing::space(), 3, shard, 900..1000, 7).unwrap();
    assert_eq!((shape.first_node, shape.nodes), (900, 100));
    let header = Header { shape, status: Status::Complete, tick: 0, targets: heads_bytes(100) };
    let bytes = header.encode();
    assert_eq!(bytes[88..96], 900u64.to_le_bytes(), "first node");
    assert_eq!(bytes[68..72], 1u32.to_le_bytes(), "channels");
    assert_eq!(bytes[8..12], 9u32.to_le_bytes(), "version");
    assert_eq!(Header::decode(&bytes, header.file_len()), Ok(header));
}
```

In `header/refusal_tests.rs`: from that header's bytes, `bytes[88..96] = 0` decodes to
`Err(FormatError::BadRange { first: 0, nodes: 100 })`, and `bytes[8..12] = 8` to
`Err(FormatError::UnknownVersion(8))`. Remove the test that expects a node count other than
the equal split to be refused.

- [ ] **Step 2: Run them and see them fail**

Run: `cargo test --release format::` Expected: compile errors for `fits`, `try_new_part`,
`BadRange`.

- [ ] **Step 3: Implement**

`Shard::fits` is true when all of these hold: `nodes.start < nodes.end`, `nodes.end <= total`,
`nodes.start >= index`, `total - nodes.end >= count - 1 - index`,
`(index == 0) == (nodes.start == 0)`, `(index == count - 1) == (nodes.end == total)`.
`Shape::try_new_part` refuses a range that does not fit, saying the shard, the range and the
space's count, and otherwise does what `try_new_shard` does today with that range.
`Header::encode` writes `first_node` at `FIRST_NODE_OFFSET`. `Header::decode_any_status` reads
it, returns `BadRange` when `first + nodes` overflows or the shard does not fit the range, and
no longer compares the node count with `shard.nodes(total)`. Update the table in `mod.rs`: row
`68..72` is the channels, row `88..96` the first node of this file, and rows `88..92` and
`92..96` go.

- [ ] **Step 4: Follow the format outside `domain/format`**

`rust/tests/cli.rs`: channels are read at `68..72`. `site/src/model/header.ts`: in
`HEADER_FIELDS` the entry at 68..72 becomes `channels`, the entries at 88..92 and 92..96 become
one `first neuron` entry (88..96, "A u64: the index in the space of this file's first neuron.
Shards follow each other in order, and each says where it starts."), the version text says 9,
and the node count's text no longer says it must equal what the shard fields imply;
`encodeHeader` writes the channels at 68 and the first neuron at 88. Add to `model.test.ts`:
the header of shard 1 of 3 of a 1001-neuron space has 333 as a little-endian u64 at 88..96.
`Data.tsx`: the file is format 9, and a shard's range is whatever its header says, with the
equal split as what `--shard K/N` makes. `CLAUDE.md`: "format v9", and the header list names
the shard and the file's first neuron.

- [ ] **Step 5: Refuse an older file end to end.** In `cli.rs`, with a catalogue entry,
`a_file_of_an_older_format_is_refused`: a file created by the binary with its version word
(bytes 8..12) set to 8 is refused by a run, by `digest` and by `monitor`'s file list is not
needed: a run and `digest` are enough. The error names version 8, and the file's bytes are
unchanged.

- [ ] **Step 6: Verify**

Run: `cargo fmt && cargo clippy --release --all-targets -- -D warnings && cargo test --release`
then `cd ../site && npm run check && npm run typecheck && npm test && npm run build`.
Expected: all clean.

- [ ] **Step 7: Commit**

```bash
git add rust site docs CLAUDE.md
git commit -m "feat!: keep a file's first neuron in its header (format v9)" \
  -m "BREAKING CHANGE: graph files of format v8 are refused."
```

### Task 2: The parts of a network must follow each other

**Files:**
- Modify: `rust/src/domain/format/shard.rs`, `rust/src/domain/format/mod.rs` (re-export)
- Modify: `rust/src/engine/graph_file/parts.rs`

**Interfaces:**
- Consumes: `Shape::first_node`, `Shape::nodes` (Task 1).
- Produces: `pub fn tiling_break(parts: &[Range<u64>], total: u64) -> Option<usize>` in
  `domain::format`: `None` when `parts`, in shard order, start at 0, each start where the one
  before ends, and end at `total`; else the index of the first part that does not start where
  it should, or `parts.len()` when only the end is wrong.

- [ ] **Step 1: Write the failing test** (in `shard.rs`)

```rust
#[test]
fn parts_tile_the_space_or_say_where_they_break() {
    assert_eq!(tiling_break(&[0..900, 900..1000, 1000..1001], 1001), None);
    assert_eq!(tiling_break(&[1..900, 900..1001], 1001), Some(0));
    assert_eq!(tiling_break(&[0..333, 900..1001], 1001), Some(1), "a gap");
    assert_eq!(tiling_break(&[0..500, 400..1001], 1001), Some(1), "an overlap");
    assert_eq!(tiling_break(&[0..500, 500..1000], 1001), Some(2), "short of the end");
}
```

- [ ] **Step 2: Run it and see it fail.** `cargo test --release tiling` fails to compile.

- [ ] **Step 3: Implement `tiling_break`, and use it in `check_parts`** after its existing
checks. The error names the two files on either side of the break with the neurons each holds
(`a.bin holds neurons 0..333 and b.bin starts at neuron 900`), or the first or last file alone,
and says the parts of a network follow each other without gaps or overlap.

- [ ] **Step 4: Verify.** The three cargo commands are clean. The end-to-end test of this
refusal comes with Task 6, the first task that can make unequal files.

- [ ] **Step 5: Commit**

```bash
git add rust
git commit -m "feat: check that the parts of a network follow each other"
```

---

## Part 2: The network file

### Task 3: The YAML tree

**Files:**
- Modify: `rust/Cargo.toml` (add `saphyr-parser = "0.4"`, with a comment line like its
  neighbours: reads the network file as YAML events, so scalars stay the text written)
- Create: `rust/src/domain/manifest/yaml.rs`, `rust/src/domain/manifest/yaml/tests.rs`
- Modify: `rust/src/domain/manifest/mod.rs` (module line and its text)

**Interfaces:**
- Produces, all `pub(super)`:

```rust
/// A value of a YAML file and the line it starts on, counted from 1.
pub(super) struct Node { pub(super) line: usize, pub(super) value: Value }
pub(super) enum Value {
    /// A scalar as the text written: quotes removed, nothing guessed from it.
    Text(String),
    List(Vec<Node>),
    /// The keys in the order written, each once.
    Map(Vec<Entry>),
}
pub(super) struct Entry { pub(super) key: String, pub(super) line: usize, pub(super) value: Node }
/// Reads the one document of `text`. An empty file is an empty map.
pub(super) fn parse(text: &str) -> error::Result<Node>
```

`Node`, `Value` and `Entry` derive `Clone, Debug, PartialEq, Eq`. The file starts with the
`cfg_attr` line of the Global Constraints, "used from Task 5".

- [ ] **Step 1: Write the failing tests** in `yaml/tests.rs`

```rust
fn text_of<'a>(node: &'a Node, key: &str) -> &'a str  // the scalar under `key` of a map

#[test]
fn scalars_are_the_text_written() {
    let node = parse("network: 1e5\nname: 01\nid: \"5f3a\"\naddress: 10.0.0.1:7701\nn: 0x1F\nnone:\n").unwrap();
    for (key, text) in [("network", "1e5"), ("name", "01"), ("id", "5f3a"),
                        ("address", "10.0.0.1:7701"), ("n", "0x1F"), ("none", "")] {
        assert_eq!(text_of(&node, key), text);
    }
}

#[test]
fn lists_maps_and_their_lines() {
    let node = parse("# a comment\nshards:\n  - neurons: 5\n  - {}\nsetup: [a.wesl, b.wesl]\n").unwrap();
    // `shards` is on line 2 and is a list of two maps, on lines 3 and 4, the second empty;
    // `neurons` is on line 3 with the text "5"; `setup` is on line 5, a list of two texts.
}

#[test]
fn what_a_network_file_does_not_use_is_refused_with_its_line() {
    for (text, line, says) in [
        ("a: &x 1\nb: *x\n", "line 1", "anchor"),
        ("a: !!int 1\n", "line 1", "tag"),
        ("a: 1\n---\nb: 2\n", "line 3", "one YAML document"),
        ("a: 1\nb: 2\na: 3\n", "line 3", "given twice"),
        ("a: [1\n", "line", ""),
        ("? [x]\n: 1\n", "line 1", "key"),
    ] { /* the error contains `line` and `says` */ }
}

#[test]
fn files_from_other_editors_read_the_same() {
    let unix = parse("space: 4x4\nedges: 2\n").unwrap();
    // CRLF gives the same values and the same lines.
    assert_eq!(parse("space: 4x4\r\nedges: 2\r\n").unwrap(), unix);
    // An empty file, and one of comments only, are an empty map.
    assert_eq!(parse("").unwrap().value, Value::Map(Vec::new()));
    assert_eq!(parse("# nothing\n").unwrap().value, Value::Map(Vec::new()));
    // A tab can't indent YAML: an error with its line, not a panic.
    assert!(parse("shards:\n\t- neurons: 5\n").unwrap_err().to_string().contains("line 2"));
}
```

- [ ] **Step 2: Run them and see them fail.** `cargo test --release manifest::yaml`.

- [ ] **Step 3: Implement `parse`** over `saphyr-parser`'s events (read its docs with
`cargo doc -p saphyr-parser --open`): build the tree from scalar, sequence and mapping events,
taking each event's line from its span. Refuse an anchor or an alias, a tag, a second document,
a key that is not a scalar and a key given twice (the message names the first line too). A
parser error becomes `line N: <its message>`.

- [ ] **Step 4: Verify.** The three cargo commands are clean, `structure.rs` included.

- [ ] **Step 5: Commit**

```bash
git add rust
git commit -m "feat: read yaml as text values with their lines"
```

### Task 4: Shard sizes and the network id that follows from them

**Files:**
- Create: `rust/src/domain/manifest/shards.rs` (tests inline)
- Modify: `rust/src/domain/manifest/mod.rs`

**Interfaces:**
- Produces, `pub(super)`, in a file that starts with the `cfg_attr` line, "used from Task 5":

```rust
/// The node range of every shard of a space of `total` nodes, in shard order. `sizes[k]` is the
/// node count of shard `k`, or `None` for a shard that takes its share of what the others leave.
pub(super) fn ranges(total: u64, sizes: &[Option<u64>]) -> error::Result<Vec<Range<u64>>>
/// The id of a network whose file names none.
pub(super) fn derived_network(dimensions: Dimensions, edges_per_node: u64, ranges: &[Range<u64>]) -> u64
```

- [ ] **Step 1: Write the failing tests**

```rust
#[test]
fn sizes_give_ranges_and_the_rest_is_shared_equally() {
    assert_eq!(ranges(1001, &[None, None, None]).unwrap(), [0..333, 333..667, 667..1001]);
    assert_eq!(ranges(1001, &[Some(900), Some(100), Some(1)]).unwrap(), [0..900, 900..1000, 1000..1001]);
    assert_eq!(ranges(1001, &[Some(900), None, None]).unwrap(), [0..900, 900..950, 950..1001]);
    assert_eq!(ranges(1001, &[None, Some(1), None]).unwrap(), [0..500, 500..501, 501..1001]);
    assert_eq!(ranges(u64::MAX, &[None; 3]).unwrap().last().unwrap().end, u64::MAX);
}

#[test]
fn sizes_no_space_can_hold_are_refused() {
    for (sizes, says) in [
        (vec![Some(500), Some(500)], "1000"),          // and "1001": the sum and the space
        (vec![Some(1001), Some(1)], "1002"),
        (vec![Some(0), None], "at least 1"),
        (vec![Some(1000), None, None], "at least 1"),  // one neuron left for two shards
        (vec![Some(u64::MAX), Some(2)], ""),            // past 2^64: an error, not a panic
        (vec![], ""),
    ] { /* ranges(1001, &sizes) is an error whose text contains `says` */ }
}

#[test]
fn the_id_follows_from_the_space_the_edges_and_the_sizes() {
    let space = "7x11x13".parse::<Dimensions>().unwrap();
    let id = derived_network(space, 3, &[0..900, 900..1001]);
    assert_eq!(id, derived_network(space, 3, &[0..900, 900..1001]));
    assert_ne!(id, derived_network(space, 4, &[0..900, 900..1001]));
    assert_ne!(id, derived_network(space, 3, &[0..901, 901..1001]));
    assert_ne!(id, derived_network("11x7x13".parse().unwrap(), 3, &[0..900, 900..1001]));
}
```

- [ ] **Step 2: Run them and see them fail.**

- [ ] **Step 3: Implement.** `ranges`: the given sizes are added with `checked_add`. With no
`None` the sum must equal `total` (the error says both numbers). The `m` shards without a size
share `rest = total - sum`, the `j`-th of them taking `rest·(j+1)/m - rest·j/m` nodes in `u128`
arithmetic, which is `Shard::nodes`'s rule, and `rest >= m`. `derived_network`: the first eight
bytes, little-endian, of `hash::sha256` of the text `spikke network 1`, the used sizes joined by
`x`, the edges and each range's length, one per line.

- [ ] **Step 4: Verify.** The three cargo commands are clean.

- [ ] **Step 5: Commit**

```bash
git add rust
git commit -m "feat: derive shard ranges and a network id from sizes"
```

### Task 5: The network file replaces the manifest's lines

After this task the file given to `--manifest` is YAML. The command line changes in Task 7.

**Files:**
- Create: `rust/src/domain/manifest/network_file.rs` (the type, `parse`, the rules across
  keys), `rust/src/domain/manifest/reading.rs` (one function per kind of value, each error with
  its line), and their `tests.rs` files
- Delete: `rust/src/domain/manifest/parse.rs`, `rust/src/domain/manifest/parse/tests.rs`
- Modify: `rust/src/domain/manifest/members.rs`, `mod.rs` (its text shows the YAML),
  `testing.rs` (`text()` in YAML), and remove the `cfg_attr` lines of `yaml.rs` and `shards.rs`
- Modify: `rust/src/commands/replica/options.rs`, `sync.rs`, `main_thread/loaded.rs`,
  `main_thread/manifests.rs`, `batch/encode.rs`, `batch/mod.rs`
- Modify: `rust/tests/cli.rs` (`TestRun::new`, every `settings` string, the test that writes a
  `.next` file near line 4788)

**Interfaces:**
- Consumes: `yaml::parse`, `shards::ranges`, `shards::derived_network`, `Shape::try_new_part`.
- Produces:

```rust
// members.rs: `Manifest` gains three fields.
pub dimensions: Dimensions,
pub edges_per_node: u64,
pub(super) ranges: Vec<Range<u64>>,

impl Manifest {
    /// The node range of every shard, in shard order.
    pub fn ranges(&self) -> &[Range<u64>]
    /// The shape of the file of `shard`, before its model and set-up files are known.
    pub fn shape(&self, shard: u32) -> error::Result<Shape>
    /// Whether `other` describes the same network: id, space, edges and every shard's range.
    pub fn same_network(&self, other: &Manifest) -> bool
    pub fn hash(&self) -> Hash   // label `spikke manifest 3`
}

// network_file.rs
pub struct NetworkFile { pub manifest: Manifest }
impl NetworkFile { pub fn parse(text: &str) -> error::Result<NetworkFile> }
```

`Manifest::parse` is gone. `batch::shard_ranges` is gone.

Keys read in this task: `network`, `space`, `edges`, `shards` (a count, or a list whose entries
have `neurons` and `quorum`; an entry may be `{}` or empty), `quorum`, `checkpoint`, `retries`,
`log`, `from`, `replicas` (each `name`, `shard`, `address`, `key`). Any other key is refused.
A file with no `replicas` is valid: its manifest has no replicas and a quorum of 1 per shard.

- [ ] **Step 1: Write the failing tests** in `network_file/tests.rs`

`testing::text()` becomes the YAML of today's example: network `abc`, space `7x11x13`, edges 3,
`shards: [{}, {quorum: 1}]`, `quorum: 2`, `checkpoint: 100`, `retries: 2`, replicas `1a`, `0b`,
`0a`, `0c` in that order with the same addresses and keys.

```rust
#[test]
fn reads_the_network_the_shards_and_the_run() {
    let manifest = NetworkFile::parse(&testing::text()).unwrap().manifest;
    // Everything `parses_replicas_quorums_and_checkpoints` asserts today, and:
    assert_eq!(manifest.dimensions, "7x11x13".parse().unwrap());
    assert_eq!(manifest.edges_per_node, 3);
    assert_eq!(manifest.ranges(), [0..500, 500..1001]);
    let shape = manifest.shape(1).unwrap();
    assert_eq!((shape.first_node, shape.nodes, shape.network), (500, 501, 0xabc));
}

#[test]
fn a_file_without_an_id_or_replicas_is_a_network_to_create() {
    let file = NetworkFile::parse("space: 7x11x13\nedges: 3\nshards:\n  - neurons: 900\n  -\n  - {}\n").unwrap();
    let manifest = file.manifest;
    assert_eq!(manifest.ranges(), [0..900, 900..950, 950..1001]);
    assert!(manifest.replicas.is_empty());
    assert_eq!((manifest.quorum(0), manifest.shards()), (1, 3));
    // The id is the derived one: the same again, another with other sizes.
}

#[test]
fn every_refusal_names_its_line() {
    // `with(more)` is a valid two-shard file with `more` appended; `line` is where `more` is.
    for (more, says) in [
        ("neuron: 5", "neuron"),                 // an unknown key
        ("edges: 0", "edges"), ("edges: three", "edges"),
        ("network: 0x1f", "hex"), ("network: 11112222333344445", "hex"),
        ("retries: 9", "retries"), ("log: 0", "log"), ("from: 0", "from"), ("quorum: 0", "quorum"),
    ] { /* contains "line N" and `says` */ }
    // And as whole files: `shards: 0`; `neurons: 0`; `neurons: 99999999999999999999999999`;
    // sizes that don't add up (the line of `shards`, and both numbers); a shard's quorum above
    // its replicas; a replica without `key`; a replica of shard 2 of 2; two replicas with one
    // name, one address or one key; a shard without a replica when others have one; a file
    // that is a list; an empty file ("space").
}

#[test]
fn the_hash_covers_what_replicas_must_agree_on() {
    // Changing any one of these changes the hash: the id, the space, the edges, a shard's
    // neurons, a quorum, checkpoint, retries, log, from, a replica's name, shard, address, key.
    // Comments, the order of keys and quotes around a value don't, and `shards: 3` hashes as
    // `shards: [{}, {}, {}]` does.
}

#[test]
fn the_key_decides_what_a_value_is() {
    // `network: 1e5` is the id 0x1e5, `network: 0010` is 0x10, `network: "5f3a"` is 0x5f3a,
    // and a replica with `name: 01` is named "01".
}
```

Port every other test of `parse/tests.rs` and of `members.rs` to the YAML form, with the same
assertions. In `options.rs` add: a file shape of `0..333` of 1001 against a manifest whose
shard 0 is `0..900` is refused by `check_shard` with both ranges in the message. In
`manifests.rs`, `can_follow` refuses a next manifest with another neuron count of a shard.

- [ ] **Step 2: Run them and see them fail.**

- [ ] **Step 3: Implement the reading.** `reading.rs` turns a `Node` into a count, a hex id, a
space, a list of shard entries, a replica; `network_file.rs` applies the rules across keys (the
rules of today's `Lines::into_manifest` and `quorums_of`, with the shard count now given by
`shards`) and builds the `Manifest`. The defaults and limits of `parse.rs` move with them. The
hash text covers exactly what the last test lists.

- [ ] **Step 4: Make the replicas use it.**
- `options::load` parses with `NetworkFile::parse` and refuses a file with no replicas.
- `options::check_shard` also refuses a file whose space, edges per neuron or range is not the
  manifest's for its shard.
- `options::previous_manifest` and `can_follow` use `same_network` in place of comparing the
  id and the shard count.
- `ReplicaRun::new` and `sync.rs` take `manifest.ranges()` where they call
  `batch::shard_ranges`.

- [ ] **Step 5: Move the end-to-end tests to YAML.** `TestRun::new` writes `{id}.yaml`:
`network`, `space: 7x11x13`, `edges: 3`, `shards: 3` unless `settings` has a `shards:` line,
the `settings`, and `replicas` as flow maps. Every `settings` string becomes YAML
(`"quorum 2\ncheckpoint 5"` is `"quorum: 2\ncheckpoint: 5"`), and a `shard K quorum Q` line
becomes a `shards:` list. The `.next` file of the manifest-change test is written the same way.

- [ ] **Step 6: Verify.** The three cargo commands, then
`cd ../site && npm test && npm run build`.

- [ ] **Step 7: Commit**

```bash
git add rust site docs
git commit -m "feat!: describe a run in a yaml network file" \
  -m "BREAKING CHANGE: a manifest in the line format is no longer read."
```

### Task 6: `spikke create NETWORK`

**Files:**
- Create: `rust/src/engine/network_file/mod.rs`, `on_disk.rs`, `selection.rs`
- Create: `rust/src/commands/create/from_network.rs`
- Create: `rust/src/app/cli/network.rs`, `rust/src/app/cli/network/tests.rs`
- Modify: `rust/src/engine/mod.rs`, `rust/src/commands/create/mod.rs`,
  `rust/src/app/cli/{command,flags,job,parse,mod}.rs`, `rust/src/app/dispatch.rs`,
  `rust/src/app/usage.rs`
- Modify: `rust/src/platform/size.rs` (gains `parse`), `rust/src/app/cli/values.rs`
- Modify: `rust/src/domain/manifest/{network_file,reading,members,mod}.rs`
- Test: `rust/tests/cli.rs`, `site/src/pages/Coverage/catalogue.ts`

**Interfaces:**
- Consumes: `NetworkFile`, `Manifest::shape`, `create::create(shape, out, options)`.
- Produces:

```rust
// platform/size.rs: `parse_size` of app/cli/values.rs, moved down with its test.
pub fn parse(text: &str) -> error::Result<u64>

// domain/manifest: more keys, and who a machine is.
pub struct Own { pub file: Option<String>, pub adapter: Option<String>,
                 pub ram_budget: Option<u64>, pub gpu_budget: Option<u64> }
// NetworkFile gains:
pub model: Option<String>,
pub setups: Vec<String>,
pub fn own(&self, replica: &str) -> Option<&Own>
impl Manifest {
    /// The replica named by `key`, else by `name`, else the only replica of `shard`. `None`
    /// when nothing is given or the shard has no replica or several. An error when one given
    /// names no replica, `shard` is not a shard, or two of them disagree.
    pub fn find_replica(&self, key: Option<&PublicKey>, name: Option<&str>, shard: Option<u32>)
        -> error::Result<Option<&Replica>>
}

// engine/network_file
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Selection { pub shard: Option<u32>, pub replica: Option<String>, pub identity: Option<PathBuf> }
pub struct OnDisk { /* the parsed file and its path */ }
pub fn read(path: &Path) -> error::Result<OnDisk>          // errors start with the path
impl OnDisk {
    pub fn file(&self) -> &NetworkFile
    pub fn manifest(&self) -> &Manifest
    pub fn path(&self) -> &Path
    /// `written`, a path of the file, from the folder the file is in.
    pub fn resolve(&self, written: &str) -> PathBuf
    /// `net.yaml` and `net.yaml.next` give `net.1of3.bin`, or `net.bin` for one shard, beside the file.
    pub fn default_file(&self, shard: u32) -> PathBuf
    /// `given`, else `replica`'s `file`, else the default.
    pub fn shard_file(&self, shard: u32, replica: Option<&Replica>, given: Option<&Path>) -> PathBuf
    /// `flags` with the file's model and set-up files and, where a flag is not given, the
    /// adapter and budgets of `replica`.
    pub fn options(&self, replica: Option<&Replica>, flags: &Options) -> Options
}

// commands/create
pub fn create_from(network: &Path, out: Option<&Path>, selection: &Selection, options: &Options) -> error::Result<()>

// app/cli
Command::Create { network: PathBuf, out: Option<PathBuf>, selection: Selection, options: Options }
```

`Flags::shard` becomes `Option<&'a str>`, parsed as `K/N` by `job.rs` and as a bare number by
`network.rs`. New flag `--replica NAME` (`link::is_name`). New keys: `model`, `setup` (one path
or a list), and a replica's `file`, `adapter`, `ram-budget`, `gpu-budget`.

- [ ] **Step 1: Write the failing unit tests**

`app/cli/network/tests.rs`:

```rust
#[test]
fn create_takes_a_network_file_and_a_shard_number() {
    assert_eq!(parse_ok(&["create", "net.yaml", "--shard", "1", "--adapter", "intel"]),
        Command::Create { network: "net.yaml".into(), out: None,
            selection: Selection { shard: Some(1), ..Selection::default() },
            options: Options { adapter: Some("intel".into()), ..Options::default() } });
    // ["create", "net.yaml", "out.bin", "--replica", "1a"]: out and replica set.
    for (args, says) in [
        (&["create"][..], "NETWORK"),
        (&["create", "net.yaml", "--shard", "1/3"], "the file knows"),
        (&["create", "net.yaml", "--model", "m.wesl"], "--model"),
        (&["create", "net.yaml", "--setup", "s.wesl"], "--setup"),
        (&["create", "net.yaml", "--network", "abc"], "--network"),
        (&["create", "net.yaml", "--ticks", "5"], "--ticks"),
        (&["create", "net.yaml", "--identity", "k"], "--identity"),
        (&["create", "a", "b", "c"], "NETWORK"),
    ] { /* an error that contains `says` */ }
}
```

`engine/network_file` (with `tempfile`): `resolve("m.wesl")` and `resolve("/abs/m.wesl")`;
`default_file(1)` of `dir/net.yaml` and of `dir/net.yaml.next` is `dir/net.1of3.bin`, and of a
one-shard file `dir/net.bin`; `shard_file` takes the given path, then the replica's `file`
resolved, then the default; `options` keeps a flag's adapter over the replica's and takes the
replica's budgets when no flag gives them, and its `model` and `setups` are the file's,
resolved; `read` of a missing file and of a bad one start with the path.

`domain/manifest`: `find_replica` by key, by name, by a shard with one replica; `None` for
nothing given and for a shard with three; errors for an unknown name, shard 9, and
`name: 0a, shard: 1`. The reader takes `ram-budget: 48G` as 51 539 607 552 and refuses
`ram-budget: lots` with its line. The hash of a file is the same with and without `model`,
`setup` and a replica's `file`, `adapter`, `ram-budget` and `gpu-budget`.

- [ ] **Step 2: Run them and see them fail.**

- [ ] **Step 3: Implement** the reader's new keys, `find_replica`, `engine/network_file`, the
CLI word and `create_from`. `create_from` picks the shards (the selection's replica's shard,
else `--shard`, else all), refuses `out` for more than one, checks that no target exists before
creating any, and calls `create::create` for each with `manifest.shape(k)`, the shard's file
and `OnDisk::options`. Without `--shard` and `--replica` every file gets its default name and
no replica's settings. Add `create NETWORK` to `usage.rs`.

- [ ] **Step 4: Write the end-to-end tests** in `cli.rs`, each with a catalogue entry

- `unequal_shards_from_a_network_file_give_the_whole_network`: a network file with
  `shards: [{neurons: 600}, {neurons: 300}, {}]`, `network`, `model` and `edges: 3` over
  `7x11x13`, and the whole network made with flags and the same id. `spikke create net.yaml`
  makes three files whose headers say first neuron 0, 600, 900 and 600, 300, 101 neurons. Their
  sections stitched are the whole file's, and `spikke digest` of the three equals that of the
  whole. For each tier of the table the existing test of parts uses, both run 5 ticks
  (`tier.assert_in`) and the digests are equal again.
- `create_from_a_network_file_finds_a_shard_by_its_number`: `create net.yaml --shard 1` run
  from another folder makes `net.1of3.bin` beside the network file; with a replica of shard 1
  that has `file: data/p1.bin`, it is made there; a second run is refused because it exists;
  and `create net.yaml` with one of the three present creates none.
- `a_network_file_whose_sizes_do_not_add_up_is_refused`: sizes 600 and 300 with no third: the
  error has `900` and `1001` and no file is made.
- `parts_of_different_splits_are_not_one_network`: part 0 of 3 made with flags and parts 1 and
  2 made from the unequal file, same id, run together: refused, the message naming the break.

- [ ] **Step 5: Verify.** The three cargo commands, then
`cd ../site && npm test && npm run build`.

- [ ] **Step 6: Commit**

```bash
git add rust site docs
git commit -m "feat: create shard files from a network file"
```

### Task 7: `spikke run NETWORK` and `spikke sync NETWORK`

**Files:**
- Create: `rust/src/engine/network_file/own_replica.rs`
- Modify: `rust/src/engine/network_file/mod.rs`, `rust/src/platform/link/peer.rs` and
  `link/mod.rs` (`is_address`)
- Modify: `rust/src/domain/manifest/{network_file,reading}.rs` (keys `identity`, `listen`)
- Modify: `rust/src/commands/replica/{options,run,sync,prepare,mod}.rs`
- Modify: `rust/src/app/cli/{command,flags,parse,network}.rs`, `rust/src/app/dispatch.rs`,
  `rust/src/app/usage.rs`
- Test: `rust/tests/cli.rs`, `site/src/pages/Coverage/catalogue.ts`

**Interfaces:**
- Consumes: `OnDisk`, `Selection`, `Manifest::find_replica` (Task 6).
- Produces:

```rust
// platform/link: the HOST:PORT check that flags.rs and parse_peers repeat today.
pub fn is_address(text: &str) -> bool

// domain/manifest: `Own` gains
pub identity: Option<String>, pub listen: Option<String>,

// engine/network_file
pub struct OwnReplica { pub replica: Replica, pub identity: Identity, pub file: PathBuf,
                        pub listen: Option<String>, pub options: Options }
impl OnDisk {
    pub fn own_replica(&self, selection: &Selection, file: Option<&Path>, listen: Option<&str>,
                       flags: &Options) -> error::Result<OwnReplica>
}

// commands/replica
pub struct ReplicaOptions { pub network: PathBuf, pub file: Option<PathBuf>,
                            pub selection: Selection, pub listen: Option<String> }
pub fn run(ticks: u64, options: &Options, replica: &ReplicaOptions) -> error::Result<()>
pub fn sync(replica: &ReplicaOptions) -> error::Result<()>

// app/cli
Command::Replica { ticks: u64, options: Options, replica: ReplicaOptions }
Command::Sync { replica: ReplicaOptions }
```

`Flags::manifest` is removed.

- [ ] **Step 1: Write the failing unit tests**

`engine/network_file` (keys made with `Identity::create` in a temporary folder; the file lists
`0a`, `0b` of shard 0 and `1a` of shard 1, with `identity` paths):

```rust
#[test]
fn a_machine_finds_its_replica() {
    // `--identity 0b.key` alone: replica 0b.
    // `--replica 0b`: replica 0b, its key read from its `identity`.
    // `--shard 1`: replica 1a.
    // `--shard 0`: an error that lists "0a, 0b" and names --replica and --identity.
    // Nothing given: an error that names --shard, --replica and --identity.
    // `--shard 1 --replica 0a`: an error, they disagree.
    // `--replica 1a --identity 0a.key`: an error, the key is another replica's.
    // `--replica 1a` when 1a has no `identity` and no flag gives one: an error that says so.
}

#[test]
fn a_flag_wins_over_the_files_setting() {
    // `listen` given beats the replica's `listen`; `--adapter x` beats `adapter: y`; the
    // file is the one given, else the replica's `file`, else the default name.
}
```

`domain/manifest`: the hash of a file is the same with and without a replica's `identity` and
`listen`, and `listen: nowhere` is refused with its line.

`app/cli/network/tests.rs`:

```rust
#[test]
fn run_and_sync_take_a_network_file() {
    assert_eq!(parse_ok(&["run", "net.yaml", "--shard", "1", "--ticks", "100"]),
        Command::Replica { ticks: 100, options: Options::default(),
            replica: ReplicaOptions { network: "net.yaml".into(), file: None,
                selection: Selection { shard: Some(1), ..Selection::default() }, listen: None } });
    // ["run", "net.yaml", "p1.bin", "--identity", "k", "--listen", "0.0.0.0:7701"]: all set.
    // ["sync", "net.yaml", "--replica", "0b"] is Command::Sync.
    for (args, says) in [
        (&["run"][..], "NETWORK"),
        (&["run", "net.yaml", "--model", "m.wesl"], "--model"),
        (&["run", "net.yaml", "--port", "1"], "--port"),
        (&["sync", "net.yaml", "--ticks", "5"], "sync takes only"),
        (&["p.bin", "--manifest", "m", "--identity", "k"], "spikke run"),
    ] { /* an error that contains `says` */ }
}
```

- [ ] **Step 2: Run them and see them fail.**

- [ ] **Step 3: Implement.** `own_replica` follows the spec's "Which replica this machine is":
the key from `--identity`, else the name, else the shard's only replica; the key file is the
flag's or the replica's `identity`, and its public key must be the replica's `key`.
`options::load` returns the manifest and the `OwnReplica`; `run` and `sync` open
`OwnReplica::file`, and a file that is not there is an error that names it and
`spikke create NETWORK --shard K`. `ReplicaRun::manifest_path` is the network file's path, so
`<network file>.next` is found as before. `--manifest` is an error that names
`spikke run NETWORK`. `--model`, `--setup` and `--network` are refused beside a network file.
Reword what the binary prints: where a message says "the manifest" for the file the user
writes, it says "the network file" (`grep -rn "manifest" src --include="*.rs"` and read each
string; identifiers and the status key stay).

- [ ] **Step 4: Move the end-to-end tests and add the new ones.** `TestRun` writes `file` and
`identity` for every replica and `model` when the run has one, keeps the file's path as
`network`, and `start_with` runs `run NETWORK --replica NAME --ticks N` then `more`. The tests
that pass `--manifest` themselves, and those that run `sync`, change the same way. New tests,
each with a catalogue entry:

- `replicas_of_unequal_shards_agree_with_the_whole_network`: shards of 600, 300 and 101
  neurons made with `create`, one replica each, 10 ticks, in every tier of `SHARD_TIERS`
  (`TestRun::new_in`; when a budget of that table does not force its tier for these sizes, as
  `tier.assert_in` says, the test gets a table of its own); `spikke digest` of the three files
  equals that of the whole network after 10 ticks.
- `a_replica_is_found_by_its_shard_number`: the network file is in a folder of its own with
  relative `file` and `identity` paths; `spikke run THAT/net.yaml --shard 1 --ticks 3` from
  another working folder runs replica `1a` on its file.
- `a_replica_without_its_file_is_told_to_create_it`: `run` before `create`: the error contains
  the file's name and `spikke create`.
- `a_shard_file_of_another_split_is_refused_by_its_replica`: an equal part made with flags
  against a file that gives shard 0 600 neurons: the error has `0..333` and `0..600`.

- [ ] **Step 5: Verify.** The three cargo commands, then
`cd ../site && npm test && npm run build`.

- [ ] **Step 6: Commit**

```bash
git add rust site docs
git commit -m "feat!: run and sync a replica from the network file" \
  -m "BREAKING CHANGE: --manifest is removed; use spikke run NETWORK and spikke sync NETWORK."
```

### Task 8: The guide, the page's examples and the READMEs describe it

**Files:**
- Modify: `site/src/pages/Guide/sections/*.tsx` (sections `shards`, `together`, `replicas`,
  `flow`, `quick` and the reference), `site/src/pages/Guide/labs/ReplicaLab.tsx`, and whatever
  else `grep -rln "manifest\|--shard" site/src` finds
- Modify: `web/src/core/api/mockBaseQuery.ts`, `web/src/domain/network/utils/tests/network.test.ts`
- Modify: `README.md`, `rust/README.md`, `CLAUDE.md`, `rust/src/commands/replica/mod.rs` (its
  text), `rust/src/app/usage.rs` if Task 7 left anything of the old forms

- [ ] **Step 1: Write the failing web test.** In `network.test.ts`: three parts of one network
with `firstNode` 0, 600, 900 and `nodeCount` 600, 300, 101 stitch into one network of 1001
neurons with no gaps; `partHolding(network, 650)` is the second part; `piecesOf(network, 1,
590, 20)` is 10 records of the first part from 590 and 10 of the second from 0.

- [ ] **Step 2: Run it.** `cd web && npm test`. If it passes at once, the page already places
parts by their first neuron: keep the test and go on.

- [ ] **Step 3: Give the mock a network in unequal shards** in `mockBaseQuery.ts`, with the
same field names the monitor answers with.

- [ ] **Step 4: Rewrite the guide's text.** The network file with the example of the spec, its
keys and rules, `create`, `run` and `sync`, how a machine finds its replica, the network id
that follows from the file, `<network file>.next`, and unequal shards. Every place that shows
the manifest's lines or `--manifest` shows the YAML and the new commands. Use `title('id')`
and `<Ref to="id" />`, never a section number.

- [ ] **Step 5: Rewrite the READMEs and `CLAUDE.md`.** In `CLAUDE.md`: the commands list, the
paragraphs on the manifest (now the network file, read by `domain/manifest` and
`engine/network_file`), `commands/create`, the app's `cli/network.rs`, and the header's field.

- [ ] **Step 6: Verify.** `site/`: `npm run check && npm run typecheck && npm test && npm run
build`, and look at the guide in a browser. `web/`: `npm run check && npm run typecheck && npm
test`. `rust/`: the three cargo commands (the page is embedded: `cd web && npm run build`
first).

- [ ] **Step 7: Commit**

```bash
git add site web docs README.md rust CLAUDE.md
git commit -m "docs: describe the network file and unequal shards"
```

---

## Part 3: A run that diagnoses itself

### Task 9: The balance of a run, as pure rules

**Files:**
- Create: `rust/src/domain/balance/mod.rs`, `sample.rs`, `window.rs`, `findings.rs`,
  `sizes.rs`, `telling.rs`, and a `tests.rs` for each leaf that needs one
- Modify: `rust/src/domain/mod.rs`

**Interfaces:**
- Produces (every leaf starts with the `cfg_attr` line, "used from Task 10"):

```rust
pub const WINDOW: usize = 100;

/// A tick as one replica saw it. Times are microseconds since it began computing the tick.
pub struct Sample {
    /// When it cast its own vote.
    pub voted: u64,
    /// When the vote of each replica for the committed result first reached it, by the
    /// replica's place in `Manifest::replicas`; `None` if it had not when the barrier ended.
    pub votes: Vec<Option<u64>>,
    /// When the tick of each shard was first committed here, by shard.
    pub committed: Vec<u64>,
}
impl Sample {
    pub fn ready(&self) -> u64       // the latest of `committed`
    pub fn waited(&self) -> u64      // `ready` less `voted`, 0 when it voted last
    pub fn last_shard(&self) -> u32  // the shard committed last, the lowest of equals
}

pub struct Window { /* the last `size` samples, and for the last `size` ticks whether the
                       shard's tick was committed before this replica's vote or without it */ }
impl Window {
    pub fn new(size: usize) -> Window
    pub fn add(&mut self, sample: Sample)      // a tick computed in step
    pub fn note_tick(&mut self, without: bool) // every tick of the run
    pub fn size(&self) -> usize
    pub fn clear(&mut self)
}

/// Where the judging replica is in the run.
pub struct Place<'a> {
    pub shard: u32,
    /// Its place in `Manifest::replicas`.
    pub replica: usize,
    /// The shard of each replica, in that order.
    pub shard_of: &'a [u32],
    /// The neurons of each shard.
    pub neurons: &'a [u64],
}

#[derive(Clone, Debug, PartialEq)]
pub enum Finding {
    HoldsBack { shard_time: u64, others_time: u64, own_time: Option<u64>, sizes: Vec<u64> },
    Waits { percent: u32, sizes: Vec<u64> },
    Slower { own_time: Option<u64>, others_time: Option<u64>, without: usize },
}
pub fn findings(window: &Window, place: &Place) -> Vec<Finding>
pub fn suggested_sizes(neurons: &[u64], times: &[u64]) -> Vec<u64>

#[derive(Default)]
pub struct Told { /* the number each kind of finding was last told with */ }
impl Told { pub fn is_news(&mut self, finding: &Finding, place: &Place) -> bool }
pub fn describe(finding: &Finding, place: &Place, name: &str, window: usize) -> String
```

- [ ] **Step 1: Write the failing tests.** `window(size, samples)` fills a window;
`sample(voted, votes, committed)` takes milliseconds and stores microseconds. `ONE_EACH` is
three shards of 300, 300 and 400 neurons with one replica each.

```rust
#[test]
fn sizes_are_shared_out_by_speed() {
    assert_eq!(suggested_sizes(&[300, 300, 400], &[100, 200, 100]), [353, 176, 471]);
    assert_eq!(suggested_sizes(&[10, 10], &[1, 1000]), [19, 1], "at least one each");
    assert_eq!(suggested_sizes(&[5, 5], &[0, 0]), [5, 5], "no time is no difference");
    assert_eq!(suggested_sizes(&[7], &[3]), [7]);
}

#[test]
fn a_shard_slower_than_the_others_holds_the_network_back() {
    let slow = window(100, 100 * sample(200, [100, 200, 100], [100, 200, 100]));
    assert_eq!(findings(&slow, &ONE_EACH.of_shard(1)), [Finding::HoldsBack {
        shard_time: 200_000, others_time: 100_000, own_time: None, sizes: vec![353, 176, 471] }]);
    // A quarter above is not more than a quarter: 125 against 100 is no finding, 126 is.
}

#[test]
fn a_shard_that_waits_is_told_so() {
    let fast = window(100, 100 * sample(100, [100, 200, 100], [100, 200, 100]));
    assert_eq!(findings(&fast, &ONE_EACH.of_shard(0)),
        [Finding::Waits { percent: 50, sizes: vec![353, 176, 471] }]);
    // Waiting for its own group is not waiting for the others: with shard 0 committed last
    // in every tick, the replica of shard 0 that voted early has no `Waits`.
}

#[test]
fn a_replica_slower_than_its_group_is_told_so() {
    // Two replicas of shard 0 and one of shard 1; the judge is the second of shard 0.
    let late = window(100, 100 * sample(300, [100, 300, 100], [100, 100]));
    assert_eq!(findings(&late, &group.second_of_shard_0()), [Finding::Slower {
        own_time: Some(300_000), others_time: Some(100_000), without: 0 }]);
    // With no sample at all and 60 of 100 ticks noted as committed without it:
    // [Finding::Slower { own_time: None, others_time: None, without: 60 }]. With 50: none.
}

#[test]
fn nothing_to_compare_is_nothing_to_say() {
    // 99 samples: none. One shard with one replica: none. Every time 0: none, and no panic.
    // 99 samples of 100 ms and one of 10 s: the typical time is 100 ms (the median).
}

#[test]
fn a_finding_is_told_again_only_when_it_moved() {
    // `is_news` is true the first time, false for a suggested size of 180 after 176, true for
    // 150; for `Slower` it goes by the ratio of the two times.
}

#[test]
fn the_warnings_say_what_the_spec_shows() {
    // describe(HoldsBack …, shard 1, "1a", 100) contains "shard 1 holds the network back",
    // "200 ms", "100 ms", "last 100 ticks" and
    // "shard 0 353, shard 1 176, shard 2 471 (now 300, 300, 400)".
    // describe(Waits …) contains "shard 0 waited for the other shards 50% of the time".
    // describe(Slower …, "0b") contains "replica 0b is slower than the other replicas of shard 0".
}
```

- [ ] **Step 2: Run them and see them fail.**

- [ ] **Step 3: Implement.** The typical value of a measure is `sorted[len / 2]` over the
samples that have it. A shard's time is the typical `committed[shard]`. With `n` other shards
whose times sum to `sum`:

- `HoldsBack`: the window is full, `n >= 1`, and `own_shard_time * 4 * n > 5 * sum`.
  `own_time` is the typical `voted` when the shard has several replicas.
- `Waits`: the window is full, `typical(waited) * 3 > typical(ready)`, and the shard committed
  last was another one in more than half of the samples. `percent` is
  `typical(waited) * 100 / typical(ready)`.
- `Slower`: the shard has several replicas. Either the window is full and the typical `voted`
  is more than 5/4 of the average of the others' typical vote times (others of the same shard
  that have a time in at least half of the samples), or more than half of the last `size` ticks
  noted were `without`.

`suggested_sizes`: each shard's speed is its neurons over its time (a time of 0 counts as 1);
the total is shared in proportion, rounded down, each at least 1, and what is left goes to the
largest remainders, the lower shard first among equals; if raising a shard to 1 passed the
total, the largest gives it up. `Told::is_news` compares the suggested size of the place's own
shard, or for `Slower` the ratio of the times, or `without` when there are no times.

- [ ] **Step 4: Verify.** The three cargo commands are clean.

- [ ] **Step 5: Commit**

```bash
git add rust
git commit -m "feat: judge the balance of a run from tick times"
```

### Task 10: Replicas measure their ticks and say what they find

**Files:**
- Create: `rust/src/commands/replica/shared/seen.rs`,
  `rust/src/commands/replica/main_thread/balance.rs`
- Modify: `rust/src/commands/replica/shared/{mod,state,threads}.rs`,
  `main_thread/{mod,replica_run,loaded,compute,voting,tick,at_barrier,manifests}.rs`,
  `hooks.rs`, `run_replica.rs`; remove the `cfg_attr` lines of `domain/balance`
- Test: `rust/tests/cli.rs`, `site/src/pages/Coverage/catalogue.ts`
- Modify: `site/src/pages/Guide/sections/` and `nav.ts` (a section `balance`, "A run that
  diagnoses itself", after `replicas`), `CLAUDE.md` (the hook, `domain/balance`, the rule that
  the diagnosis only reads the clock)

**Interfaces:**
- Consumes: everything Task 9 produces.
- Produces:

```rust
// shared/seen.rs: what the balance needs of the moments votes arrive.
#[derive(Default)]
pub struct Seen { /* by tick and voter: when its first vote was held, and that vote's digest;
                     by tick and shard: when the tick was first found committed */ }
impl Seen {
    pub fn vote(&mut self, tick: u64, replica: &PublicKey, digest: Hash, now: Instant)
    pub fn commit(&mut self, tick: u64, shard: u32, now: Instant)
    /// When `replica`'s vote for tick `tick` was first held, if that vote was for `digest`.
    pub fn vote_at(&self, tick: u64, replica: &PublicKey, digest: &Hash) -> Option<Instant>
    pub fn commit_at(&self, tick: u64, shard: u32) -> Option<Instant>
    pub fn forget_through(&mut self, tick: u64)
}
// State gains `pub seen: Seen`.

// shared/threads.rs: the one way a vote enters the tally, for `take_votes` and `cast`.
impl Shared { pub fn count(&self, state: &mut State, vote: Vote) }

// hooks.rs
pub(super) const BALANCE_WINDOW: &str = "SPIKKE_TEST_BALANCE_WINDOW";

// main_thread/balance.rs; ReplicaRun gains `pub balance: Balance`.
pub struct Balance { /* the window, what was told, the tick begun in step and when, when this
                        replica voted in it, and the tick whose barrier this run ended last */ }
impl Balance { pub fn new(window: usize) -> Balance }
impl ReplicaRun<'_> {
    pub(super) fn balance_begin(&mut self, tick: u64)
    pub(super) fn balance_voted(&mut self)
    pub(super) fn balance_out_of_step(&mut self)
    pub(super) fn balance_end(&mut self, tick: u64)
    pub fn balance_summary(&mut self)
}
```

- [ ] **Step 1: Write the failing tests.** In `seen.rs`: the first moment of a vote and of a
commit is kept and a later one ignored; `vote_at` is `None` for another digest;
`forget_through(5)` leaves tick 6. In `cli.rs`, each with a catalogue entry:

- `a_slow_shard_is_told_to_shrink_and_the_others_that_they_wait`: a `TestRun` with one replica
  per shard, every replica with `SPIKKE_TEST_BALANCE_WINDOW=10`, and `1a` with
  `SPIKKE_TEST_REPLICA_DELAY_MS=60`, for 40 ticks. The standard error of `1a` contains
  `shard 1 holds the network back` and `Sizes that would even the ticks`; the three sizes it
  names add up to 1001 and shard 1's is below 334. The standard error of `0a` contains
  `shard 0 waited for the other shards`. The digest of the three files equals that of the
  whole network after 40 ticks.
- `a_replica_slower_than_its_group_is_told_so`: two replicas of shard 0 and one of each other
  shard, quorum 1, the same window, `0b` delayed by 60 ms, 40 ticks. The standard error of
  `0b` contains `replica 0b is slower than the other replicas of shard 0`, and that of `0a`
  has no `slower`.

- [ ] **Step 2: Run them and see them fail.**

- [ ] **Step 3: Record the moments.** `Shared::count` notes the vote in `seen` (first attempt
only), adds it to the tally as `take_votes` and `cast` do today, and when the tick of the
vote's shard is then committed by the rule that holds for it, notes the commit. `take_votes`
and `cast` call it.

- [ ] **Step 4: Sample and tell.**
- `compute` calls `balance_begin(tick)` on a first attempt: the tick is in step when the
  barrier this run ended last is that of `tick - 1` and the replica is not replaying.
  `balance_voted` follows `cast`. `compute_again`, work dropped in `run_chunks`, and
  `catch_up` call `balance_out_of_step`.
- `barrier` calls `balance_end(tick)` before it returns `true`. Under the state's lock it
  reads, for a tick in step, the sample (`voted`, each replica's `vote_at` for its shard's
  committed digest, each shard's `commit_at`), whether the shard's tick was committed before
  this replica's vote or without it, and forgets the moments through `tick`. After the lock is
  dropped it adds the sample, notes the tick, and tells each finding that `is_news`, with
  `Shared::tell(events::Kind::Warning, …)`.
- `change_manifest` clears the window: the places of the replicas changed.
- `run_replica` sets the window from the hook beside the other hooks, and calls
  `balance_summary` after the closing summary, which tells what holds then.

- [ ] **Step 5: Describe it.** The guide's new section says what is measured and from whose
clock, the three findings with their thresholds, how the sizes are estimated and why they are
only an estimate, and that a warning is acted on by creating the network again. `CLAUDE.md`
lists the hook.

- [ ] **Step 6: Verify.** The three cargo commands; `site/`: `npm run check && npm run
typecheck && npm test && npm run build`.

- [ ] **Step 7: Commit**

```bash
git add rust site docs CLAUDE.md
git commit -m "feat: warn when a shard or a replica is out of balance"
```
