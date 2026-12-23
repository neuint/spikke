//! End-to-end tests of the `spikke` binary. They need a GPU adapter.

use std::fs;
use std::ops::Range;
use std::path::Path;
use std::process::{Command, Output};
use std::sync::OnceLock;

/// A model in which nothing happens: new records are zero and a tick only adds one to every
/// node's first info byte, so the tests can tell what a run wrote from the bytes alone.
const STILL_MODEL: &str = concat!(env!("CARGO_MANIFEST_DIR"), "/tests/models/still.wesl");
/// A model whose results have a closed form; the file says what it does.
const RING_MODEL: &str = concat!(env!("CARGO_MANIFEST_DIR"), "/tests/models/ring.wesl");
/// A model whose edges change their info, with a closed form: see the file.
const HEBB_MODEL: &str = concat!(env!("CARGO_MANIFEST_DIR"), "/tests/models/hebb.wesl");
/// A model in which one edge moves to another node: see the file.
const HOP_MODEL: &str = concat!(env!("CARGO_MANIFEST_DIR"), "/tests/models/hop.wesl");
/// A model whose outputs say where and when: `1 + coordinate 0 + 1000 · tick`.
/// A model whose nodes and edges do what their version bytes say, and two set-up files that
/// set those; the files say what they do.
const KINDS_MODEL: &str = concat!(env!("CARGO_MANIFEST_DIR"), "/tests/models/kinds.wesl");
const KINDS_SETUP: &str = concat!(env!("CARGO_MANIFEST_DIR"), "/tests/models/kinds_setup.wesl");
const KINDS_TENFOLD: &str = concat!(
    env!("CARGO_MANIFEST_DIR"),
    "/tests/models/kinds_tenfold.wesl"
);
const ECHO_MODEL: &str = concat!(env!("CARGO_MANIFEST_DIR"), "/tests/models/echo.wesl");
/// The model of the guide's quick start, a pulse that travels around a ring: see the file.
const PULSE_MODEL: &str = concat!(env!("CARGO_MANIFEST_DIR"), "/tests/models/pulse.wesl");
/// A model whose nodes edit other nodes' edges (`change`): see the file.
const NUDGE_MODEL: &str = concat!(env!("CARGO_MANIFEST_DIR"), "/tests/models/nudge.wesl");
/// [`NUDGE_MODEL`] whose edges send their info, so the nodes show what a tick read of them.
const NUDGE_ECHO_MODEL: &str = concat!(env!("CARGO_MANIFEST_DIR"), "/tests/models/nudge_echo.wesl");
/// A model whose edges change their own info in every tick while nodes move edges of the
/// other half of the network and edit their neighbours' (`change`), with a closed form: see the
/// file.
const NUDGE_MOVE_MODEL: &str = concat!(env!("CARGO_MANIFEST_DIR"), "/tests/models/nudge_move.wesl");
/// A model whose edges all move in every tick, so the lists grow by an entry for each edge
/// every tick: see the file.
const DRIFT_MODEL: &str = concat!(env!("CARGO_MANIFEST_DIR"), "/tests/models/drift.wesl");
/// A model whose nodes count the edges of their list and sum their sources' coordinate 0:
/// see the file.
const INCOMING_MODEL: &str = concat!(env!("CARGO_MANIFEST_DIR"), "/tests/models/incoming.wesl");
/// A model whose nodes' output is the sum of everything they ever received, so a signal sent
/// over the socket shows in every later output: see the file.
const TALLY_MODEL: &str = concat!(env!("CARGO_MANIFEST_DIR"), "/tests/models/tally.wesl");

/// How many copies of an `edgeTarget` section a run keeps in RAM: two on a GPU that shares the
/// host's memory (an integrated GPU or a CPU), where its GPU copy is RAM too, and one otherwise.
/// Learned once, from the `Using …` line of a run on the adapter the tests run on: the same pick
/// as every run of theirs, which names no adapter.
fn section_copies_in_ram() -> u64 {
    static COPIES: OnceLock<u64> = OnceLock::new();
    *COPIES.get_or_init(|| {
        let dir = tempfile::tempdir().expect("tempdir");
        let path = dir.path().join("one.bin");
        let output = spikke_as_given(&["1", "1", path_str(&path)], &[]);
        let stdout = String::from_utf8_lossy(&output.stdout);
        let line = stdout
            .lines()
            .find(|line| line.starts_with("Using "))
            .unwrap_or_else(|| panic!("a run names its adapter, but printed:\n{stdout}"));
        // `Using NAME (BACKEND, DEVICE_TYPE[, driver: …]), timing: …`.
        let shared = line
            .split([',', '(', ')'])
            .any(|part| matches!(part.trim(), "IntegratedGpu" | "Cpu"));
        1 + u64::from(shared)
    })
}

/// How many times the size of its `edgeTarget` section a run keeps for it: the section, and
/// room for it to double as edges move (`plan::SECTION_RESERVE`).
const SECTION_RESERVE: u64 = 2;

/// What a barrier holds of the lists in a run (`plan::Barrier`): of a run of one process
/// (`Process`: a file alone, or each of the parts of a network run together), or of a replica of
/// one of `shards` shards whose manifest sets `log`.
#[derive(Clone, Copy, Debug)]
enum Barriers {
    Process,
    Replica { shards: u64, log: u64 },
}

/// Host bytes a run keeps for the lists of the graph file `file`, run by a model whose nodes
/// ask for `changes` edits each (its `CHANGES`) and an edge to add when `connects`
/// (`plan::list_reserve`, from the header): the section with room for it to double and an entry
/// for every edge that moves or is added in the barriers past the room (one, two for a
/// replica), twice on memory the GPU shares; where each edge is, 4 bytes an edge of a whole
/// network or 88 an entry of a part; what a barrier holds for each edge that moves (208), each
/// edit's destination (96) and each edge to add (144); and the changes of destination of a
/// replica's batches, 33 bytes each, of `log` ticks and the one computed.
fn list_reserve(file: &[u8], changes: u64, connects: bool, barriers: Barriers) -> u64 {
    let section = targets_len(file) as u64;
    let nodes = u64::from_le_bytes(file[16..24].try_into().expect("8 bytes"));
    let edges = u64::from_le_bytes(file[24..32].try_into().expect("8 bytes"));
    let sizes = sizes_of(file);
    let network: u64 = sizes.iter().product();
    let entry = 2 * sizes.len() as u64 + 12;
    let heads = 8 + 8 * nodes;
    let adds = u64::from(connects);
    let (moves, edits, added, past_room, logged) = match barriers {
        Barriers::Process => (nodes * edges, changes * nodes, adds * nodes, 1, 0),
        Barriers::Replica { shards, log } => {
            let (moves, edits) = (network * edges, changes * network);
            let own = nodes * edges + changes * nodes;
            let kept = (shards - 1) * own + moves + edits;
            (moves, edits, adds * network, 2, (log + 1) * kept * 33)
        }
    };
    let bound = 2 * section + past_room * (moves + added) * entry;
    let located = if nodes == network {
        nodes * edges * 4
    } else {
        (bound - heads) / entry * 88
    };
    bound * section_copies_in_ram() + located + moves * 208 + edits * 96 + added * 144 + logged
}

/// The test-only hook that makes the budgets a run is given those of its chunks
/// (`SPIKKE_TEST_CHUNK_BUDGETS` in `src/engine/planning/`): the run adds on top of each budget
/// given what it keeps for the lists, to the RAM budget their reserve ([`list_reserve`]: the
/// `edgeTarget` sections as they may grow, twice on memory the GPU shares, and what a barrier
/// holds), and to the GPU budget the view buffers of the chunks those budgets give (the largest
/// view of a chunk's lists, doubled: [`largest_view`]), and fails when its chunks aren't those. So
/// a table of budgets (`TIERS`, …) forces its tier whatever the lists of the files it is used with.
/// Parts run together split what their reserves leave.
const CHUNK_BUDGETS: (&str, &str) = ("SPIKKE_TEST_CHUNK_BUDGETS", "1");

/// Runs the binary with `args` and extra environment variables, capturing its output. A job
/// (creating a file or running one) that names no model gets [`STILL_MODEL`]; pass
/// `--model built-in` for the built-in one (`create`, `run` and `sync NETWORK` take the model
/// from the network file). The budgets are those of the chunks: what a run keeps for its lists comes on top
/// ([`CHUNK_BUDGETS`]; [`spikke_as_given`] passes them as they are).
fn spikke(args: &[&str], env: &[(&str, &str)]) -> Output {
    spikke_as_given(args, &[env, &[CHUNK_BUDGETS]].concat())
}

/// [`spikke`] run from the working folder `folder`.
fn spikke_in(folder: &Path, args: &[&str], env: &[(&str, &str)]) -> Output {
    spikke_command(args, &[env, &[CHUNK_BUDGETS]].concat())
        .current_dir(folder)
        .output()
        .expect("spikke binary runs")
}

/// [`spikke`] with the budgets of `args` as they are.
fn spikke_as_given(args: &[&str], env: &[(&str, &str)]) -> Output {
    spikke_command(args, env)
        .output()
        .expect("spikke binary runs")
}

/// The binary with `args` and `env`, ready to run: see [`spikke`].
fn spikke_command(args: &[&str], env: &[(&str, &str)]) -> Command {
    let mut args: Vec<&str> = args.to_vec();
    let job = !matches!(
        args.first(),
        None | Some(
            &("info" | "monitor" | "key" | "digest" | "sync" | "create" | "run" | "--help" | "-h")
        )
    );
    match args.iter().position(|&arg| arg == "--model") {
        // The built-in model is the one used when no model is named.
        Some(at) if args.get(at + 1) == Some(&"built-in") => {
            args.drain(at..at + 2);
        }
        Some(_) => {}
        None if job => args.extend(["--model", STILL_MODEL]),
        None => {}
    }
    let mut command = Command::new(env!("CARGO_BIN_EXE_spikke"));
    command.args(args);
    command.env(STATE_DIR, state_dir());
    for (key, value) in env {
        command.env(key, value);
    }
    command
}

/// Where runs started by the tests keep their history, in place of the user's state directory.
const STATE_DIR: &str = "SPIKKE_STATE_DIR";

fn state_dir() -> std::path::PathBuf {
    std::env::temp_dir().join("spikke-test-state")
}

/// Bytes of a node record: a version byte, then 16 info bytes.
const NODE_BYTES: usize = 17;
/// Bytes of an edge record of a `SPACE` graph: a version byte, the target's position (a u16 for
/// each of the 3 dimensions), then 5 info bytes.
const EDGE_BYTES: usize = 12;
/// The space most tests use: 7 × 11 × 13 = 1001 nodes.
const SPACE: &str = "7x11x13";
const SPACE_NODES: usize = 1001;
/// Offset of the edge section of a `SPACE` graph file.
/// Size of the file header.
const HEADER: usize = 360;
const EDGE_OFFSET: usize = HEADER + NODE_BYTES * SPACE_NODES;
/// Offset of the inbox section of a `SPACE` graph file with 3 edges per node.
const INBOX_OFFSET: usize = EDGE_OFFSET + SPACE_NODES * 3 * EDGE_BYTES;
/// End of the inbox sections of a `SPACE` graph file with 3 edges per node and one inbox value
/// per node: the `edgeTarget` section follows.
const INBOX_END: usize = INBOX_OFFSET + SPACE_NODES * 4;
/// Length of the `edgeTarget` section of a whole `SPACE` file with 3 edges per node: the free
/// pointer, a head per node and an 18-byte entry for every edge (3 coordinates, the index
/// and the link).
const SPACE_TARGETS_BYTES: usize = 8 + 8 * SPACE_NODES + 3 * SPACE_NODES * 18;
/// Length of a `SPACE` graph file with 3 edges per node and one inbox value per node.
const SPACE_FILE_LEN: usize = INBOX_END + SPACE_TARGETS_BYTES;

/// Asserts that the `edgeTarget` section of a graph file of [`STILL_MODEL`] is, byte for byte,
/// the one `create` writes for [`still_lists`]: a run whose edges don't move must leave it so.
fn assert_still_lists(file: &[u8], label: &str) {
    assert_created_section(file, &still_lists(file), label);
}

/// The ticks node `node` counted (its first info byte), read from a whole graph file.
fn node_ticks(file: &[u8], node: usize) -> u8 {
    file[HEADER + NODE_BYTES * node + 1]
}

/// Asserts that every node record of a graph file of `nodes` nodes and `edges_per_node` edges
/// per node counts `ticks` ticks in its first info byte, and that every other byte of the
/// sections is zero (the version bytes too: a tick never writes one), as after `ticks` ticks of
/// [`STILL_MODEL`] over a new file.
fn assert_ticks(file: &[u8], nodes: usize, edges_per_node: usize, ticks: u8, label: &str) {
    let edge_offset = HEADER + NODE_BYTES * nodes;
    // The edge record size is in the header: it follows from the number of dimensions.
    let edge_bytes = u32::from_le_bytes(file[36..40].try_into().expect("4 bytes")) as usize;
    let channels = u32::from_le_bytes(file[68..72].try_into().expect("4 bytes")) as usize;
    let inbox_offset = edge_offset + nodes * edges_per_node * edge_bytes;
    let inbox_end = inbox_offset + nodes * channels * 4;
    assert_eq!(
        file.len(),
        inbox_end + targets_len(file),
        "{label}: file length"
    );
    assert!(
        file[inbox_offset..inbox_end].iter().all(|&b| b == 0),
        "{label}: inboxes"
    );
    assert_still_lists(file, label);
    for (node, record) in file[HEADER..edge_offset]
        .chunks_exact(NODE_BYTES)
        .enumerate()
    {
        assert_eq!(record[0], 0, "{label}: version of node {node}");
        assert_eq!(record[1], ticks, "{label}: ticks of node {node}");
        assert!(
            record[2..].iter().all(|&b| b == 0),
            "{label}: info of node {node}"
        );
    }
    assert!(
        file[edge_offset..inbox_offset].iter().all(|&b| b == 0),
        "{label}: edges"
    );
}

fn text(bytes: &[u8]) -> String {
    String::from_utf8_lossy(bytes).into_owned()
}

fn path_str(path: &Path) -> &str {
    path.to_str().expect("temp paths are UTF-8")
}

/// Asserts that the run succeeded and that its stdout contains `expected`.
fn assert_success_with(output: &Output, expected: &str) {
    let stdout = text(&output.stdout);
    assert!(
        output.status.success(),
        "exit {:?}\nstdout:\n{stdout}\nstderr:\n{}",
        output.status,
        text(&output.stderr)
    );
    assert!(
        stdout.contains(expected),
        "missing {expected:?} in:\n{stdout}"
    );
}

/// Asserts that the run failed and that its stderr contains `expected`.
fn assert_failure_with(output: &Output, expected: &str) {
    let stderr = text(&output.stderr);
    assert!(
        !output.status.success(),
        "should fail\nstdout:\n{}\nstderr:\n{stderr}",
        text(&output.stdout)
    );
    assert!(
        stderr.contains(expected),
        "missing {expected:?} in:\n{stderr}"
    );
}

const FILE_TIER: [&str; 4] = ["--gpu-budget", "6060", "--ram-budget", "16K"];

/// A tier a run is planned into: its name as the plan line prints it (`tier: gpu (RAM budget …`),
/// and the options that put the graphs of a test into it. Their budgets are those of the chunks:
/// [`spikke`] adds the `edgeTarget` sections a run keeps whole.
struct Tier {
    name: &'static str,
    options: &'static [&'static str],
}

/// The three tiers, with the budgets that put a `SPACE` graph of 3 edges per node (whole, or a
/// part of it) into each.
const TIERS: [Tier; 3] = [
    Tier {
        name: "gpu",
        options: &[],
    },
    Tier {
        name: "ram",
        options: &RAM_TIER,
    },
    Tier {
        name: "file",
        options: &FILE_TIER,
    },
];

impl Tier {
    /// `args`, then this tier's options.
    fn args<'a>(&self, args: &[&'a str]) -> Vec<&'a str> {
        let mut all = args.to_vec();
        all.extend(self.options);
        all
    }

    /// Asserts that the run printed this tier in its plan line, so a budget that stops forcing
    /// its tier fails the test instead of testing another tier.
    fn assert_in(&self, output: &Output) {
        let (stdout, line) = (text(&output.stdout), format!("tier: {}", self.name));
        assert!(
            stdout.contains(&line),
            "missing {line:?} in:\n{stdout}\nstderr:\n{}",
            text(&output.stderr)
        );
    }

    /// Asserts that each of the `parts` files run together was planned into this tier: every
    /// part prints a plan line of its own.
    fn assert_in_parts(&self, output: &Output, parts: usize) {
        let (stdout, line) = (text(&output.stdout), format!("tier: {}", self.name));
        assert_eq!(
            stdout.matches(&line).count(),
            parts,
            "{line:?} for every part in:\n{stdout}\nstderr:\n{}",
            text(&output.stderr)
        );
    }
}

/// Copies each of `files` beside it, its name followed by `.{suffix}`, and returns the copies.
fn copies(files: &[String], suffix: &str) -> Vec<String> {
    files
        .iter()
        .map(|file| {
            let copy = format!("{file}.{suffix}");
            fs::copy(file, &copy).expect("copy");
            copy
        })
        .collect()
}

/// The arguments of a run of the files `files` together with `more` after them.
fn together<'a>(files: &'a [String], more: &[&'a str]) -> Vec<&'a str> {
    let mut args: Vec<&str> = files.iter().map(String::as_str).collect();
    args.extend(more);
    args
}

#[test]
fn all_tiers_write_identical_files() {
    let dir = tempfile::tempdir().expect("tempdir");
    let a = dir.path().join("a.bin");
    let b = dir.path().join("b.bin");
    let c = dir.path().join("c.bin");

    let output = spikke(&[SPACE, "3", path_str(&a)], &[]);
    assert_success_with(&output, "tier: gpu");
    assert_success_with(&output, "1001 nodes (7x11x13 space) × 3 edges per node");
    let output = spikke(&[SPACE, "3", path_str(&b), "--gpu-budget", "6060"], &[]);
    assert_success_with(&output, "tier: ram");
    let mut args = vec![SPACE, "3", path_str(&c)];
    args.extend(FILE_TIER);
    let output = spikke(&args, &[]);
    assert_success_with(&output, "tier: file");

    let bytes_a = fs::read(&a).expect("read a");
    let bytes_b = fs::read(&b).expect("read b");
    let bytes_c = fs::read(&c).expect("read c");
    assert_eq!(bytes_a.len(), SPACE_FILE_LEN);
    // Each file is a network of its own: only the network id (bytes 72..80) may differ.
    let without_id = |bytes: &[u8]| [&bytes[..72], &bytes[80..]].concat();
    assert!(
        without_id(&bytes_a) == without_id(&bytes_b),
        "gpu and ram tier files differ"
    );
    assert!(
        without_id(&bytes_a) == without_id(&bytes_c),
        "gpu and file tier files differ"
    );
    assert_ne!(
        bytes_a[72..80],
        bytes_b[72..80],
        "two new networks share an id"
    );
    assert_eq!(bytes_a[12..16], [0, 0, 0, 0], "status must be complete");
    assert_success_with(&output, "nodes created (GPU time ");
    assert_ticks(&bytes_a, SPACE_NODES, 3, 0, "new file");
}

/// A new graph of a five-dimensional space (2310 nodes, 2 edges each) is the same in every tier,
/// and its header holds the five sizes and 1 for every dimension the space doesn't use.
#[test]
fn five_dimensional_space_in_every_tier() {
    let dir = tempfile::tempdir().expect("tempdir");
    let mut files = Vec::new();
    for tier in &TIERS {
        let out = dir.path().join(format!("{}.bin", tier.name));
        let args = tier.args(&["2x3x5x7x11", "2", path_str(&out), "--network", "7"]);
        let output = spikke(&args, &[]);
        assert_success_with(&output, "2310 nodes (2x3x5x7x11 space)");
        tier.assert_in(&output);
        files.push(fs::read(&out).expect("read"));
    }
    assert!(files[0] == files[1], "gpu and ram tier files differ");
    assert!(files[1] == files[2], "ram and file tier files differ");
    // The number of dimensions, then a size for each of them and 1 for the rest of the room.
    assert_eq!(&files[0][40..44], &[5, 0, 0, 0]);
    assert_eq!(
        &files[0][104..124],
        &[2, 0, 0, 0, 3, 0, 0, 0, 5, 0, 0, 0, 7, 0, 0, 0, 11, 0, 0, 0]
    );
    for size in files[0][124..HEADER].chunks_exact(4) {
        assert_eq!(size, &[1, 0, 0, 0], "a dimension the space doesn't use");
    }
    assert_ticks(&files[0], 2310, 2, 0, "5-D file");
}

/// Creates `SPACE` with 3 edges per node, wired at random by the built-in model, as network 5 in
/// each tier of `tiers`, and returns the files.
fn create_in_tiers(dir: &Path, space: &str, tiers: &[Tier]) -> Vec<Vec<u8>> {
    let mut files = Vec::new();
    for tier in tiers {
        let out = dir.join(format!("{space}.{}.bin", tier.name));
        let create = [space, "3", path_str(&out), "--model", "built-in"];
        let output = spikke(
            &tier.args(&[&create[..], &["--network", "5"]].concat()),
            &[],
        );
        assert_success_with(&output, "done:");
        tier.assert_in(&output);
        files.push(fs::read(&out).expect("read"));
    }
    files
}

/// Asserts that every list of a whole new file is the edges that lead to its node, by source
/// and then by index, that some node has several and some none, and that the files of every tier
/// are the same.
fn assert_lists_are_the_inverted_edges(files: &[Vec<u8>], entry_bytes: usize) {
    for file in files {
        let lists = lists_of(file);
        assert!(
            lists == inverted_edges(&[file]),
            "the lists aren't the edges by destination"
        );
        assert!(
            lists.iter().any(|list| list.len() > 1) && lists.iter().any(Vec::is_empty),
            "the built-in model wires at random"
        );
        let nodes = lists.len();
        assert_eq!(targets_len(file), 8 + 8 * nodes + 3 * nodes * entry_bytes);
    }
    assert!(files[1] == files[0], "the ram tier's file differs");
    assert!(files[2] == files[0], "the file tier's file differs");
}

/// `create` puts every edge of a new file in the list of the node it leads to, by its
/// source's index and then its own, in every tier: the same section in each.
#[test]
fn create_lists_every_edge_at_its_target_in_every_tier() {
    let dir = tempfile::tempdir().expect("tempdir");
    let files = create_in_tiers(dir.path(), SPACE, &TIERS);
    assert_lists_are_the_inverted_edges(&files, 18);
}

/// In a space of one dimension an entry takes 14 bytes, so most entries, and the links in them,
/// start inside a word; chunks of a few nodes (`SMALL_TIERS`) give the same lists.
#[test]
fn a_one_dimension_space_links_unaligned_entries_in_every_tier() {
    let dir = tempfile::tempdir().expect("tempdir");
    let files = create_in_tiers(dir.path(), "64", &SMALL_TIERS);
    assert_lists_are_the_inverted_edges(&files, 14);
}

/// Each part of a network lists the edges of the whole network that lead to its nodes, those
/// of the other parts too: the lists of the three parts of `SPACE`, put together, are those of
/// the whole network in one file, in every tier, and so is `spikke digest`, which covers them.
#[test]
fn parts_have_the_lists_of_the_whole_network_in_every_tier() {
    let dir = tempfile::tempdir().expect("tempdir");
    let whole = create_in_tiers(dir.path(), SPACE, &TIERS);
    for (tier, whole) in TIERS.iter().zip(&whole) {
        let whole_path = dir.path().join(format!("{SPACE}.{}.bin", tier.name));
        let mut paths: Vec<String> = Vec::new();
        let mut parts: Vec<Vec<u8>> = Vec::new();
        for shard in ["0/3", "1/3", "2/3"] {
            let out = dir
                .path()
                .join(format!("part{}.{}.bin", &shard[..1], tier.name));
            let create = [
                SPACE,
                "3",
                path_str(&out),
                "--model",
                "built-in",
                "--network",
            ];
            let create = [&create[..], &["5", "--shard", shard]].concat();
            let output = spikke(&tier.args(&create), &[]);
            assert_success_with(&output, "done:");
            tier.assert_in(&output);
            paths.push(path_str(&out).to_string());
            parts.push(fs::read(&out).expect("read part"));
        }
        let joined: Vec<Vec<(u64, u32)>> = parts.iter().flat_map(|part| lists_of(part)).collect();
        assert!(
            joined == lists_of(whole),
            "{}: the parts' lists aren't the whole network's",
            tier.name
        );
        let refs: Vec<&[u8]> = parts.iter().map(Vec::as_slice).collect();
        assert!(
            joined == inverted_edges(&refs),
            "{}: the lists aren't the edges by destination",
            tier.name
        );
        // Edges of other parts lead into each part.
        for (k, part) in parts.iter().enumerate() {
            let first = [0u64, 333, 667][k];
            let held = first..first + lists_of(part).len() as u64;
            assert!(
                lists_of(part)
                    .iter()
                    .flatten()
                    .any(|(source, _)| !held.contains(source)),
                "{}: no edge of another part leads into part {k}",
                tier.name
            );
        }
        let digest = |paths: &[&str]| {
            let output = spikke(&[&["digest"][..], paths].concat(), &[]);
            assert_success_with(&output, "at tick 0: ");
            text(&output.stdout)
        };
        let path_refs: Vec<&str> = paths.iter().map(String::as_str).collect();
        let of_whole = digest(&[path_str(&whole_path)]);
        assert_eq!(digest(&path_refs), of_whole, "{}: digest", tier.name);
        // The digest covers the lists: two entries that trade sources give another.
        let mut traded = whole.clone();
        let section = sections_end(&traded);
        let head = |file: &[u8], node: usize| {
            u64::from_le_bytes(file[section + 8 + 8 * node..][..8].try_into().expect("8")) as usize
        };
        let lists = lists_of(whole);
        let a = (0..SPACE_NODES)
            .find(|&n| !lists[n].is_empty())
            .expect("a list");
        let b = (a + 1..SPACE_NODES)
            .find(|&n| !lists[n].is_empty() && lists[n][0].0 != lists[a][0].0)
            .expect("another list");
        let (at_a, at_b) = (section + head(whole, a), section + head(whole, b));
        for k in 0..6 {
            traded.swap(at_a + k, at_b + k);
        }
        let traded_path = dir.path().join(format!("traded.{}.bin", tier.name));
        fs::write(&traded_path, &traded).expect("write");
        assert_ne!(
            digest(&[path_str(&traded_path)]),
            of_whole,
            "{}: the digest doesn't cover the lists",
            tier.name
        );
    }
}

/// One tick of [`INCOMING_MODEL`] in each tier: every node walks its list as `create` left it,
/// so word 0 of its info is the length of its list and word 1 the sum of its sources' coordinate
/// 0. The run leaves the lists as they were, and the files of the three tiers are the same.
#[test]
fn a_model_reads_its_incoming_lists_in_every_tier() {
    let dir = tempfile::tempdir().expect("tempdir");
    let mut files: Vec<Vec<u8>> = Vec::new();
    for tier in &TIERS {
        let g = dir.path().join(format!("{}.bin", tier.name));
        let create = [SPACE, "3", path_str(&g), "--model", INCOMING_MODEL];
        let create = [&create[..], &["--network", "1e"]].concat();
        assert_success_with(&spikke(&tier.args(&create), &[]), "done:");
        let output = spikke(&tier.args(&[path_str(&g), "--model", INCOMING_MODEL]), &[]);
        assert_overwrote(&output);
        tier.assert_in(&output);
        files.push(fs::read(&g).expect("read"));
    }
    let file = &files[0];
    let lists = lists_of(file);
    assert!(
        lists == inverted_edges(&[file]),
        "the lists aren't the edges by destination"
    );
    assert!(
        lists.iter().any(|list| list.len() > 1) && lists.iter().any(Vec::is_empty),
        "the model wires at random"
    );
    assert_created_section(file, &lists, "after a tick");
    let word = |node: usize, k: usize| {
        u32::from_le_bytes(
            file[HEADER + NODE_BYTES * node + 1 + 4 * k..][..4]
                .try_into()
                .expect("4"),
        )
    };
    for (node, list) in lists.iter().enumerate() {
        // Coordinate 0 of a source is its index modulo the size of dimension 0, 7.
        let sum: u64 = list.iter().map(|(source, _)| source % 7).sum();
        assert_eq!(
            word(node, 0) as usize,
            list.len(),
            "length of the list of node {node}"
        );
        assert_eq!(u64::from(word(node, 1)), sum, "sources of node {node}");
    }
    assert!(files[1] == files[0], "the ram tier's file differs");
    assert!(files[2] == files[0], "the file tier's file differs");
}

/// A run refuses a file whose `edgeTarget` section is damaged, in every tier: the head of node
/// 0's list leads to the byte just past the section's end, or the first entry of that list has a
/// source at coordinate 7 of a dimension of size 7, a section whole in its links that no barrier
/// could look an edge up in. The error names the section and the damage, and the file is
/// unchanged byte for byte. The lists are read before the run is planned (the plan follows from
/// them), so the run is refused before it prints a tier: the tiers' budgets only check that they
/// don't change the refusal.
#[test]
fn refuses_a_file_whose_lists_are_damaged() {
    let dir = tempfile::tempdir().expect("tempdir");
    let g = dir.path().join("g.bin");
    let created = create_graph(&g);
    let (section, past) = (sections_end(&created), targets_len(&created) as u64);
    let mut past_the_end = created.clone();
    past_the_end[section + 8..section + 16].copy_from_slice(&past.to_le_bytes());
    let first = u64::from_le_bytes(created[section + 8..section + 16].try_into().expect("8"));
    let mut outside = created.clone();
    let at = section + first as usize;
    outside[at..at + 2].copy_from_slice(&7u16.to_le_bytes());
    let cases = [
        (
            past_the_end,
            format!("the list of node 0 has a link to byte {past}"),
        ),
        (
            outside,
            format!(
                "the entry at byte {first}, in the list of node 0, has a source outside the space"
            ),
        ),
    ];
    for (damaged, error) in cases {
        fs::write(&g, &damaged).expect("write");
        for tier in &TIERS {
            let output = spikke(&tier.args(&[path_str(&g)]), &[]);
            assert!(
                !text(&output.stdout).contains("tier: "),
                "{}: a damaged file was planned",
                tier.name
            );
            assert_failure_with(&output, "its edgeTarget section is damaged");
            assert_failure_with(&output, &error);
            assert!(
                fs::read(&g).expect("read") == damaged,
                "{}: the refused file changed",
                tier.name
            );
        }
    }
}

/// A run keeps its `edgeTarget` section whole in RAM, with room for it to double as edges
/// move, and on the GPU only the lists of the chunk it runs (a view), with room for them to
/// double too: the RAM budget holds the lists' reserve before the chunks (the section as it may
/// grow, and what a barrier holds of it: [`list_reserve`]), and the GPU budget twice the largest
/// view of a chunk's lists ([`largest_view`]) with the chunks. The budgets of each tier of
/// [`TIERS`] with those added for the lists of the `SPACE` file (the views of chunks of 60 nodes,
/// which 6060 bytes hold) put the run in that tier, in 17 chunks in the `ram` and `file` tiers. Every edge of
/// [`STILL_MODEL`] leads to node 0, so the view of every chunk holds the list of all of them: the
/// `ram` tier's GPU budget alone is refused, naming the doubled view of one node's lists and the
/// 101 GPU bytes of the node, and so is the RAM budget of the `file` tier alone. Parts run
/// together share what their sections' reserves leave of the RAM budget, and each has the views
/// of its chunks on top of its share of the GPU budget: the `ram` tier's GPU budget for each
/// part's chunks, and their views, put all three in that tier, and a RAM budget below the
/// reserves together is refused. A refused run writes nothing. The `gpu` tier's
/// budgets are the defaults, which hold the reserves: nothing there is refused.
#[test]
fn a_run_plans_its_chunks_in_the_budgets_less_its_lists() {
    let dir = tempfile::tempdir().expect("tempdir");
    let g = dir.path().join("g.bin");
    let bytes = create_graph(&g);
    assert_eq!(targets_len(&bytes), SPACE_TARGETS_BYTES);
    // The lists' reserve; in RAM on shared memory, its views too.
    let reserve = list_reserve(&bytes, 0, false, Barriers::Process) as usize;
    let copies = section_copies_in_ram() as usize;
    let views = |file: &[u8], nodes: usize| SECTION_RESERVE as usize * largest_view(file, nodes);
    let with_lists = |options: &[&str]| -> Vec<String> {
        let mut given: Vec<String> = vec![path_str(&g).to_string()];
        for pair in options.chunks(2) {
            let size = match pair[1] {
                "16K" => 16 << 10,
                other => other.parse::<usize>().expect("bytes"),
            };
            let extra = if pair[0] == "--ram-budget" {
                reserve
            } else {
                views(&bytes, 60)
            };
            given.extend([pair[0].to_string(), (size + extra).to_string()]);
        }
        given
    };
    for tier in &TIERS {
        let args = with_lists(tier.options);
        let args: Vec<&str> = args.iter().map(String::as_str).collect();
        let output = spikke_as_given(&args, &[]);
        assert_overwrote(&output);
        tier.assert_in(&output);
        if !tier.options.is_empty() {
            assert_success_with(&output, " 17 chunks");
            assert_success_with(&output, "lists: the GPU holds a chunk's");
        }
    }
    // Every edge of [`STILL_MODEL`] leads to node 0, whose list is all of them: the view of
    // any chunk holds it.
    assert_eq!(views(&bytes, 1), 2 * (8 + 8 + 3 * SPACE_NODES * 18));
    let before = fs::read(&g).expect("read");
    let output = spikke_as_given(&[path_str(&g), "--gpu-budget", "6060"], &[]);
    assert_failure_with(
        &output,
        &format!(
            "the incoming lists of one node and room for them to double, on the GPU with its \
             chunk, and one node need {} + 101 bytes, more than the GPU budget of 6060 (pass \
             --gpu-budget)",
            views(&bytes, 1)
        ),
    );
    let gpu = (6060 + views(&bytes, 60)).to_string();
    let output = spikke_as_given(
        &[path_str(&g), "--gpu-budget", &gpu, "--ram-budget", "16K"],
        &[],
    );
    let copy = if copies == 2 {
        " (its GPU copy is RAM too)"
    } else {
        ""
    };
    assert_failure_with(
        &output,
        &format!(
            "the edgeTarget section, room for it to double and what a barrier holds of it, \
             kept in RAM for the run, need {reserve} bytes of host memory{copy}, more than the RAM \
             budget of 16384"
        ),
    );
    assert!(fs::read(&g).expect("read") == before, "a refused run wrote");

    let (_, parts) = create_whole_and_parts(dir.path(), STILL_MODEL, "b0");
    let before: Vec<Vec<u8>> = parts
        .iter()
        .map(|part| fs::read(part).expect("read"))
        .collect();
    let reserves: u64 = before
        .iter()
        .map(|part| list_reserve(part, 0, false, Barriers::Process))
        .sum();
    let short = (reserves - 1).to_string();
    let output = spikke_as_given(&together(&parts, &["--ram-budget", &short]), &[]);
    assert_failure_with(
        &output,
        &format!(
            "the edgeTarget sections of the parts, room for them to double and what a barrier \
             holds of them, kept in RAM for the run, need {reserves} bytes, more than the budget \
             of {short} (pass --ram-budget)"
        ),
    );
    for (part, before) in parts.iter().zip(&before) {
        assert!(
            fs::read(part).expect("read") == *before,
            "{part}: a refused run wrote"
        );
    }
    // The `ram` tier's GPU budget for each part's chunks, and the views of those chunks.
    let part_views: usize = before.iter().map(|part| views(part, 60)).sum();
    let gpu = (3 * 6060 + part_views).to_string();
    let output = spikke_as_given(&together(&parts, &["--gpu-budget", &gpu]), &[]);
    TIERS[1].assert_in_parts(&output, 3);
    assert_success_with(&output, "3 parts overwritten");
    for part in &parts {
        let bytes = fs::read(part).expect("read");
        let nodes = u64::from_le_bytes(bytes[16..24].try_into().expect("8 bytes")) as usize;
        assert_ticks(&bytes, nodes, 3, 1, part);
    }
}

/// Makes the `edgeTarget` section of the graph file at `path` `bytes` long, as its header
/// says, by lengthening the file: a hole the file system keeps sparse, so a section of any length
/// costs nothing to make. Only the header and the length change: the free pointer still says
/// the old length, so a run that read the section would refuse it as damaged. `bytes` must be
/// the heads and whole entries, as the header is checked for.
fn with_section_of(path: &str, bytes: u64) {
    let file_bytes = fs::read(path).expect("read");
    let start = sections_end(&file_bytes) as u64;
    let file = fs::OpenOptions::new()
        .write(true)
        .open(path)
        .expect("open for writing");
    std::os::unix::fs::FileExt::write_all_at(&file, &bytes.to_le_bytes(), 52)
        .expect("write the length");
    file.set_len(start + bytes).expect("lengthen the file");
}

/// A run refuses lists whose reserve ([`list_reserve`]: the section as it may grow, and what a
/// barrier holds of it) passes the RAM budget from the length its header gives, before it reads
/// them: a section larger than the machine's memory is never read whole into it first. A file of
/// shard 0 of the `SPACE` network whose header says its section is about 256 MiB long
/// ([`with_section_of`]: the rest a sparse hole), run with `--ram-budget 16M`, is refused with
/// the plan's message, naming its reserve; so are the three parts of the network run together,
/// that file one of them, with the parts' message and their reserves together, and the file as a
/// replica of a run, with a replica's reserve (its log's batches too). That
/// the refusal comes before the section is read is shown by the section itself: its free pointer
/// doesn't match its length, so a run that read it would fail with "its edgeTarget section is
/// damaged" (as a run did before the check), and none of the three does. Every file is left as it
/// was.
/// `create` builds the `edgeTarget` section in RAM, and a whole network's is known before any
/// GPU work: a RAM budget below it is refused with the run's advice, before a plan is printed,
/// and no file is written. A budget that holds the section and the chunks creates the file, and
/// warns that a run of it keeps more for its lists than that budget, which a run then refuses.
#[test]
fn create_refuses_lists_past_the_ram_budget_before_any_gpu_work() {
    let dir = tempfile::tempdir().expect("tempdir");
    let out = dir.path().join("g.bin");
    let out_str = path_str(&out);
    // Every edge of a whole network leads into the file: the heads of its 1001 nodes and an
    // entry of 2·3 + 12 bytes for each of its 3003 edges.
    let section: u64 = 8 + 8 * 1001 + 3003 * 18;
    assert_eq!(section, 62_070);

    let below = (section - 1).to_string();
    let output = spikke_as_given(&[SPACE, "3", out_str, "--ram-budget", &below], &[]);
    assert_failure_with(
        &output,
        &format!(
            "the edgeTarget section of the new file, built in RAM, needs {section} bytes of \
             host memory, more than the RAM budget of {below} (pass --ram-budget, or split the \
             network into shards with --shard)"
        ),
    );
    let stdout = text(&output.stdout);
    assert!(
        !stdout.contains("tier:"),
        "refused before a plan was printed:\n{stdout}"
    );
    assert!(!out.exists(), "no file is written");

    // A budget that holds the section and the chunks creates the file, and warns that a run of
    // it keeps more for its lists than that budget.
    let output = spikke_as_given(&[SPACE, "3", out_str, "--ram-budget", "200000"], &[]);
    assert_success_with(&output, "WARNING: a run of");
    let bytes = fs::read(&out).expect("read");
    assert_eq!(targets_len(&bytes) as u64, section);
    let reserve = list_reserve(&bytes, 0, false, Barriers::Process);
    assert!(reserve > 200_000, "the warning is due: {reserve}");
    assert!(
        text(&output.stdout).contains("more than the RAM budget of 200.0 KB"),
        "{}",
        text(&output.stdout)
    );
    let output = spikke_as_given(&[out_str, "--ticks", "1", "--ram-budget", "200000"], &[]);
    assert_failure_with(&output, &format!("need {reserve} bytes of host memory"));
}

#[test]
fn lists_past_the_ram_budget_are_refused_before_they_are_read() {
    let dir = tempfile::tempdir().expect("tempdir");
    let run = TestRun::new(dir.path(), STILL_MODEL, "c9", [1, 1, 1], "");
    let parts = run.files_of("a");
    let large = run.replica("0a");
    // The heads of its 333 nodes and whole entries of 18 bytes, as a header must say.
    let heads: u64 = 8 + 8 * 333;
    let section = heads + ((256 << 20) - heads) / 18 * 18;
    with_section_of(&large.file, section);
    let before: Vec<Vec<u8>> = parts
        .iter()
        .map(|part| fs::read(part).expect("read"))
        .collect();
    assert_eq!(targets_len(&before[0]) as u64, section);
    let copies = section_copies_in_ram();
    let copy = if copies == 2 {
        " (its GPU copy is RAM too)"
    } else {
        ""
    };
    let refused = |output: &Output, expected: &str, case: &str| {
        assert_failure_with(output, expected);
        assert!(
            !text(&output.stderr).contains("damaged"),
            "{case}: the section was read before the refusal"
        );
    };
    let budget = ["--ram-budget", "16M"];

    let reserve = list_reserve(&before[0], 0, false, Barriers::Process);
    let output = spikke_as_given(
        &[&[&large.file[..], "--ticks", "1"][..], &budget].concat(),
        &[],
    );
    refused(
        &output,
        &format!(
            "the edgeTarget section, room for it to double and what a barrier holds of it, \
             kept in RAM for the run, need {reserve} bytes of host memory{copy}, more than the \
             RAM budget of 16777216 (pass --ram-budget, or split the network into shards with \
             --shard)"
        ),
        "one file",
    );

    let reserves: u64 = before
        .iter()
        .map(|part| list_reserve(part, 0, false, Barriers::Process))
        .sum();
    let output = spikke_as_given(
        &together(&parts, &[&["--ticks", "1"][..], &budget].concat()),
        &[],
    );
    refused(
        &output,
        &format!(
            "the edgeTarget sections of the parts, room for them to double and what a barrier \
             holds of them, kept in RAM for the run, need {reserves} bytes, more than the budget \
             of 16777216 (pass --ram-budget)"
        ),
        "parts together",
    );

    let as_replica = [
        "run",
        &run.network[..],
        "--replica",
        &large.name,
        "--ticks",
        "1",
        "--ram-budget",
        "16M",
    ];
    let output = spikke_as_given(&as_replica, &[]);
    // The network file sets no log: a replica keeps 4 ticks.
    let replica = Barriers::Replica { shards: 3, log: 4 };
    let reserve = list_reserve(&before[0], 0, false, replica);
    refused(
        &output,
        &format!(
            "of the last 4 ticks (the network file's log), kept in RAM for the run, need \
             {reserve} bytes of host memory{copy}, more than the RAM budget of 16777216 (pass \
             --ram-budget, or set a shorter log in the network file)"
        ),
        "a replica",
    );
    for (part, before) in parts.iter().zip(&before) {
        assert!(
            fs::read(part).expect("read") == *before,
            "{part}: a refused run wrote"
        );
    }
}

/// The GPU holds only the lists of the chunk it runs (a view), not the whole `edgeTarget`
/// section: a `SPACE` network of [`INCOMING_MODEL`], whose nodes read their lists in every tick
/// and whose edges lead anywhere (lists of uneven lengths), runs 3 ticks with a GPU budget of
/// 16 KiB, less than its 62 070-byte section and room for it to double, which a run had to hold
/// on the GPU before: in the `ram` tier, and in the `file` tier with a RAM budget of 16 KiB besides
/// the lists' reserve in RAM ([`list_reserve`]). Both give the bytes of the run of
/// the same file in the `gpu` tier, whose one chunk is the whole network, and every node read
/// its whole list.
#[test]
fn the_gpu_holds_only_the_lists_of_a_chunk() {
    let dir = tempfile::tempdir().expect("tempdir");
    let created = path_str(&dir.path().join("created.bin")).to_string();
    let create = [
        SPACE,
        "3",
        &created,
        "--model",
        INCOMING_MODEL,
        "--network",
        "1f",
    ];
    assert_success_with(&spikke(&create, &[]), "done:");
    let doubled = SECTION_RESERVE as usize * SPACE_TARGETS_BYTES;
    assert!(
        16 << 10 < doubled,
        "the section, doubled, passes the GPU budget"
    );
    let reserve = list_reserve(
        &fs::read(&created).expect("read"),
        0,
        false,
        Barriers::Process,
    );
    let ram = ((16 << 10) + reserve).to_string();
    let cases: [(&str, Vec<&str>); 3] = [
        ("gpu", vec![]),
        ("ram", vec!["--gpu-budget", "16K"]),
        ("file", vec!["--gpu-budget", "16K", "--ram-budget", &ram]),
    ];
    let mut files: Vec<Vec<u8>> = Vec::new();
    for (name, options) in &cases {
        let file = copies(std::slice::from_ref(&created), name);
        let run = [&file[0][..], "--model", INCOMING_MODEL, "--ticks", "3"];
        let output = spikke_as_given(&[&run[..], options].concat(), &[]);
        assert_success_with(&output, "3 ticks, now at tick 3");
        assert_success_with(&output, &format!("tier: {name} ("));
        files.push(fs::read(&file[0]).expect("read"));
    }
    let lists = lists_of(&files[0]);
    assert!(
        lists.iter().any(|list| list.len() > 3) && lists.iter().any(Vec::is_empty),
        "the lists are of uneven lengths"
    );
    for (node, list) in lists.iter().enumerate() {
        assert_eq!(
            info_word(&files[0], node, 0) as usize,
            list.len(),
            "length of the list of node {node}"
        );
    }
    assert!(files[1] == files[0], "the ram tier's file differs");
    assert!(files[2] == files[0], "the file tier's file differs");
}

#[test]
fn refuses_bad_space() {
    let dir = tempfile::tempdir().expect("tempdir");
    let out = dir.path().join("g.bin");
    for (space, expected) in [
        ("7x0", "outside 1..=65536"),
        ("70000", "outside 1..=65536"),
        // 65 sizes: more than a network of fewer than 2^64 nodes can use.
        (&["2"; 65].join("x")[..], "63 dimensions"),
        // 64 dimensions of 2 points are 2^64 nodes.
        (&["2"; 64].join("x")[..], "2^64 nodes or more"),
        ("65536x65536x65536x65536", "2^64 nodes or more"),
        ("7*11", "joined by 'x'"),
    ] {
        assert_failure_with(&spikke(&[space, "3", path_str(&out)], &[]), expected);
        assert!(!out.exists(), "{space}: a refused run created a file");
    }
}

#[test]
fn unknown_adapter_creates_nothing() {
    let dir = tempfile::tempdir().expect("tempdir");
    let out = dir.path().join("g.bin");
    let output = spikke(
        &["10", "2", path_str(&out), "--adapter", "no-such-gpu-xyz"],
        &[],
    );
    assert_failure_with(&output, "no adapter matches \"no-such-gpu-xyz\"");
    assert!(!out.exists(), "a refused run created {}", out.display());
}

/// `--adapter` picks the adapter whose `spikke info` line it names, in every tier.
#[test]
fn selected_adapter_is_used() {
    let info = spikke(&["info"], &[]);
    assert_success_with(&info, "Adapter 0: ");
    let stdout = text(&info.stdout);
    let line = stdout
        .lines()
        .find_map(|line| line.strip_prefix("Adapter 0: "))
        .expect("info lists adapter 0");
    let dir = tempfile::tempdir().expect("tempdir");
    for tier in &TIERS {
        let out = dir.path().join(format!("{}.bin", tier.name));
        let output = spikke(
            &tier.args(&[SPACE, "3", path_str(&out), "--adapter", line]),
            &[],
        );
        assert_success_with(&output, &format!("Using {line}"));
        tier.assert_in(&output);
    }
}

#[test]
fn refuses_existing_out() {
    let dir = tempfile::tempdir().expect("tempdir");
    let a = dir.path().join("a.bin");
    assert_success_with(&spikke(&[SPACE, "3", path_str(&a)], &[]), "done:");
    let before = fs::read(&a).expect("read");

    let output = spikke(&["10", "2", path_str(&a)], &[]);
    assert_failure_with(&output, "exists");
    assert!(
        fs::read(&a).expect("read") == before,
        "existing file changed"
    );
}

#[test]
fn refuses_out_in_missing_folder() {
    let dir = tempfile::tempdir().expect("tempdir");
    let missing = dir.path().join("nope");
    let out = missing.join("a.bin");

    let output = spikke(&[SPACE, "3", path_str(&out)], &[]);
    assert_failure_with(&output, "doesn't exist");
    assert!(!missing.exists(), "folder was created");
}

#[test]
fn refuses_new_out_without_disk_space() {
    let dir = tempfile::tempdir().expect("tempdir");
    let out = dir.path().join("n.bin");

    let output = spikke(
        &["1000", "3", path_str(&out)],
        &[("SPIKKE_TEST_FREE_DISK_BYTES", "10")],
    );
    assert_failure_with(&output, "free on its disk");
    assert!(!out.exists(), "file was created");
}

/// A Ctrl-C while a new file is being written removes it: in the file tier, which writes each
/// chunk as it fills it (step 3 of 17), and in the ram tier, which writes them all after the last
/// is filled (step 19: 17 filled, 2 written). The gpu tier writes its one chunk in one step, so
/// a Ctrl-C comes before it (`interrupt_while_processing_new_file_writes_nothing`) or after it
/// (`interrupt_after_last_chunk_keeps_new_file`).
#[test]
fn interrupted_new_file_is_removed() {
    let dir = tempfile::tempdir().expect("tempdir");
    for (tier, step) in [(&TIERS[1], "19"), (&TIERS[2], "3")] {
        let out = dir.path().join(format!("{}.bin", tier.name));
        let args = tier.args(&[SPACE, "3", path_str(&out)]);
        let output = spikke(&args, &[("SPIKKE_TEST_INTERRUPT_AFTER_CHUNKS", step)]);
        tier.assert_in(&output);
        assert_failure_with(&output, "was not created");
        assert!(
            !out.exists(),
            "{}: interrupted file was left behind",
            tier.name
        );
    }
}

/// Creates a `SPACE` graph with 3 edges per node at `path` (GPU tier) and returns its bytes.
fn create_graph(path: &Path) -> Vec<u8> {
    assert_success_with(&spikke(&[SPACE, "3", path_str(path)], &[]), "done:");
    fs::read(path).expect("read new graph")
}

/// Asserts that the in-place run succeeded and printed the overwrite warning.
fn assert_overwrote(output: &Output) {
    assert_success_with(output, "overwritten in");
    let stderr = text(&output.stderr);
    assert!(
        stderr.contains("WARNING: ") && stderr.contains("being overwritten"),
        "missing overwrite warning in:\n{stderr}"
    );
}

/// Runs of one file in place, one in each tier one after the other, each count one tick in every
/// node and in the header, and leave the file complete.
#[test]
fn processing_in_place_counts_runs_across_tiers() {
    let dir = tempfile::tempdir().expect("tempdir");
    let g = dir.path().join("g.bin");
    create_graph(&g);

    for tier in &TIERS {
        let output = spikke(&tier.args(&[path_str(&g)]), &[]);
        assert_overwrote(&output);
        tier.assert_in(&output);
    }

    let bytes = fs::read(&g).expect("read");
    assert_ticks(&bytes, SPACE_NODES, 3, 3, "after three runs in place");
    assert_eq!(bytes[80..88], 3u64.to_le_bytes(), "tick count");
    assert_eq!(bytes[12..16], [0, 0, 0, 0], "status must be complete");
}

/// Pattern for byte `k` of the node and edge sections; it takes every value, 255 included (a
/// count that wraps to 0).
fn pattern_byte(k: usize) -> u8 {
    (k.wrapping_mul(31).wrapping_add(7) % 256) as u8
}

/// The sections of a `SPACE` graph file made of [`pattern_byte`], `len` bytes from the end of
/// the header on, except where each edge leads: that stays at the position 0 that
/// [`STILL_MODEL`] gives, since a tick brings a destination outside the space back into it.
fn pattern(len: usize) -> Vec<u8> {
    let mut bytes: Vec<u8> = (0..len).map(pattern_byte).collect();
    let edges = &mut bytes[EDGE_OFFSET - HEADER..INBOX_OFFSET - HEADER];
    for record in edges.chunks_exact_mut(EDGE_BYTES) {
        record[1..7].fill(0);
    }
    bytes
}

/// Rewrites the sections of a `SPACE` graph file with [`pattern`], so a run that drops or
/// misplaces any byte is caught.
fn fill_with_pattern(bytes: &mut [u8]) {
    bytes[HEADER..INBOX_END].copy_from_slice(&pattern(INBOX_END - HEADER));
}

/// Asserts that one tick over a [`fill_with_pattern`] file incremented the first info byte of
/// every node and kept every other byte of the nodes and the edges, the version bytes too. The inboxes were read, and hold what
/// was sent in the tick: nothing.
fn assert_pattern_processed_once(bytes: &[u8], label: &str) {
    assert_eq!(
        bytes[12..16],
        [0, 0, 0, 0],
        "{label}: status must be complete"
    );
    assert_created_section(bytes, &inverted_edges(&[bytes]), label);
    let mut expected = pattern(INBOX_END - HEADER);
    for record in expected[..EDGE_OFFSET - HEADER].chunks_exact_mut(NODE_BYTES) {
        record[1] = record[1].wrapping_add(1);
    }
    expected[INBOX_OFFSET - HEADER..].fill(0);
    for (k, (&got, &want)) in bytes[HEADER..INBOX_END].iter().zip(&expected).enumerate() {
        assert_eq!(got, want, "{label}: byte {k} of the sections");
    }
}

#[test]
fn processing_in_place_counts_ticks_and_keeps_data_in_every_tier() {
    let dir = tempfile::tempdir().expect("tempdir");
    let g = dir.path().join("g.bin");
    let mut pattern = create_graph(&g);
    fill_with_pattern(&mut pattern);

    let tiers: [(&str, &[&str]); 5] = [
        ("tier: gpu", &[]),
        ("tier: ram", &["--gpu-budget", "6060"]),
        ("tier: file", &FILE_TIER),
        // One node per chunk: every chunk's 17 node bytes are padded on upload.
        ("tier: ram", &["--gpu-budget", "101"]),
        ("tier: file", &["--gpu-budget", "101", "--ram-budget", "1K"]),
    ];
    for (tier, options) in tiers {
        fs::write(&g, &pattern).expect("write pattern");
        let mut args = vec![path_str(&g)];
        args.extend(options);
        let output = spikke(&args, &[]);
        assert_overwrote(&output);
        assert!(text(&output.stdout).contains(tier), "expected {tier}");
        let label = format!("{tier} {options:?}");
        assert_pattern_processed_once(&fs::read(&g).expect("read"), &label);
    }
}

#[test]
fn refuses_damaged_files() {
    let dir = tempfile::tempdir().expect("tempdir");
    let g = dir.path().join("g.bin");
    let good = create_graph(&g);

    let damaged: [(&str, Vec<u8>); 9] = [
        ("truncated or damaged", good[..good.len() - 1].to_vec()),
        ("unsupported graph file version 1", {
            let mut bytes = good.clone();
            bytes[8] = 1;
            bytes
        }),
        ("its dimensions don't make a space of 1001 nodes", {
            let mut bytes = good.clone();
            bytes[40] = 8; // 8 × 11 × 13 = 1144 nodes
            bytes
        }),
        ("not a spikke graph file", {
            let mut bytes = good.clone();
            bytes[0..8].copy_from_slice(b"NOTSPIKE");
            bytes
        }),
        ("interrupted while writing this file", {
            let mut bytes = good.clone();
            bytes[12] = 1;
            bytes
        }),
        // A file of version 7 has the same header but no section: its version is what is refused.
        ("unsupported graph file version 7", {
            let mut bytes = good.clone();
            bytes[8] = 7;
            bytes[52..60].fill(0);
            bytes.truncate(good.len() - SPACE_TARGETS_BYTES);
            bytes
        }),
        // A file of version 8 keeps its channels where version 9 keeps the file's first node.
        ("unsupported graph file version 8", {
            let mut bytes = good.clone();
            bytes[8] = 8;
            bytes[68..72].fill(0);
            bytes[88..96].copy_from_slice(&1u64.to_le_bytes());
            bytes
        }),
        // The whole network starts at node 0, and this header says node 1.
        ("1001 nodes from node 1", {
            let mut bytes = good.clone();
            bytes[88] = 1;
            bytes
        }),
        // The section's length is off by one: not the heads and whole entries.
        ("the edgeTarget section is 62071 bytes", {
            let mut bytes = good.clone();
            bytes[52..60].copy_from_slice(&(SPACE_TARGETS_BYTES as u64 + 1).to_le_bytes());
            bytes
        }),
    ];
    for (expected, bytes) in damaged {
        fs::write(&g, &bytes).expect("write damaged file");
        assert_failure_with(&spikke(&[path_str(&g)], &[]), expected);
        assert!(
            fs::read(&g).expect("read") == bytes,
            "{expected}: file changed"
        );
    }
}

/// A run in place needs the file's length free, and what its `edgeTarget` section may grow by
/// in the run: its room (the section again) and the entries one barrier past it may append (one
/// for every edge). A disk with less is refused unless `--allow-low-disk`, and one with
/// exactly that much runs; the parts of a network run together are refused on their lengths
/// alone too.
#[test]
fn refuses_low_disk_unless_allowed() {
    let dir = tempfile::tempdir().expect("tempdir");
    let g = dir.path().join("g.bin");
    let before = create_graph(&g);
    let low_disk = [("SPIKKE_TEST_FREE_DISK_BYTES", "10")];

    let output = spikke(&[path_str(&g)], &low_disk);
    assert_failure_with(&output, "--allow-low-disk");
    assert_failure_with(&output, "free to be overwritten safely");
    assert!(fs::read(&g).expect("read") == before, "file changed");

    // The file's length alone isn't enough: the lists may grow in the run.
    let needed = before.len() + targets_len(&before) + SPACE_NODES * 3 * 18;
    let short = (needed - 1).to_string();
    let output = spikke(
        &[path_str(&g)],
        &[("SPIKKE_TEST_FREE_DISK_BYTES", &before.len().to_string())],
    );
    assert_failure_with(&output, "its incoming lists (edgeTarget) grown");
    let output = spikke(&[path_str(&g)], &[("SPIKKE_TEST_FREE_DISK_BYTES", &short)]);
    assert_failure_with(&output, "free to be overwritten safely");
    assert!(fs::read(&g).expect("read") == before, "file changed");
    let output = spikke(
        &[path_str(&g)],
        &[("SPIKKE_TEST_FREE_DISK_BYTES", &needed.to_string())],
    );
    assert_overwrote(&output);

    // So are the parts of a network run together, each on its own disk's free space.
    let parts: Vec<String> = ["p0.bin", "p1.bin"]
        .iter()
        .map(|name| path_str(&dir.path().join(name)).to_owned())
        .collect();
    for (at, part) in parts.iter().enumerate() {
        let shard = format!("{at}/2");
        assert_success_with(
            &spikke(
                &[SPACE, "3", part, "--shard", &shard, "--network", "9"],
                &[],
            ),
            "done:",
        );
    }
    let longest = parts
        .iter()
        .map(|part| fs::metadata(part).expect("metadata").len())
        .max()
        .expect("two parts");
    let output = spikke(
        &together(&parts, &["--ticks", "1"]),
        &[("SPIKKE_TEST_FREE_DISK_BYTES", &longest.to_string())],
    );
    assert_failure_with(&output, "its incoming lists (edgeTarget) grown");

    let output = spikke(&[path_str(&g), "--allow-low-disk"], &low_disk);
    assert_overwrote(&output);
    let stderr = text(&output.stderr);
    assert!(stderr.contains("disk may also fill up"), "{stderr}");
}

#[test]
fn refuses_read_only_file() {
    use std::os::unix::fs::PermissionsExt;

    let dir = tempfile::tempdir().expect("tempdir");
    let g = dir.path().join("g.bin");
    let before = create_graph(&g);
    fs::set_permissions(&g, fs::Permissions::from_mode(0o444)).expect("chmod");
    if fs::OpenOptions::new().write(true).open(&g).is_ok() {
        // Running as root: permissions don't stop writes, so there is nothing to test.
        return;
    }

    let output = spikke(&[path_str(&g)], &[]);
    assert_failure_with(&output, "opening ");
    assert_failure_with(&output, "g.bin: Permission denied");
    assert!(fs::read(&g).expect("read") == before, "file changed");
}

/// A Ctrl-C while ticks run ends the run after the tick it came in, in every tier: the file is
/// complete, every node counts that many ticks, and the file runs on from there.
#[test]
fn ctrl_c_ends_a_run_at_the_end_of_the_tick_it_came_in() {
    let dir = tempfile::tempdir().expect("tempdir");
    // The file tier counts 17 chunk steps a tick: step 20 is inside the second tick, where the
    // file is partly a tick ahead. The ram tier's step 1 is inside the first; the gpu tier's one
    // chunk is a step of each tick, so its step 2 is the second tick.
    for (tier, step, reached) in [
        (&TIERS[0], "2", 2u8),
        (&TIERS[1], "1", 1u8),
        (&TIERS[2], "20", 2u8),
    ] {
        let g = dir.path().join(format!("{}.bin", tier.name));
        create_graph(&g);
        let args = tier.args(&[path_str(&g), "--ticks", "3"]);
        let output = spikke(&args, &[("SPIKKE_TEST_INTERRUPT_AFTER_CHUNKS", step)]);
        tier.assert_in(&output);
        assert_success_with(
            &output,
            &format!("stopped by Ctrl-C after {reached} of 3 ticks"),
        );
        assert_success_with(&output, &format!("now at tick {reached},"));
        let bytes = fs::read(&g).expect("read");
        assert_complete_after_runs(&bytes, reached);
        assert_eq!(
            bytes[80..88],
            u64::from(reached).to_le_bytes(),
            "tick count"
        );
        // The file runs on from there.
        assert_success_with(&spikke(&[path_str(&g)], &[]), "done:");
    }
}

/// A Ctrl-C while the three parts of a network run together ends every part with the same tick,
/// in every tier: together they are then the whole network after that many ticks.
#[test]
fn ctrl_c_ends_shards_run_together_at_the_same_tick() {
    let dir = tempfile::tempdir().expect("tempdir");
    let (whole, parts) = create_whole_and_parts(dir.path(), RING_MODEL, "c9");
    let run = [&whole[..], "--ticks", "2", "--model", RING_MODEL];
    assert_success_with(&spikke(&run, &[]), "done:");
    let whole_bytes = fs::read(&whole).expect("read whole");
    // In the gpu tier each of the three parts is one chunk: step 4 is the first part's second
    // tick. In the others each part is 28 chunks, 84 steps a tick: step 100 is in the second.
    for (tier, step) in TIERS.iter().zip(["4", "100", "100"]) {
        let parts = copies(&parts, tier.name);
        let args = tier.args(&together(&parts, &["--ticks", "5", "--model", RING_MODEL]));
        let output = spikke(&args, &[("SPIKKE_TEST_INTERRUPT_AFTER_CHUNKS", step)]);
        tier.assert_in_parts(&output, 3);
        assert_success_with(&output, "stopped by Ctrl-C after 2 of 5 ticks");
        assert!(
            stitch(&parts, 2) == sections_of(&whole_bytes),
            "{}: the parts differ from the whole network after 2 ticks",
            tier.name
        );
    }
}

const RAM_TIER: [&str; 2] = ["--gpu-budget", "6060"];

/// Asserts that `bytes` is a complete `SPACE` graph with 3 edges per node whose nodes have all
/// been through `runs` ticks.
fn assert_complete_after_runs(bytes: &[u8], runs: u8) {
    assert_eq!(bytes[12..16], [0, 0, 0, 0], "status must be complete");
    assert_ticks(bytes, SPACE_NODES, 3, runs, "complete file");
}

// The file tier counts one step per chunk (17 chunks here); the gpu and ram tiers count each
// chunk once when processed and once when written (2 steps for the gpu tier's one chunk, 34 for
// the ram tier's 17). A Ctrl-C after the last step comes after every byte is written, so the run
// finishes.

/// The last step a run of a tier counts in a new `SPACE` file or a run of one tick over one: a
/// Ctrl-C after it comes after every byte is written.
const LAST_STEPS: [&str; 3] = ["2", "34", "17"];

/// A Ctrl-C after the last chunk of a new file is written keeps the file, complete, in every
/// tier.
#[test]
fn interrupt_after_last_chunk_keeps_new_file() {
    let dir = tempfile::tempdir().expect("tempdir");
    for (tier, steps) in TIERS.iter().zip(LAST_STEPS) {
        let out = dir.path().join(format!("{}.bin", tier.name));
        let args = tier.args(&[SPACE, "3", path_str(&out)]);
        let output = spikke(&args, &[("SPIKKE_TEST_INTERRUPT_AFTER_CHUNKS", steps)]);
        tier.assert_in(&output);
        assert_success_with(&output, "done:");
        assert_complete_after_runs(&fs::read(&out).expect("read"), 0);
    }
}

/// A Ctrl-C after the last chunk of a run in place is written keeps the file, complete and a
/// tick on, in every tier.
#[test]
fn interrupt_after_last_chunk_keeps_overwritten_file() {
    let dir = tempfile::tempdir().expect("tempdir");
    for (tier, steps) in TIERS.iter().zip(LAST_STEPS) {
        let g = dir.path().join(format!("{}.bin", tier.name));
        create_graph(&g);
        let args = tier.args(&[path_str(&g)]);
        let output = spikke(&args, &[("SPIKKE_TEST_INTERRUPT_AFTER_CHUNKS", steps)]);
        assert_overwrote(&output);
        tier.assert_in(&output);
        assert_complete_after_runs(&fs::read(&g).expect("read"), 1);
    }
}

#[test]
fn interrupt_while_writing_ram_tier_overwrite_marks_file_corrupted() {
    let dir = tempfile::tempdir().expect("tempdir");
    let g = dir.path().join("g.bin");
    create_graph(&g);
    let mut args = vec![path_str(&g)];
    args.extend(RAM_TIER);

    // 17 chunks processed, then 2 written.
    let output = spikke(&args, &[("SPIKKE_TEST_INTERRUPT_AFTER_CHUNKS", "19")]);
    assert_failure_with(&output, "is corrupted (2 of 17 chunks done)");
    TIERS[1].assert_in(&output);
    let bytes = fs::read(&g).expect("read");
    assert_eq!(bytes[12], 1, "status must stay 1");
    // Chunks hold 60 nodes: the first two are written with the new count, the rest not.
    for (node, runs) in [(0, 1), (119, 1), (120, 0), (1000, 0)] {
        assert_eq!(node_ticks(&bytes, node), runs, "ticks of node {node}");
    }
}

/// A Ctrl-C after the chunks of a new file are filled and before any is written creates no file:
/// in the gpu tier after its one chunk (step 1), in the ram tier after the 17 (step 17). The file
/// tier writes each chunk as it fills it: see `interrupted_new_file_is_removed`.
#[test]
fn interrupt_while_processing_new_file_writes_nothing() {
    let dir = tempfile::tempdir().expect("tempdir");
    for (tier, step) in [(&TIERS[0], "1"), (&TIERS[1], "17")] {
        let out = dir.path().join(format!("{}.bin", tier.name));
        let args = tier.args(&[SPACE, "3", path_str(&out)]);
        let output = spikke(&args, &[("SPIKKE_TEST_INTERRUPT_AFTER_CHUNKS", step)]);
        tier.assert_in(&output);
        assert_failure_with(&output, "interrupted: nothing was written");
        assert!(!out.exists(), "{}: file was created", tier.name);
    }
}

/// What the first Ctrl-C prints at once.
const STOPPING: &str = "stopping after the current step";

/// Asserts that the run was quit by a second Ctrl-C (exit status 130) after acknowledging the
/// first, and that its stderr contains `expected`.
fn assert_quit_with(output: &Output, expected: &str) {
    let stderr = text(&output.stderr);
    assert_eq!(output.status.code(), Some(130), "stderr:\n{stderr}");
    assert!(
        stderr.contains(STOPPING),
        "missing {STOPPING:?} in:\n{stderr}"
    );
    assert!(
        stderr.contains(expected),
        "missing {expected:?} in:\n{stderr}"
    );
}

/// The first Ctrl-C while a new file is created is acknowledged at once, in every tier, with how
/// to quit at once.
#[test]
fn first_interrupt_is_acknowledged_at_once() {
    let dir = tempfile::tempdir().expect("tempdir");
    for (tier, step) in TIERS.iter().zip(["1", "17", "3"]) {
        let out = dir.path().join(format!("{}.bin", tier.name));
        let args = tier.args(&[SPACE, "3", path_str(&out)]);
        let output = spikke(&args, &[("SPIKKE_TEST_INTERRUPT_AFTER_CHUNKS", step)]);
        tier.assert_in(&output);
        assert_failure_with(&output, STOPPING);
        assert_failure_with(&output, "press Ctrl-C again to quit now");
    }
}

/// A second Ctrl-C while a new file is written quits at once and removes the file, in every
/// tier: in the gpu tier right after its one chunk is written (step 2), before the file is marked
/// complete; in the ram tier while its chunks are written (step 19); in the file tier after its
/// third chunk (step 3).
#[test]
fn second_interrupt_removes_incomplete_new_file() {
    let dir = tempfile::tempdir().expect("tempdir");
    for (tier, steps) in TIERS.iter().zip(["2", "19", "3"]) {
        let out = dir.path().join(format!("{}.bin", tier.name));
        let args = tier.args(&[SPACE, "3", path_str(&out)]);
        let output = spikke(&args, &[("SPIKKE_TEST_QUIT_AFTER_CHUNKS", steps)]);
        tier.assert_in(&output);
        assert_quit_with(&output, "was not created");
        assert!(
            !out.exists(),
            "{} tier: incomplete file was left behind",
            tier.name
        );
    }
}

/// A second Ctrl-C while a file is overwritten in place quits at once and reports the file
/// corrupted, its status left "being written", in every tier: the steps are those of
/// `second_interrupt_removes_incomplete_new_file`.
#[test]
fn second_interrupt_while_overwriting_reports_corrupted_file() {
    let dir = tempfile::tempdir().expect("tempdir");
    for (tier, steps) in TIERS.iter().zip(["2", "19", "3"]) {
        let g = dir.path().join(format!("{}.bin", tier.name));
        create_graph(&g);
        let args = tier.args(&[path_str(&g)]);
        let output = spikke(&args, &[("SPIKKE_TEST_QUIT_AFTER_CHUNKS", steps)]);
        tier.assert_in(&output);
        assert_quit_with(&output, &format!("{}.bin is corrupted", tier.name));
        assert_eq!(
            fs::read(&g).expect("read")[12],
            1,
            "{}: status must stay 1",
            tier.name
        );
    }
}

/// A second Ctrl-C while a run in place processes its chunks, before it writes any, quits at
/// once and reports the file unchanged, and it is: in the gpu and ram tiers after the first
/// chunk is processed (step 1). The file tier writes each chunk as it processes it: see
/// `second_interrupt_while_overwriting_reports_corrupted_file`.
#[test]
fn second_interrupt_before_overwrite_reports_unchanged_file() {
    let dir = tempfile::tempdir().expect("tempdir");
    for tier in &TIERS[..2] {
        let g = dir.path().join(format!("{}.bin", tier.name));
        let before = create_graph(&g);
        let args = tier.args(&[path_str(&g)]);
        let output = spikke(&args, &[("SPIKKE_TEST_QUIT_AFTER_CHUNKS", "1")]);
        tier.assert_in(&output);
        assert_quit_with(&output, &format!("{}.bin unchanged", tier.name));
        assert!(
            fs::read(&g).expect("read") == before,
            "{}: file changed",
            tier.name
        );
    }
}

#[test]
fn refuses_file_in_use_by_another_run() {
    use rustix::fs::{FlockOperation, flock};

    let dir = tempfile::tempdir().expect("tempdir");
    let g = dir.path().join("g.bin");
    let before = create_graph(&g);
    // Holds the same lock a running spikke takes, as long as `held` is open.
    let held = fs::File::open(&g).expect("open");
    flock(&held, FlockOperation::NonBlockingLockExclusive).expect("lock");

    for options in [&[][..], &FILE_TIER[..]] {
        let mut args = vec![path_str(&g)];
        args.extend(options);
        let output = spikke(&args, &[]);
        assert_failure_with(&output, "g.bin is in use by another spikke run");
        assert!(fs::read(&g).expect("read") == before, "file changed");
    }

    drop(held);
    assert_overwrote(&spikke(&[path_str(&g)], &[]));
}

#[test]
fn refuses_directory_as_path() {
    let dir = tempfile::tempdir().expect("tempdir");
    let folder = dir.path().join("graphs");
    fs::create_dir(&folder).expect("mkdir");

    let output = spikke(&[path_str(&folder)], &[]);
    assert_failure_with(&output, "graphs: Is a directory");
}

/// A running `spikke monitor`, killed when dropped.
struct RunningMonitor {
    child: std::process::Child,
    /// `127.0.0.1:PORT`.
    address: String,
    token: String,
}

impl RunningMonitor {
    /// Starts the monitor on a free port over `paths` (and any options among them) and reads
    /// its link from the output.
    fn start(paths: &[&str]) -> RunningMonitor {
        use std::io::{BufRead, BufReader};
        use std::process::Stdio;

        let mut child = Command::new(env!("CARGO_BIN_EXE_spikke"))
            .env(STATE_DIR, state_dir())
            .arg("monitor")
            .args(paths)
            .stdout(Stdio::piped())
            .spawn()
            .expect("spikke binary runs");
        let stdout = child.stdout.take().expect("stdout is piped");
        let link = BufReader::new(stdout)
            .lines()
            .map_while(Result::ok)
            .find_map(|line| line.strip_prefix("open http://").map(str::to_string))
            .expect("the monitor prints its link");
        let (address, token) = link
            .split_once("/?token=")
            .expect("the link carries the token");
        RunningMonitor {
            child,
            address: address.to_string(),
            token: token.to_string(),
        }
    }

    /// Sends one GET request and returns the status code and the body.
    fn get(&self, path: &str, token: Option<&str>) -> (u16, Vec<u8>) {
        use std::io::{Read, Write};
        use std::net::TcpStream;

        let mut stream = TcpStream::connect(&self.address).expect("the monitor listens");
        let authorization = token.map_or(String::new(), |token| {
            format!("Authorization: Bearer {token}\r\n")
        });
        let request = format!(
            "GET {path} HTTP/1.1\r\nHost: {}\r\n{authorization}Connection: close\r\n\r\n",
            self.address
        );
        stream.write_all(request.as_bytes()).expect("send");
        let mut response = Vec::new();
        stream.read_to_end(&mut response).expect("receive");
        let head_end = response
            .windows(4)
            .position(|window| window == b"\r\n\r\n")
            .expect("a complete response head");
        let head = text(&response[..head_end]);
        let status: u16 = head
            .split_whitespace()
            .nth(1)
            .and_then(|code| code.parse().ok())
            .unwrap_or_else(|| panic!("no status code in response head: {head}"));
        let body = &response[head_end + 4..];
        let chunked = head.lines().any(|line| {
            let line = line.to_ascii_lowercase();
            line.starts_with("transfer-encoding:") && line.contains("chunked")
        });
        (
            status,
            if chunked {
                dechunk(body)
            } else {
                body.to_vec()
            },
        )
    }
}

/// The body of an HTTP/1.1 response sent with `Transfer-Encoding: chunked`, put back together:
/// each chunk is its size in hex (extensions after a `;` are ignored), CRLF, its bytes and CRLF,
/// and a chunk of size 0 ends the body. The monitor's HTTP server (`tiny_http`) sends a body of
/// 32 KiB or more that way, such as a traffic history of many minutes.
fn dechunk(mut body: &[u8]) -> Vec<u8> {
    let mut whole = Vec::new();
    loop {
        let line_end = body
            .windows(2)
            .position(|window| window == b"\r\n")
            .unwrap_or_else(|| panic!("no chunk size line in: {}", text(body)));
        let line = text(&body[..line_end]);
        let digits = line.split(';').next().unwrap_or_default().trim();
        let size = usize::from_str_radix(digits, 16)
            .unwrap_or_else(|_| panic!("not a chunk size: {line:?}"));
        body = &body[line_end + 2..];
        if size == 0 {
            return whole;
        }
        assert!(
            body.len() >= size + 2 && &body[size..size + 2] == b"\r\n",
            "a chunk of {size} bytes isn't followed by CRLF in: {}",
            text(body)
        );
        whole.extend_from_slice(&body[..size]);
        body = &body[size + 2..];
    }
}

/// The tests read the monitor's answers whatever their framing: a chunked body (the monitor sends
/// one of 32 KiB or more, such as the traffic history of a network whose runs the shared test
/// state folder kept for a day) is put back together, chunk extensions ignored.
#[test]
fn the_test_client_reads_chunked_answers_of_the_monitor() {
    let chunked = b"4\r\n{\"mi\r\na;ext=1\r\nnutes\":[]}\r\n0\r\n\r\n";
    assert_eq!(text(&dechunk(chunked)), "{\"minutes\":[]}");
    assert_eq!(dechunk(b"0\r\n\r\n"), b"");
}

impl Drop for RunningMonitor {
    fn drop(&mut self) {
        let _ = self.child.kill();
        let _ = self.child.wait();
    }
}

#[test]
fn monitor_serves_the_page_and_the_bytes_of_a_file() {
    let dir = tempfile::tempdir().expect("tempdir");
    let graph = dir.path().join("g.bin");
    assert_success_with(&spikke(&[SPACE, "3", path_str(&graph)], &[]), "tier: gpu");
    let file = fs::read(&graph).expect("read graph");

    let monitor = RunningMonitor::start(&[path_str(&graph)]);
    let token = Some(monitor.token.as_str());
    assert_eq!(monitor.token.len(), 32, "token: {}", monitor.token);

    let (status, page) = monitor.get("/", None);
    assert_eq!(status, 200);
    assert!(
        text(&page).contains("<!doctype html>"),
        "page: {}",
        text(&page)
    );

    let (status, list) = monitor.get("/api/replicas", token);
    assert_eq!(status, 200);
    let list = text(&list);
    assert!(list.contains("\"name\":\"g.bin\""), "list: {list}");
    assert!(list.contains("\"sizes\":[7,11,13]"), "list: {list}");
    assert!(list.contains("\"edgesPerNode\":3"), "list: {list}");

    let (status, nodes) = monitor.get(
        "/api/replicas/g.bin/bytes?section=nodes&first=1000&count=5",
        token,
    );
    assert_eq!(status, 200);
    assert_eq!(
        nodes,
        file[HEADER + 1000 * NODE_BYTES..EDGE_OFFSET],
        "last node"
    );

    let (status, edges) = monitor.get(
        "/api/replicas/g.bin/bytes?section=edges&first=7&count=2",
        token,
    );
    assert_eq!(status, 200);
    let from = EDGE_OFFSET + 7 * EDGE_BYTES;
    assert_eq!(edges, file[from..from + 2 * EDGE_BYTES]);

    assert_eq!(monitor.get("/api/replicas", None).0, 401);
    assert_eq!(monitor.get("/api/replicas", Some("wrong")).0, 401);
    assert_eq!(
        fs::read(&graph).expect("read graph"),
        file,
        "the monitor only reads"
    );
}

#[test]
fn monitor_does_not_keep_a_run_off_the_file() {
    let dir = tempfile::tempdir().expect("tempdir");
    let graph = dir.path().join("g.bin");
    assert_success_with(&spikke(&[SPACE, "3", path_str(&graph)], &[]), "tier: gpu");

    let monitor = RunningMonitor::start(&[path_str(&graph)]);
    let token = Some(monitor.token.as_str());
    assert_eq!(monitor.get("/api/replicas", token).0, 200);

    // The monitor holds no lock between requests, so a run can take the file.
    assert_success_with(&spikke(&[path_str(&graph)], &[]), "nodes processed");
    let (status, node) = monitor.get(
        "/api/replicas/g.bin/bytes?section=nodes&first=0&count=1",
        token,
    );
    assert_eq!(status, 200);
    assert_eq!(node[..2], [0, 1], "the monitor reads what the run wrote");
}

#[test]
fn monitor_refuses_a_port_in_use() {
    let listener = std::net::TcpListener::bind("127.0.0.1:0").expect("a free port");
    let port = listener.local_addr().expect("address").port().to_string();
    let output = spikke(&["monitor", "--port", &port], &[]);
    assert_failure_with(&output, &format!("listening on 127.0.0.1:{port}"));
}

/// A loopback address nothing listens on right now, and that no other test of this run was
/// given: tests run at the same time, and a port the system hands out once it may hand out
/// again as soon as it is free.
fn free_address() -> String {
    use std::sync::atomic::{AtomicU16, Ordering};
    static NEXT: AtomicU16 = AtomicU16::new(0);
    // Below the ports the system picks from by itself, and apart for runs at the same time.
    let base = 20_000 + (std::process::id() % 200) as u16 * 100;
    loop {
        let port = base + NEXT.fetch_add(1, Ordering::SeqCst) % 100;
        if std::net::TcpListener::bind(("127.0.0.1", port)).is_ok() {
            return format!("127.0.0.1:{port}");
        }
    }
}

/// Makes a key pair in `path` and returns its public key.
fn new_key(path: &Path) -> String {
    let output = spikke(&["key", "new", path_str(path)], &[]);
    assert_success_with(&output, "keep it secret");
    let key = text(&output.stdout)
        .lines()
        .find(|line| line.starts_with("ed25519:"))
        .expect("the public key is printed")
        .to_string();
    assert_success_with(&spikke(&["key", "show", path_str(path)], &[]), &key);
    key
}

/// The three shards of a network, each created and run a tick in place on its own, in each tier,
/// record the whole space and the network id, and together are the whole network a tick on; a
/// shard that would hold no node is refused.
#[test]
fn shards_are_parts_of_one_network() {
    let dir = tempfile::tempdir().expect("tempdir");
    let whole = dir.path().join("whole.bin");
    assert_success_with(
        &spikke(&[SPACE, "3", path_str(&whole), "--network", "ab"], &[]),
        "network 00000000000000ab",
    );
    let whole = fs::read(&whole).expect("read");
    // 1001 nodes in 3 shards: 333, 334 and 334, created and run in each tier.
    for tier in &TIERS {
        let mut nodes: Vec<u8> = Vec::new();
        let mut edges: Vec<u8> = Vec::new();
        let mut inboxes: Vec<u8> = Vec::new();
        for (shard, range) in [(0, "0..333"), (1, "333..667"), (2, "667..1001")] {
            let path = dir.path().join(format!("part{shard}.{}.bin", tier.name));
            let shard = format!("{shard}/3");
            let create = [SPACE, "3", path_str(&path), "--shard", &shard];
            let output = spikke(
                &tier.args(&[&create[..], &["--network", "ab"]].concat()),
                &[],
            );
            let line = format!("network 00000000000000ab, shard {shard}: nodes {range} of 1001");
            assert_success_with(&output, &line);
            tier.assert_in(&output);
            // A part can be processed in place like a whole file.
            let output = spikke(&tier.args(&[path_str(&path)]), &[]);
            assert_success_with(&output, "done:");
            tier.assert_in(&output);
            let bytes = fs::read(&path).expect("read");
            assert_eq!(
                bytes[40..44],
                whole[40..44],
                "{}: a part records the whole space's dimensions",
                tier.name
            );
            assert_eq!(
                bytes[104..HEADER],
                whole[104..HEADER],
                "{}: a part records the whole space",
                tier.name
            );
            assert_eq!(
                bytes[72..80],
                whole[72..80],
                "{}: the parts share the network id",
                tier.name
            );
            let count = u64::from_le_bytes(bytes[16..24].try_into().expect("8 bytes")) as usize;
            let edge_offset = HEADER + count * NODE_BYTES;
            nodes.extend_from_slice(&bytes[HEADER..edge_offset]);
            let inbox_offset = edge_offset + count * 3 * EDGE_BYTES;
            edges.extend_from_slice(&bytes[edge_offset..inbox_offset]);
            inboxes.extend_from_slice(&bytes[inbox_offset..inbox_offset + count * 4]);
        }
        // Together the parts are the whole network, one tick ahead of the whole file.
        let targets = &whole[sections_end(&whole)..];
        let stitched = [
            &whole[..HEADER],
            &nodes[..],
            &edges[..],
            &inboxes[..],
            targets,
        ]
        .concat();
        assert_eq!(
            stitched.len(),
            whole.len(),
            "{}: the parts cover the space exactly",
            tier.name
        );
        assert_ticks(
            &stitched,
            SPACE_NODES,
            3,
            1,
            &format!("{}: stitched parts", tier.name),
        );
    }

    assert_failure_with(
        &spikke(
            &[
                "2",
                "1",
                path_str(&dir.path().join("x.bin")),
                "--shard",
                "0/3",
            ],
            &[],
        ),
        "would be empty",
    );
}

#[test]
fn two_monitors_show_each_other_the_parts_of_a_network() {
    let dir = tempfile::tempdir().expect("tempdir");
    let part = |shard: &str| {
        let path = dir.path().join(format!("part{}.bin", &shard[..1]));
        let output = spikke(
            &[
                SPACE,
                "3",
                path_str(&path),
                "--shard",
                shard,
                "--network",
                "c0ffee",
            ],
            &[],
        );
        assert_success_with(&output, "done:");
        TIERS[0].assert_in(&output);
        path
    };
    let (part0, part1) = (part("0/2"), part("1/2"));
    let (key_a, key_b) = (dir.path().join("a.key"), dir.path().join("b.key"));
    let (public_a, public_b) = (new_key(&key_a), new_key(&key_b));
    let (listen_a, listen_b) = (free_address(), free_address());
    let (peers_a, peers_b) = (dir.path().join("a.peers"), dir.path().join("b.peers"));
    fs::write(&peers_a, format!("b {listen_b} {public_b}\n")).expect("write peers");
    fs::write(
        &peers_b,
        format!("a {listen_a} {public_a} # the other one\n"),
    )
    .expect("write");

    let start = |file: &Path, key: &Path, listen: &str, peers: &Path, name: &str| {
        RunningMonitor::start(&[
            path_str(file),
            "--identity",
            path_str(key),
            "--listen",
            listen,
            "--peers",
            path_str(peers),
            "--name",
            name,
        ])
    };
    let a = start(&part0, &key_a, &listen_a, &peers_a, "a");
    let b = start(&part1, &key_b, &listen_b, &peers_b, "b");

    // Either monitor lists both parts, each under the machine that holds it.
    for monitor in [&a, &b] {
        let (status, list) = monitor.get("/api/replicas", Some(&monitor.token));
        assert_eq!(status, 200);
        let list = text(&list);
        for expected in [
            r#""name":"part0.bin""#,
            r#""name":"part1.bin""#,
            r#""machine":"a""#,
            r#""machine":"b""#,
            r#""network":"0000000000c0ffee""#,
            r#""firstNode":500"#,
            r#""shardCount":2"#,
        ] {
            assert!(list.contains(expected), "no {expected} in {list}");
        }
        let (status, machines) = monitor.get("/api/machines", Some(&monitor.token));
        assert_eq!(status, 200);
        let machines = text(&machines);
        assert!(!machines.contains(r#""reachable":false"#), "{machines}");
        assert!(
            machines.contains(&public_a) && machines.contains(&public_b),
            "{machines}"
        );
    }

    // Monitor a serves the bytes of the part on machine b: the last node of the network.
    let file = fs::read(&part1).expect("read part");
    let (status, node) = a.get(
        "/api/replicas/part1.bin/bytes?machine=b&section=nodes&first=500&count=1",
        Some(&a.token),
    );
    assert_eq!(status, 200);
    assert_eq!(
        node,
        file[HEADER + 500 * NODE_BYTES..HEADER + 501 * NODE_BYTES]
    );
    // Its own part needs no machine, and a part it doesn't hold is not found locally.
    let (status, _) = a.get(
        "/api/replicas/part0.bin/bytes?machine=a&section=nodes&first=0&count=1",
        Some(&a.token),
    );
    assert_eq!(status, 200);
    let (status, _) = a.get(
        "/api/replicas/part1.bin/bytes?section=nodes&first=0&count=1",
        Some(&a.token),
    );
    assert_eq!(status, 404);

    // With b gone, a still shows its own part and says that b can't be reached.
    drop(b);
    let (status, list) = a.get("/api/replicas", Some(&a.token));
    assert_eq!(status, 200);
    let list = text(&list);
    assert!(
        list.contains("part0.bin") && !list.contains("part1.bin"),
        "{list}"
    );
    let (_, machines) = a.get("/api/machines", Some(&a.token));
    assert!(
        text(&machines).contains(r#""reachable":false"#),
        "{}",
        text(&machines)
    );
    let (status, _) = a.get(
        "/api/replicas/part1.bin/bytes?machine=b&section=nodes&first=0&count=1",
        Some(&a.token),
    );
    assert_eq!(status, 502);
}

#[test]
fn a_monitor_without_the_listed_key_is_shown_nothing() {
    let dir = tempfile::tempdir().expect("tempdir");
    let graph = dir.path().join("g.bin");
    let created = spikke(&["10", "2", path_str(&graph)], &[]);
    assert_success_with(&created, "done:");
    TIERS[0].assert_in(&created);
    let (key_a, key_b, key_c) = (
        dir.path().join("a.key"),
        dir.path().join("b.key"),
        dir.path().join("c.key"),
    );
    let (public_a, public_b) = (new_key(&key_a), new_key(&key_b));
    new_key(&key_c);
    let listen_a = free_address();
    let peers_a = dir.path().join("a.peers");
    fs::write(&peers_a, format!("b 127.0.0.1:1 {public_b}\n")).expect("write peers");
    let peers_c = dir.path().join("c.peers");
    fs::write(&peers_c, format!("a {listen_a} {public_a}\n")).expect("write peers");

    let a = RunningMonitor::start(&[
        path_str(&graph),
        "--identity",
        path_str(&key_a),
        "--listen",
        &listen_a,
        "--peers",
        path_str(&peers_a),
    ]);
    // c knows a's address and real key, but a lists only b.
    let c = RunningMonitor::start(&[
        "--identity",
        path_str(&key_c),
        "--peers",
        path_str(&peers_c),
    ]);
    let (status, list) = c.get("/api/replicas", Some(&c.token));
    assert_eq!(status, 200);
    assert_eq!(text(&list), "[]");
    let (_, machines) = c.get("/api/machines", Some(&c.token));
    let machines = text(&machines);
    assert!(
        machines.contains("does not list this machine's key"),
        "{machines}"
    );
    drop(a);
}

#[test]
fn monitor_refuses_bad_link_setups() {
    let dir = tempfile::tempdir().expect("tempdir");
    let key = dir.path().join("a.key");
    let public = new_key(&key);
    assert_failure_with(&spikke(&["key", "new", path_str(&key)], &[]), "creating");
    let peers = dir.path().join("peers");

    fs::write(&peers, format!("me 127.0.0.1:1 {public}\n")).expect("write peers");
    let args = [
        "monitor",
        "--identity",
        path_str(&key),
        "--peers",
        path_str(&peers),
    ];
    assert_failure_with(&spikke(&args, &[]), "lists this machine's own key");

    fs::write(&peers, "b 127.0.0.1:1 ed25519:00\n").expect("write peers");
    assert_failure_with(&spikke(&args, &[]), "peers: line 1: a public key is");

    let missing = dir.path().join("missing.key");
    let args = ["monitor", "--identity", path_str(&missing)];
    assert_failure_with(&spikke(&args, &[]), "missing.key");
}

/// Budgets that put the small graphs of 2 edges per node of
/// `an_edge_takes_two_bytes_for_each_dimension_of_the_space` (30 to 1024 nodes, edge records of
/// 8 to 26 bytes) into each tier, in chunks of a few nodes.
const SMALL_TIERS: [Tier; 3] = [
    Tier {
        name: "gpu",
        options: &[],
    },
    Tier {
        name: "ram",
        options: &["--gpu-budget", "300"],
    },
    Tier {
        name: "file",
        options: &["--gpu-budget", "300", "--ram-budget", "1K"],
    },
];

/// An edge record takes a version byte, a `u16` for each dimension of the space and 5 info bytes,
/// in spaces of 1 to 10 dimensions (a trailing size of 1 is no dimension); the header says so,
/// and a new file and a tick over it give the same bytes in every tier, where the chunks of the
/// `ram` and `file` tiers cut records that share words.
#[test]
fn an_edge_takes_two_bytes_for_each_dimension_of_the_space() {
    let dir = tempfile::tempdir().expect("tempdir");
    // (space, nodes, edge record size): version byte, a u16 per dimension, 5 info bytes.
    let spaces = [
        ("30", 30, 8),
        ("5x6", 30, 10),
        ("2x3x5", 30, 12),
        ("2x3x5x2", 60, 14),
        ("2x3x5x2x2", 120, 16),
        ("2x3x5x2x2x2", 240, 18),
        ("2x2x2x2x2x2x2x2x2x2", 1024, 26),
        // A trailing dimension of size 1 isn't a dimension: this is a 5 × 6 sheet.
        ("5x6x1", 30, 10),
    ];
    for (space, nodes, edge_bytes) in spaces {
        let mut files: Vec<Vec<u8>> = Vec::new();
        for tier in &SMALL_TIERS {
            let case = format!("{space} {}", tier.name);
            let out = dir.path().join(format!("{space}.{}.bin", tier.name));
            let create = [space, "2", path_str(&out), "--network", "e"];
            let output = spikke(&tier.args(&create), &[]);
            assert_success_with(&output, "done:");
            tier.assert_in(&output);
            let file = fs::read(&out).expect("read graph");
            assert_eq!(
                u32::from_le_bytes(file[36..40].try_into().expect("4 bytes")),
                edge_bytes as u32,
                "{case}: edge record size in the header"
            );
            assert_eq!(
                file.len(),
                HEADER
                    + nodes * NODE_BYTES
                    + nodes * 2 * edge_bytes
                    + nodes * 4
                    + whole_targets_bytes(nodes, 2, edge_bytes),
                "{case}: file length"
            );
            assert_ticks(&file, nodes, 2, 0, &case);
            // A tick in place keeps the size and counts every node once.
            let output = spikke(&tier.args(&[path_str(&out)]), &[]);
            assert_success_with(&output, "done:");
            tier.assert_in(&output);
            let file = fs::read(&out).expect("read graph");
            assert_ticks(&file, nodes, 2, 1, &case);
            files.push(file);
        }
        assert!(files[1] == files[0], "{space}: the ram tier differs");
        assert!(files[2] == files[0], "{space}: the file tier differs");
    }
}

/// Little-endian `i32` at `at`.
fn i32_at(bytes: &[u8], at: usize) -> i32 {
    i32::from_le_bytes(bytes[at..at + 4].try_into().expect("4 bytes"))
}

/// Five ticks of [`RING_MODEL`], in two runs of 3 and 2, give its closed form in every node and
/// inbox, and the same bytes in every tier.
#[test]
fn ticks_of_a_model_give_its_closed_form_in_every_tier() {
    let dir = tempfile::tempdir().expect("tempdir");
    let mut files: Vec<Vec<u8>> = Vec::new();
    for tier in &TIERS {
        let g = dir.path().join(format!("{}.bin", tier.name));
        let create = [SPACE, "3", path_str(&g), "--model", RING_MODEL];
        let output = spikke(
            &tier.args(&[&create[..], &["--network", "c0ffee"]].concat()),
            &[],
        );
        tier.assert_in(&output);
        assert_success_with(&output, "2 inbox values per node");
        // Three ticks in one run, then two more: five in all.
        for ticks in ["3", "2"] {
            let run = [path_str(&g), "--model", RING_MODEL, "--ticks", ticks];
            let output = spikke(&tier.args(&run), &[]);
            assert_overwrote(&output);
            tier.assert_in(&output);
            assert_success_with(&output, &format!("{ticks} ticks, now at tick"));
        }
        files.push(fs::read(&g).expect("read"));
    }
    let file = &files[0];
    assert!(files[1] == *file, "ram tier differs from gpu tier");
    assert!(files[2] == *file, "file tier differs from gpu tier");

    assert_eq!(file[80..88], 5u64.to_le_bytes(), "tick count");
    assert_eq!(file[68..72], 2u32.to_le_bytes(), "channels");
    assert_eq!(
        file.len(),
        INBOX_OFFSET + SPACE_NODES * 8 + SPACE_TARGETS_BYTES
    );
    // Every node has one incoming edge of each index: edges 0 and 2 send 1 and 3 on channel 0,
    // edge 1 sends 2 on channel 1, in every tick; what was sent in tick 0 was read in tick 1.
    for (node, record) in file[HEADER..EDGE_OFFSET]
        .chunks_exact(NODE_BYTES)
        .enumerate()
    {
        assert_eq!(record[0], 0, "version of node {node}");
        let info = &record[1..];
        assert_eq!(i32_at(info, 0), 4, "channel 0 of node {node}");
        assert_eq!(i32_at(info, 4), 2, "channel 1 of node {node}");
        assert_eq!(i32_at(info, 8), 16, "sum of node {node}");
        assert_eq!(i32_at(info, 12), 4, "last tick of node {node}");
    }
    // What was sent in the last tick waits in the file.
    for (node, inbox) in file[INBOX_OFFSET..INBOX_OFFSET + SPACE_NODES * 8]
        .chunks_exact(8)
        .enumerate()
    {
        assert_eq!((i32_at(inbox, 0), i32_at(inbox, 4)), (4, 2), "inbox {node}");
    }
}

/// The frames a recording of outputs holds of `ticks` ticks of [`PULSE_MODEL`] on a ring of 8
/// nodes, from tick `first` on (the first tick of a new file is 1): tick `t` fires node
/// `(t - 1) mod 8` and no other.
fn pulse_frames(first: u32, ticks: u32) -> Vec<u8> {
    (first..first + ticks)
        .flat_map(|tick| (0..8u32).map(move |node| u32::from(node == (tick - 1) % 8)))
        .flat_map(u32::to_le_bytes)
        .collect()
}

/// The guide's quick start, typed as it says: a line of 8 nodes of [`PULSE_MODEL`] with 1
/// edge each, run in one process in the default plan with its outputs recorded. The pulse goes
/// one node further in every tick, a second run goes on where the first ended, every node
/// counts the times it fired, and the same network created and run from a network file that
/// lists no replicas gives the same recording.
#[test]
fn the_quick_start_pulse_travels_around_its_ring() {
    let dir = tempfile::tempdir().expect("tempdir");
    let name = |name: &str| path_str(&dir.path().join(name)).to_string();
    let (ring, fired, more) = (name("ring.bin"), name("fired.rec"), name("more.rec"));
    let frames = |recording: &str| fs::read(recording).expect("read the recording")[48..].to_vec();
    let created = spikke(&["8", "1", &ring, "--model", PULSE_MODEL], &[]);
    assert_success_with(&created, "all 8 nodes created");
    assert_success_with(&created, "tier: gpu");
    let run = [&ring[..], "--ticks", "12", "--model", PULSE_MODEL];
    let output = spikke(&[&run[..], &["--record-outputs", &fired]].concat(), &[]);
    assert_success_with(&output, "now at tick 12");
    assert_success_with(&output, "tier: gpu");
    assert!(frames(&fired) == pulse_frames(1, 12), "the first 12 ticks");

    // The file is the whole state: 4 ticks more go on from tick 12.
    let run = [&ring[..], "--ticks", "4", "--model", PULSE_MODEL];
    let output = spikke(&[&run[..], &["--record-outputs", &more]].concat(), &[]);
    assert_success_with(&output, "now at tick 16");
    assert!(frames(&more) == pulse_frames(13, 4), "ticks 13 to 16");
    // After two rounds every node fired twice and holds no charge, and what node 7 sent in
    // tick 16 waits in the inbox of node 0. An edge record of a line is 8 bytes: a version
    // byte, a `u16` for the one dimension and 5 info bytes.
    let file = fs::read(&ring).expect("read the ring");
    let edges = HEADER + NODE_BYTES * 8;
    let inboxes = edges + 8 * 8;
    for (node, record) in file[HEADER..edges].chunks_exact(NODE_BYTES).enumerate() {
        let info = &record[1..];
        assert_eq!((i32_at(info, 0), i32_at(info, 4)), (0, 2), "node {node}");
        let waiting = i32_at(&file[inboxes..], 4 * node);
        assert_eq!(waiting, i32::from(node == 0), "inbox of node {node}");
    }

    // The same from a network file that lists no replicas: one process still.
    let network = dir.path().join("net.yaml");
    let text = format!("space: 8\nedges: 1\nmodel: {PULSE_MODEL}\n");
    fs::write(&network, text).expect("write the network file");
    let created = spikke(&["create", path_str(&network)], &[]);
    assert_success_with(&created, "all 8 nodes created");
    let recording = name("net.rec");
    let run = ["run", path_str(&network), "--ticks", "12"];
    let output = spikke(&[&run[..], &["--record-outputs", &recording]].concat(), &[]);
    assert_success_with(&output, "now at tick 12");
    assert!(
        frames(&recording) == pulse_frames(1, 12),
        "the network file's run"
    );
}

/// The version [`KINDS_SETUP`] then [`KINDS_TENFOLD`] give node `node` of a `SPACE` network.
fn kind(node: usize) -> i32 {
    ((node % 7 % 3 + 1) * 10) as i32
}

/// Creates `out` with [`KINDS_MODEL`] and the set-up files `setups`, as a part of network 7.
fn create_kinds(out: &Path, setups: &[&str], options: &[&str]) -> Output {
    let mut args = vec![SPACE, "3", path_str(out), "--model", KINDS_MODEL];
    for setup in setups {
        args.extend(["--setup", setup]);
    }
    args.extend(["--network", "7"]);
    args.extend(options);
    spikke(&args, &[])
}

#[test]
fn set_up_files_set_versions_that_the_model_reads_and_ticks_keep() {
    let dir = tempfile::tempdir().expect("tempdir");
    let mut created: Vec<Vec<u8>> = Vec::new();
    let mut ran: Vec<Vec<u8>> = Vec::new();
    for tier in &TIERS {
        let g = dir.path().join(format!("{}.bin", tier.name));
        let output = create_kinds(&g, &[KINDS_SETUP, KINDS_TENFOLD], tier.options);
        tier.assert_in(&output);
        assert_success_with(&output, "set-up: ");
        created.push(fs::read(&g).expect("read"));
        // A run needs the model, not the set-up files: they did their work.
        let run = [path_str(&g), "--model", KINDS_MODEL, "--ticks", "4"];
        let output = spikke(&tier.args(&run), &[]);
        assert_overwrote(&output);
        tier.assert_in(&output);
        ran.push(fs::read(&g).expect("read"));
    }
    for files in [&created, &ran] {
        assert!(files[1] == files[0], "ram tier differs from gpu tier");
        assert!(files[2] == files[0], "file tier differs from gpu tier");
    }
    let (new, after) = (&created[0], &ran[0]);
    assert_ne!(new[44..52], [0; 8], "the header keeps the set-up hash");
    assert_eq!(
        new[52..60],
        (SPACE_TARGETS_BYTES as u64).to_le_bytes(),
        "the header keeps the length of the lists"
    );

    let node = |bytes: &[u8], n: usize| bytes[HEADER + n * NODE_BYTES..][..NODE_BYTES].to_vec();
    let edge = |bytes: &[u8], n: usize, i: usize| {
        bytes[EDGE_OFFSET + (n * 3 + i) * EDGE_BYTES..][..EDGE_BYTES].to_vec()
    };
    for n in 0..SPACE_NODES {
        let version = kind(n) as u8;
        // The first set-up file's version (in byte 9 of the info) and its 7, then ten times it.
        let mut record = vec![0u8; NODE_BYTES];
        record[0] = version;
        record[1 + 8] = 7;
        record[1 + 9] = version / 10;
        assert_eq!(node(new, n), record, "new node {n}");
        // Every tick but the first read what the three nodes before sent: edge `i` of
        // node `n - i - 1` sends that node's version × (i + 2), plus its version.
        let mut read = 0;
        for i in 0..3 {
            read += kind((n + SPACE_NODES - i - 1) % SPACE_NODES) * (i as i32 + 3);
        }
        record[1..5].copy_from_slice(&(3 * read).to_le_bytes());
        record[1 + 4] = version;
        record[1 + 5] = 4;
        assert_eq!(node(after, n), record, "node {n} after 4 ticks");
        for i in 0..3 {
            let made = edge(new, n, i);
            assert_eq!(made[0], i as u8 + 2, "version of edge {i} of node {n}");
            // After the position: info byte 1 is the node's version after every set-up file.
            assert_eq!(made[7..9], [0, version], "info of edge {i} of node {n}");
        }
    }
    assert!(
        after[EDGE_OFFSET..INBOX_OFFSET] == new[EDGE_OFFSET..INBOX_OFFSET],
        "ticks changed the edges"
    );
}

/// Set-up files are applied in the order given, in every tier: the other order gives other
/// records and another set-up hash; without one every version is 0 and the hash says none.
#[test]
fn set_up_files_are_applied_in_the_order_given() {
    let dir = tempfile::tempdir().expect("tempdir");
    let mut files: Vec<Vec<u8>> = Vec::new();
    for tier in &TIERS {
        let g = dir.path().join(format!("{}.bin", tier.name));
        let output = create_kinds(&g, &[KINDS_TENFOLD, KINDS_SETUP], tier.options);
        assert_success_with(&output, "set-up: ");
        tier.assert_in(&output);
        let bytes = fs::read(&g).expect("read");
        for n in 0..SPACE_NODES {
            let record = &bytes[HEADER + n * NODE_BYTES..][..NODE_BYTES];
            // Ten times the model's 0, then the other file's version over it.
            let case = format!("{} node {n}", tier.name);
            assert_eq!(record[0], (n % 7 % 3 + 1) as u8, "version of {case}");
            assert_eq!(record[1 + 8..1 + 10], [7, 0], "info of {case}");
        }
        files.push(bytes);
    }
    assert!(files[1] == files[0], "the ram tier differs");
    assert!(files[2] == files[0], "the file tier differs");
    let bytes = &files[0];
    let other = dir.path().join("other.bin");
    assert_success_with(
        &create_kinds(&other, &[KINDS_SETUP, KINDS_TENFOLD], &[]),
        "set-up: ",
    );
    let other = fs::read(&other).expect("read");
    assert_ne!(bytes[44..52], other[44..52], "the hash covers the order");

    // Without a set-up file every version is 0, and the header says there was none.
    let plain = dir.path().join("plain.bin");
    assert_success_with(&create_kinds(&plain, &[], &[]), "nodes created");
    let plain = fs::read(&plain).expect("read");
    assert_eq!(plain[44..52], [0; 8]);
    assert!(
        plain[HEADER..INBOX_OFFSET]
            .chunks_exact(NODE_BYTES)
            .take(SPACE_NODES)
            .all(|record| record[0] == 0),
        "a version without a set-up file"
    );
}

/// Parts created with the same set-up files are the whole network created with them, and run
/// together they stay it, in every tier; a part created with other set-up files is refused as a
/// part of another network.
#[test]
fn parts_created_with_the_same_set_up_files_are_the_whole_network() {
    let dir = tempfile::tempdir().expect("tempdir");
    let setups = [KINDS_SETUP, KINDS_TENFOLD];
    let whole = dir.path().join("whole.bin");
    assert_success_with(&create_kinds(&whole, &setups, &[]), "nodes created");
    let created = fs::read(&whole).expect("read");
    let model = ["--model", KINDS_MODEL, "--ticks", "4"];
    assert_overwrote(&spikke(&[&[path_str(&whole)][..], &model].concat(), &[]));
    let after = fs::read(&whole).expect("read");
    let mut parts: Vec<String> = Vec::new();
    for tier in &TIERS {
        parts.clear();
        for k in 0..3 {
            let part = dir.path().join(format!("p{k}.{}.bin", tier.name));
            let shard = format!("{k}/3");
            let options = [&["--shard", &shard][..], tier.options].concat();
            let output = create_kinds(&part, &setups, &options);
            assert_success_with(&output, "nodes created");
            tier.assert_in(&output);
            parts.push(path_str(&part).to_string());
        }
        assert!(
            stitch(&parts, 1) == sections_of(&created),
            "{}: new parts differ from the whole",
            tier.name
        );
        let output = spikke(&tier.args(&together(&parts, &model)), &[]);
        assert_success_with(&output, "4 ticks");
        tier.assert_in_parts(&output, 3);
        assert!(
            stitch(&parts, 1) == sections_of(&after),
            "{}: the parts differ from the whole after 4 ticks",
            tier.name
        );
    }

    // A part made with other set-up files is a part of another network.
    let odd = dir.path().join("odd.bin");
    assert_success_with(
        &create_kinds(&odd, &[KINDS_SETUP], &["--shard", "2/3"]),
        "nodes created",
    );
    let mut mixed: Vec<&str> = vec![&parts[0], &parts[1], path_str(&odd)];
    mixed.extend(model);
    assert_failure_with(&spikke(&mixed, &[]), "set-up files");
}

#[test]
fn refuses_set_up_files_that_set_nothing_up_and_set_up_of_an_existing_file() {
    let dir = tempfile::tempdir().expect("tempdir");
    let g = dir.path().join("g.bin");
    let empty = dir.path().join("empty.wesl");
    fs::write(&empty, "// no functions\n").expect("write");
    assert_failure_with(
        &create_kinds(&g, &[path_str(&empty)], &[]),
        "a set-up file declares",
    );
    let broken = dir.path().join("broken.wesl");
    fs::write(&broken, "fn setupNode() -> u32 { return 1u; }\n").expect("write");
    assert_failure_with(&create_kinds(&g, &[path_str(&broken)], &[]), "broken.wesl");
    let missing = dir.path().join("missing.wesl");
    assert_failure_with(
        &create_kinds(&g, &[path_str(&missing)], &[]),
        "reading set-up",
    );
    assert!(!g.exists(), "a refused set-up left a file");

    assert_success_with(&create_kinds(&g, &[KINDS_SETUP], &[]), "nodes created");
    assert_failure_with(
        &spikke(
            &[path_str(&g), "--model", KINDS_MODEL, "--setup", KINDS_SETUP],
            &[],
        ),
        "--setup only applies when creating",
    );
}

/// The built-in model, which wires at random from the network id, creates and runs 20 ticks the
/// same in every tier, and nodes fire; another network id wires another network.
#[test]
fn the_built_in_model_runs_the_same_in_every_tier() {
    let dir = tempfile::tempdir().expect("tempdir");
    let mut files: Vec<Vec<u8>> = Vec::new();
    for tier in &TIERS {
        let g = dir.path().join(format!("{}.bin", tier.name));
        let create = [SPACE, "3", path_str(&g), "--model", "built-in"];
        let output = spikke(
            &tier.args(&[&create[..], &["--network", "5eed"]].concat()),
            &[],
        );
        assert_success_with(&output, "model: built-in");
        tier.assert_in(&output);
        let run = [path_str(&g), "--model", "built-in", "--ticks", "20"];
        let output = spikke(&tier.args(&run), &[]);
        assert_success_with(&output, "now at tick 20");
        tier.assert_in(&output);
        files.push(fs::read(&g).expect("read"));
    }
    assert!(files[1] == files[0], "ram tier differs from gpu tier");
    assert!(files[2] == files[0], "file tier differs from gpu tier");
    assert!(
        files[0][INBOX_OFFSET..].iter().any(|&b| b != 0),
        "no node fired in the last tick"
    );

    // Another network id wires another network.
    let other = dir.path().join("other.bin");
    let create = [SPACE, "3", path_str(&other), "--model", "built-in"];
    assert_success_with(&spikke(&create, &[]), "done:");
    let other = fs::read(&other).expect("read");
    assert!(
        other[EDGE_OFFSET..INBOX_OFFSET] != files[0][EDGE_OFFSET..INBOX_OFFSET],
        "two networks are wired the same"
    );
}

#[test]
fn a_file_runs_only_with_the_model_that_created_it() {
    let dir = tempfile::tempdir().expect("tempdir");
    let g = dir.path().join("g.bin");
    let before = create_graph(&g);

    let output = spikke(&[path_str(&g), "--model", RING_MODEL], &[]);
    assert_failure_with(&output, "was created with the model");
    let output = spikke(&[path_str(&g), "--model", "built-in"], &[]);
    assert_failure_with(&output, "pass its file with --model");
    assert!(fs::read(&g).expect("read") == before, "file changed");
}

#[test]
fn refuses_models_that_cannot_run() {
    let dir = tempfile::tempdir().expect("tempdir");
    let out = dir.path().join("g.bin");
    let missing = dir.path().join("missing.wesl");
    let output = spikke(
        &["10", "2", path_str(&out), "--model", path_str(&missing)],
        &[],
    );
    assert_failure_with(&output, "reading model");

    let broken = dir.path().join("broken.wesl");
    fs::write(&broken, "const CHANNELS: u32 = 1u;\nfn node() {}\n").expect("write");
    let output = spikke(
        &["10", "2", path_str(&out), "--model", path_str(&broken)],
        &[],
    );
    assert_failure_with(&output, "doesn't compile");

    let wide = dir.path().join("wide.wesl");
    let source = fs::read_to_string(STILL_MODEL)
        .expect("read")
        .replace("CHANNELS: u32 = 1u", "CHANNELS: u32 = 17u");
    fs::write(&wide, source).expect("write");
    let output = spikke(
        &["10", "2", path_str(&out), "--model", path_str(&wide)],
        &[],
    );
    assert_failure_with(&output, "CHANNELS is 17");
    assert!(!out.exists(), "a refused run created a file");
}

/// Creates the whole `SPACE` network `id` with `model` and its three parts, in `dir`; returns
/// the path of the whole and the paths of the parts.
fn create_whole_and_parts(dir: &Path, model: &str, id: &str) -> (String, Vec<String>) {
    let whole = path_str(&dir.join(format!("{id}.whole.bin"))).to_string();
    let create = [SPACE, "3", &whole, "--model", model, "--network", id];
    assert_success_with(&spikke(&create, &[]), "done:");
    let mut parts = Vec::new();
    for shard in ["0/3", "1/3", "2/3"] {
        let part = dir.join(format!("{id}.part{}.bin", &shard[..1]));
        let part = path_str(&part).to_string();
        let create = [SPACE, "3", &part, "--model", model, "--network", id];
        let create = [&create[..], &["--shard", shard]].concat();
        assert_success_with(&spikke(&create, &[]), "done:");
        parts.push(part);
    }
    (whole, parts)
}

/// The node, edge and inbox sections of a whole graph file, then its lists as [`list_bytes`]
/// gives them: all of it but the header, with the lists in a form that doesn't depend on where
/// a file keeps its entries, so the parts of a network give the same (see [`stitch`]). Asserts
/// that the section holds nothing but those lists ([`assert_created_section`]).
fn sections_of(file: &[u8]) -> Vec<u8> {
    sections_with(file, Lists::AsCreated)
}

/// What a test knows of the `edgeTarget` section of a file a run changed.
#[derive(Clone, Copy)]
enum Lists {
    /// No edge moved: the section is, byte for byte, what `create` writes for its lists.
    AsCreated,
    /// Edges moved, or were added: the section holds the lists and holes of zeros
    /// ([`holes_of`]), and a whole network's lists are its edges by destination and those
    /// `connect` added ([`NO_INDEX`]).
    Moved,
}

/// [`sections_of`], with what is known of the section.
fn sections_with(file: &[u8], known: Lists) -> Vec<u8> {
    let lists = lists_of(file);
    match known {
        Lists::AsCreated => assert_created_section(file, &lists, "whole file"),
        Lists::Moved => {
            let edges: Vec<Vec<(u64, u32)>> = lists
                .iter()
                .map(|list| {
                    let edges = list.iter().filter(|entry| entry.1 != NO_INDEX);
                    edges.copied().collect()
                })
                .collect();
            assert!(
                by_source(&edges) == inverted_edges(&[file]),
                "whole file: the lists aren't the edges by destination"
            );
            holes_of(file, "whole file");
        }
    }
    [&file[HEADER..sections_end(file)], &list_bytes(&lists)].concat()
}

/// Where the inbox section of a graph file ends and its `edgeTarget` section, whose length
/// the header gives (bytes 52..60), begins.
fn sections_end(file: &[u8]) -> usize {
    file.len() - targets_len(file)
}

/// The length of the `edgeTarget` section of a graph file, from its header.
fn targets_len(file: &[u8]) -> usize {
    u64::from_le_bytes(file[52..60].try_into().expect("8 bytes")) as usize
}

/// The `edgeTarget` section of a whole new file of `nodes` nodes with `edges` edge records of
/// `edge_bytes` bytes each: the free pointer, a head for each node, and an entry for every
/// edge, all of which lead into the file. An entry is the source's coordinates, as in an
/// edge's "to", a `u32` index and a `u64` link: 6 bytes more than an edge record.
fn whole_targets_bytes(nodes: usize, edges: usize, edge_bytes: usize) -> usize {
    8 + 8 * nodes + nodes * edges * (edge_bytes + 6)
}

/// The sizes of the dimensions a graph file's space uses, from its header.
fn sizes_of(file: &[u8]) -> Vec<u64> {
    let used = u32::from_le_bytes(file[40..44].try_into().expect("4 bytes")) as usize;
    file[104..104 + 4 * used]
        .chunks_exact(4)
        .map(|size| u64::from(u32::from_le_bytes(size.try_into().expect("4 bytes"))))
        .collect()
}

/// The index in the space of the position whose `u16` coordinates are `coordinates`, dimension 0
/// first and the least significant.
fn index_in(sizes: &[u64], coordinates: &[u8]) -> u64 {
    let mut index = 0u64;
    for (d, size) in sizes.iter().enumerate().rev() {
        let coordinate = u16::from_le_bytes([coordinates[2 * d], coordinates[2 * d + 1]]);
        assert!(
            u64::from(coordinate) < *size,
            "coordinate {d} is outside the space"
        );
        index = index * size + u64::from(coordinate);
    }
    index
}

/// The lists of the `edgeTarget` section of a graph file, one for each of its records: the
/// edges that lead to it as (the source's index in the space, the edge's index), in the
/// order the links give.
fn lists_of(file: &[u8]) -> Vec<Vec<(u64, u32)>> {
    let nodes = u64::from_le_bytes(file[16..24].try_into().expect("8 bytes")) as usize;
    let sizes = sizes_of(file);
    let section = &file[sections_end(file)..];
    let word = |at: usize| u64::from_le_bytes(section[at..at + 8].try_into().expect("8 bytes"));
    assert_eq!(
        word(0) as usize,
        section.len(),
        "the free pointer is the section's end"
    );
    let to_bytes = 2 * sizes.len();
    let mut lists = Vec::with_capacity(nodes);
    for record in 0..nodes {
        let mut list = Vec::new();
        let mut link = word(8 + 8 * record) as usize;
        while link != 0 {
            assert!(
                list.len() < section.len(),
                "the list of record {record} doesn't end"
            );
            let entry = &section[link..link + to_bytes + 12];
            let index = u32::from_le_bytes(entry[to_bytes..to_bytes + 4].try_into().expect("4"));
            list.push((index_in(&sizes, &entry[..to_bytes]), index));
            link = word(link + to_bytes + 4) as usize;
        }
        lists.push(list);
    }
    lists
}

/// The length of the largest view of the lists of `chunk_nodes` consecutive records of a graph file
/// (`ListSizes::largest_view` in `src/domain/edge_target/`): what the GPU holds of the lists for
/// a chunk, its length, a head for each record and the entries of their lists, of the records whose
/// lists take the most bytes together; a run keeps twice that on the GPU ([`SECTION_RESERVE`]).
fn largest_view(file: &[u8], chunk_nodes: usize) -> usize {
    let entry_bytes = 2 * sizes_of(file).len() + 12;
    let lists: Vec<usize> = lists_of(file)
        .iter()
        .map(|list| list.len() * entry_bytes)
        .collect();
    let count = chunk_nodes.min(lists.len());
    let most = lists
        .windows(count)
        .map(|window| window.iter().sum::<usize>())
        .max()
        .unwrap_or(0);
    8 + 8 * count + most
}

/// Asserts that every entry of the `edgeTarget` heap of a graph file that no list reaches is a
/// hole of zeros, as an entry an edge took out of a list when it moved leaves it, and that the
/// heap is whole entries; returns how many holes there are. With [`lists_of`], which checks the
/// free pointer, it is what a run whose edges moved may leave in the section: the lists, and
/// nothing else.
fn holes_of(file: &[u8], label: &str) -> usize {
    let nodes = u64::from_le_bytes(file[16..24].try_into().expect("8 bytes")) as usize;
    let to_bytes = 2 * sizes_of(file).len();
    let entry_bytes = to_bytes + 12;
    let section = &file[sections_end(file)..];
    let word = |at: usize| u64::from_le_bytes(section[at..at + 8].try_into().expect("8 bytes"));
    let heap = 8 + 8 * nodes;
    assert!(
        section.len() >= heap && (section.len() - heap).is_multiple_of(entry_bytes),
        "{label}: a section of {} bytes isn't the heads and whole entries",
        section.len()
    );
    let mut reached = vec![false; (section.len() - heap) / entry_bytes];
    for record in 0..nodes {
        let mut link = word(8 + 8 * record) as usize;
        while link != 0 {
            let slot = (link - heap) / entry_bytes;
            assert!(
                !reached[slot],
                "{label}: the entry at {link} is in two lists"
            );
            reached[slot] = true;
            link = word(link + to_bytes + 4) as usize;
        }
    }
    let mut holes = 0;
    for (slot, &reached) in reached.iter().enumerate() {
        if reached {
            continue;
        }
        let at = heap + slot * entry_bytes;
        assert!(
            section[at..at + entry_bytes].iter().all(|&b| b == 0),
            "{label}: the entry at {at}, in no list, isn't a hole of zeros"
        );
        holes += 1;
    }
    holes
}

/// The edge records of `files`, the parts of one network in order (or the whole network in one
/// file), grouped by the node they lead to: for every node of the space, the edges that lead
/// to it as (the source's index in the space, the edge's index), in record order.
fn inverted_edges(files: &[&[u8]]) -> Vec<Vec<(u64, u32)>> {
    let sizes = sizes_of(files[0]);
    let space: u64 = sizes.iter().product();
    let mut lists: Vec<Vec<(u64, u32)>> = vec![Vec::new(); space as usize];
    let mut first = 0u64;
    for file in files {
        let nodes = u64::from_le_bytes(file[16..24].try_into().expect("8 bytes"));
        let edges = u64::from_le_bytes(file[24..32].try_into().expect("8 bytes"));
        let edge_bytes = u32::from_le_bytes(file[36..40].try_into().expect("4 bytes")) as usize;
        let edge_offset = HEADER + nodes as usize * NODE_BYTES;
        let records = &file[edge_offset..][..(nodes * edges) as usize * edge_bytes];
        for (s, record) in (0u64..).zip(records.chunks_exact(edge_bytes)) {
            let to = index_in(&sizes, &record[1..1 + 2 * sizes.len()]);
            lists[to as usize].push((first + s / edges, (s % edges) as u32));
        }
        first += nodes;
    }
    assert_eq!(first, space, "the files are every part of the network");
    lists
}

/// `lists` with each list in the order of [`inverted_edges`]: by source, then by index. An edge
/// that moved is at the end of the list it joined, so the lists of a network whose edges
/// moved are its inverted edges in this order.
fn by_source(lists: &[Vec<(u64, u32)>]) -> Vec<Vec<(u64, u32)>> {
    let mut sorted = lists.to_vec();
    for list in &mut sorted {
        list.sort_unstable();
    }
    sorted
}

/// `lists` as bytes, as `spikke digest` covers them: for each list its length as a `u32`, then
/// each entry's source as a `u64` and index as a `u32`.
fn list_bytes(lists: &[Vec<(u64, u32)>]) -> Vec<u8> {
    let mut bytes = Vec::new();
    for list in lists {
        bytes.extend_from_slice(&(list.len() as u32).to_le_bytes());
        for (source, index) in list {
            bytes.extend_from_slice(&source.to_le_bytes());
            bytes.extend_from_slice(&index.to_le_bytes());
        }
    }
    bytes
}

/// The `edgeTarget` section `create` writes for a file of a space of `sizes` whose records
/// have the lists `lists`: the free pointer, a head per record, then the entries in the order
/// they were appended, by source and then by index, each linked to the next of its list. Only
/// while no tick has moved an entry: a move leaves a hole and appends at the end.
fn created_section(lists: &[Vec<(u64, u32)>], sizes: &[u64]) -> Vec<u8> {
    let to_bytes = 2 * sizes.len();
    let entry_bytes = to_bytes + 12;
    let mut entries: Vec<(u64, u32, usize)> = Vec::new();
    for (record, list) in lists.iter().enumerate() {
        entries.extend(list.iter().map(|&(source, index)| (source, index, record)));
    }
    entries.sort_unstable();
    let heap = 8 + 8 * lists.len();
    let mut section = vec![0u8; heap + entries.len() * entry_bytes];
    let end = section.len() as u64;
    section[..8].copy_from_slice(&end.to_le_bytes());
    // The byte of the link that ends each record's list so far: its head at first.
    let mut tails: Vec<usize> = (0..lists.len()).map(|record| 8 + 8 * record).collect();
    for (k, (source, index, record)) in entries.into_iter().enumerate() {
        let at = heap + k * entry_bytes;
        let mut rest = source;
        for (d, size) in sizes.iter().enumerate() {
            let coordinate = (rest % size) as u16;
            section[at + 2 * d..at + 2 * d + 2].copy_from_slice(&coordinate.to_le_bytes());
            rest /= size;
        }
        section[at + to_bytes..at + to_bytes + 4].copy_from_slice(&index.to_le_bytes());
        section[tails[record]..tails[record] + 8].copy_from_slice(&(at as u64).to_le_bytes());
        tails[record] = at + to_bytes + 4;
    }
    section
}

/// Asserts that the `edgeTarget` section of a graph file no tick has moved an entry of is,
/// byte for byte, what `create` writes for `lists`: nothing but those entries, in that order.
fn assert_created_section(file: &[u8], lists: &[Vec<(u64, u32)>], label: &str) {
    assert!(
        file[sections_end(file)..] == created_section(lists, &sizes_of(file))[..],
        "{label}: the bytes of the edgeTarget section"
    );
}

/// The lists of a graph file of [`STILL_MODEL`], whose edges all lead to node 0 of the space:
/// node 0, when the file holds it, lists every edge of the network by source and then by
/// index, and every other list is empty.
fn still_lists(file: &[u8]) -> Vec<Vec<(u64, u32)>> {
    let nodes = u64::from_le_bytes(file[16..24].try_into().expect("8 bytes")) as usize;
    let edges = u64::from_le_bytes(file[24..32].try_into().expect("8 bytes"));
    let shard = u32::from_le_bytes(file[60..64].try_into().expect("4 bytes"));
    let space: u64 = sizes_of(file).iter().product();
    let mut lists = vec![Vec::new(); nodes];
    if shard == 0 {
        lists[0] = (0..space)
            .flat_map(|source| (0..edges as u32).map(move |index| (source, index)))
            .collect();
    }
    lists
}

/// The node, edge and inbox sections of the files `parts` of a `SPACE` network with 3 edges per
/// node and `channels` inbox values, put together as the sections of one file, then their lists
/// put together as [`sections_of`] gives them. Asserts that each part's section holds nothing but
/// its lists: with the comparison with the whole network's lists, it is the section the part was
/// created with.
fn stitch(parts: &[String], channels: usize) -> Vec<u8> {
    let mut sections = [Vec::new(), Vec::new(), Vec::new(), Vec::new()];
    for part in parts {
        let bytes = fs::read(part).expect("read part");
        let count = u64::from_le_bytes(bytes[16..24].try_into().expect("8 bytes")) as usize;
        let edge_offset = HEADER + count * NODE_BYTES;
        let inbox_offset = edge_offset + count * 3 * EDGE_BYTES;
        let inbox_end = inbox_offset + count * channels * 4;
        assert_eq!(bytes.len(), inbox_end + targets_len(&bytes));
        let lists = lists_of(&bytes);
        assert_created_section(&bytes, &lists, part);
        sections[0].extend_from_slice(&bytes[HEADER..edge_offset]);
        sections[1].extend_from_slice(&bytes[edge_offset..inbox_offset]);
        sections[2].extend_from_slice(&bytes[inbox_offset..inbox_end]);
        sections[3].extend_from_slice(&list_bytes(&lists));
    }
    sections.concat()
}

/// The sections of the files `parts`, whose edges take `edge_bytes` bytes and whose nodes have
/// `edges` edges and one inbox value, put together as [`stitch`] does. With [`Lists::Moved`]
/// each part's section is checked to hold its lists and holes of zeros ([`holes_of`]) in place
/// of the bytes `create` wrote: compared with the whole network's, its lists are checked too.
fn stitch_sections(parts: &[String], edges: usize, edge_bytes: usize, known: Lists) -> Vec<u8> {
    let mut sections = [Vec::new(), Vec::new(), Vec::new(), Vec::new()];
    for part in parts {
        let bytes = fs::read(part).expect("read part");
        let count = u64::from_le_bytes(bytes[16..24].try_into().expect("8 bytes")) as usize;
        let edge_offset = HEADER + count * NODE_BYTES;
        let inbox_offset = edge_offset + count * edges * edge_bytes;
        let inbox_end = inbox_offset + count * 4;
        assert_eq!(
            bytes.len(),
            inbox_end + targets_len(&bytes),
            "length of {part}"
        );
        let lists = lists_of(&bytes);
        match known {
            Lists::AsCreated => assert_created_section(&bytes, &lists, part),
            Lists::Moved => {
                holes_of(&bytes, part);
            }
        }
        sections[0].extend_from_slice(&bytes[HEADER..edge_offset]);
        sections[1].extend_from_slice(&bytes[edge_offset..inbox_offset]);
        sections[2].extend_from_slice(&bytes[inbox_offset..inbox_end]);
        sections[3].extend_from_slice(&list_bytes(&lists));
    }
    sections.concat()
}

/// A space of seven dimensions (edge records of 20 bytes), wired at random by the built-in model,
/// gives the same bytes after 6 ticks in every tier, whole and as three parts run together in
/// each tier, and every edge leads into the space.
#[test]
fn a_space_of_seven_dimensions_gives_the_same_bytes_in_every_tier_and_in_parts() {
    // 3 · 2 · 3 · 2 · 3 · 2 · 3 = 648 nodes; an edge is 6 + 2 · 7 = 20 bytes. The built-in model
    // wires at random through the whole space, so every coordinate of a "to" is used.
    const SEVEN: &str = "3x2x3x2x3x2x3";
    const SEVEN_EDGE_BYTES: usize = 20;
    let dir = tempfile::tempdir().expect("tempdir");
    let mut files: Vec<Vec<u8>> = Vec::new();
    for tier in &TIERS {
        let g = dir.path().join(format!("{}.bin", tier.name));
        let create = [SEVEN, "3", path_str(&g), "--network", "7d"];
        let output = spikke(
            &tier.args(&[&create[..], &["--model", "built-in"]].concat()),
            &[],
        );
        tier.assert_in(&output);
        assert_success_with(&output, "648 nodes (3x2x3x2x3x2x3 space)");
        let run = [path_str(&g), "--ticks", "6", "--model", "built-in"];
        let output = spikke(&tier.args(&run), &[]);
        tier.assert_in(&output);
        assert_success_with(&output, "now at tick 6");
        files.push(fs::read(&g).expect("read graph"));
    }
    let whole = &files[0];
    assert!(files[1] == *whole, "gpu and ram tier files differ");
    assert!(files[2] == *whole, "gpu and file tier files differ");
    assert_eq!(&whole[40..44], &[7, 0, 0, 0], "dimensions in the header");
    assert_eq!(
        u32::from_le_bytes(whole[36..40].try_into().expect("4 bytes")) as usize,
        SEVEN_EDGE_BYTES
    );
    assert_eq!(
        whole.len(),
        HEADER
            + 648 * (NODE_BYTES + 3 * SEVEN_EDGE_BYTES + 4)
            + whole_targets_bytes(648, 3, SEVEN_EDGE_BYTES)
    );
    // Every edge leads to a point of the space, and the last dimension is used.
    let sizes = [3u16, 2, 3, 2, 3, 2, 3];
    let edges = &whole[HEADER + 648 * NODE_BYTES..][..648 * 3 * SEVEN_EDGE_BYTES];
    let mut last_used = false;
    for (edge, record) in edges.chunks_exact(SEVEN_EDGE_BYTES).enumerate() {
        for (dimension, size) in sizes.iter().enumerate() {
            let at = 1 + 2 * dimension;
            let coordinate = u16::from_le_bytes([record[at], record[at + 1]]);
            assert!(
                coordinate < *size,
                "edge {edge}, dimension {dimension}: {coordinate}"
            );
            last_used |= dimension == 6 && coordinate > 0;
        }
    }
    assert!(
        last_used,
        "no edge leads past the first point of dimension 6"
    );
    assert!(
        whole[HEADER + 648 * (NODE_BYTES + 3 * SEVEN_EDGE_BYTES)..]
            .iter()
            .any(|&b| b != 0),
        "nothing was sent in tick 5"
    );

    // The same network in three parts, run together in each tier.
    let mut created: Vec<String> = Vec::new();
    for shard in ["0/3", "1/3", "2/3"] {
        let part = path_str(&dir.path().join(format!("part{}.bin", &shard[..1]))).to_string();
        let create = [SEVEN, "3", &part, "--network", "7d", "--shard", shard];
        let create = [&create[..], &["--model", "built-in"]].concat();
        assert_success_with(&spikke(&create, &[]), "done:");
        created.push(part);
    }
    let whole_path = path_str(&dir.path().join("gpu.bin")).to_string();
    let of_whole = spikke(&["digest", &whole_path], &[]);
    assert_success_with(&of_whole, "at tick 6: ");
    for tier in &TIERS {
        let parts = copies(&created, tier.name);
        let run = together(&parts, &["--ticks", "6", "--model", "built-in"]);
        let output = spikke(&tier.args(&run), &[]);
        assert_success_with(&output, "done: 3 parts overwritten");
        tier.assert_in_parts(&output, 3);
        assert!(
            !text(&output.stdout).contains(" 0 signals between parts"),
            "{}: nothing was exchanged",
            tier.name
        );
        assert!(
            stitch_sections(&parts, 3, SEVEN_EDGE_BYTES, Lists::AsCreated) == sections_of(whole),
            "{}: the parts differ from the whole network",
            tier.name
        );
        let of_parts = spikke(&[&["digest"][..], &together(&parts, &[])].concat(), &[]);
        assert_eq!(
            text(&of_parts.stdout),
            text(&of_whole.stdout),
            "{}: digests",
            tier.name
        );
    }
}

/// A model written for three dimensions creates graphs of two and three, in every tier: the
/// helpers read a dimension the space doesn't have as 0; reading it directly doesn't compile.
#[test]
fn a_model_written_for_more_dimensions_runs_in_a_space_of_fewer() {
    // Node info 0..4: coordinate 0 + 100 · coordinate 2, through the helpers that read a
    // dimension the space doesn't have as 0. Edges lead one step along dimension 2, where
    // there is one.
    const MODEL: &str = r#"
import package::core::structs::{NodeContext, NodeInfo, NodeResult, Signal, EdgeContext, EdgeInfo, EdgeInit, EdgeResult};
import package::core::api::{getCoordinate, getDimensionSize, setCoordinate, setNodeI32};

const CHANNELS: u32 = 1u;

fn initNode(context: NodeContext) -> NodeInfo {
    var info: NodeInfo;
    let value = getCoordinate(context.position, 0u) + 100u * getCoordinate(context.position, 2u);
    setNodeI32(&info, 0u, i32(value));
    return info;
}

fn initEdge(context: EdgeContext) -> EdgeInit {
    var info: EdgeInfo;
    var to = context.source;
    setCoordinate(&to, 2u, (getCoordinate(to, 2u) + 1u) % getDimensionSize(2u));
    return EdgeInit(to, info);
}

fn node(info: NodeInfo, inbox: array<i32, CHANNELS>, context: NodeContext) -> NodeResult {
    return NodeResult(info, 0u);
}

fn edge(info: EdgeInfo, node: NodeInfo, output: u32, context: EdgeContext) -> EdgeResult {
    return EdgeResult(Signal(0u, 0), info, context.destination);
}
"#;
    let dir = tempfile::tempdir().expect("tempdir");
    let model = dir.path().join("wide.wesl");
    fs::write(&model, MODEL).expect("write model");
    // Budgets that put both graphs into each tier, in chunks of 2 nodes.
    const WIDE_TIERS: [Tier; 3] = [
        Tier {
            name: "gpu",
            options: &[],
        },
        Tier {
            name: "ram",
            options: &["--gpu-budget", "100"],
        },
        Tier {
            name: "file",
            options: &["--gpu-budget", "100", "--ram-budget", "300"],
        },
    ];
    // (space, nodes, bytes of an edge, the "to" of node 5's edge)
    for (space, nodes, edge_bytes, to) in [
        ("4x3", 12usize, 10usize, vec![1u16, 1]),
        ("4x3x2", 24, 12, vec![1, 1, 1]),
    ] {
        for tier in &WIDE_TIERS {
            let case = format!("{space} {}", tier.name);
            let out = dir.path().join(format!("{space}.{}.bin", tier.name));
            let create = [space, "1", path_str(&out), "--model", path_str(&model)];
            let output = spikke(&tier.args(&create), &[]);
            assert_success_with(&output, "done:");
            tier.assert_in(&output);
            let file = fs::read(&out).expect("read graph");
            for node in 0..nodes {
                let expected = (node % 4 + 100 * (node / 12)) as i32;
                let at = HEADER + node * NODE_BYTES + 1;
                assert_eq!(i32_at(&file, at), expected, "{case}: node {node}");
            }
            let edge = &file[HEADER + nodes * NODE_BYTES + 5 * edge_bytes..][..edge_bytes];
            let stored: Vec<u16> = edge[1..edge_bytes - 5]
                .chunks_exact(2)
                .map(|pair| u16::from_le_bytes([pair[0], pair[1]]))
                .collect();
            assert_eq!(stored, to, "{case}: where node 5 leads");
        }
    }
    // Reading the coordinate directly doesn't compile where the space has no such dimension.
    let direct = dir.path().join("direct.wesl");
    let source = MODEL.replace("getCoordinate(context.position, 2u)", "context.position[2]");
    fs::write(&direct, source).expect("write model");
    let out = dir.path().join("refused.bin");
    let create = ["4x3", "1", path_str(&out), "--model", path_str(&direct)];
    assert_failure_with(&spikke(&create, &[]), "Accessing index 2 is out of");
    assert!(!out.exists(), "a refused run created a file");
}

/// The three parts of a network (of [`RING_MODEL`] and of the built-in model) run together give
/// the bytes of the whole network run in one file: six ticks in each tier, and four in the gpu
/// tier then two in the ram tier; the digest of the parts is that of the whole, reading changes
/// nothing, a part alone has no digest, and another tick gives another digest.
#[test]
fn parts_run_together_give_the_same_bytes_as_the_whole_network() {
    let dir = tempfile::tempdir().expect("tempdir");
    let mut digests: Vec<String> = Vec::new();
    for (model, channels, id) in [(RING_MODEL, 2, "a1"), ("built-in", 1, "b2")] {
        let (whole, parts) = create_whole_and_parts(dir.path(), model, id);
        // New parts are the whole network, cut in three.
        let created = fs::read(&whole).expect("read whole");
        assert!(
            stitch(&parts, channels) == sections_of(&created),
            "{id}: new parts"
        );

        let run = [&whole[..], "--model", model, "--ticks", "6"];
        assert_success_with(&spikke(&run, &[]), "now at tick 6");
        let six = fs::read(&whole).expect("read whole");
        // Copies of the new parts, six ticks together in each tier.
        for tier in &TIERS {
            let in_tier = copies(&parts, tier.name);
            let run = together(&in_tier, &["--model", model, "--ticks", "6"]);
            let output = spikke(&tier.args(&run), &[]);
            assert_success_with(&output, "done: 3 parts overwritten");
            tier.assert_in_parts(&output, 3);
            let case = format!("{id} {}", tier.name);
            assert!(
                !text(&output.stdout).contains(" 0 signals between parts"),
                "{case}: nothing was exchanged"
            );
            assert!(
                stitch(&in_tier, channels) == sections_of(&six),
                "{case}: the parts differ from the whole network"
            );
        }
        // The parts: four ticks on the GPU alone, then two streamed through it in chunks.
        for (ticks, options) in [("4", &[][..]), ("2", &["--gpu-budget", "12000"][..])] {
            let mut run: Vec<&str> = parts.iter().map(String::as_str).collect();
            run.extend(["--model", model, "--ticks", ticks]);
            run.extend(options);
            let output = spikke(&run, &[]);
            assert_success_with(&output, "done: 3 parts overwritten");
            let tier = if options.is_empty() {
                "tier: gpu"
            } else {
                "tier: ram"
            };
            assert_success_with(&output, tier);
            assert!(
                !text(&output.stdout).contains(" 0 signals between parts"),
                "{id}: nothing was exchanged"
            );
        }
        // The digest of the parts is the digest of the whole network, and reading changes
        // neither.
        let before = fs::read(&parts[0]).expect("read part");
        let of_whole = spikke(&["digest", &whole], &[]);
        assert_success_with(
            &of_whole,
            &format!("network 00000000000000{id} at tick 6: "),
        );
        let mut together: Vec<&str> = vec!["digest"];
        together.extend(parts.iter().rev().map(String::as_str));
        let of_parts = spikke(&together, &[]);
        assert_eq!(
            text(&of_parts.stdout),
            text(&of_whole.stdout),
            "{id}: digests"
        );
        assert_eq!(
            text(&of_whole.stdout).trim().len(),
            "network  at tick 6: ".len() + 16 + 64
        );
        assert_failure_with(&spikke(&["digest", &parts[0]], &[]), "missing: part 1, 2");
        assert!(
            fs::read(&parts[0]).expect("read part") == before,
            "digest wrote"
        );
        digests.push(text(&of_whole.stdout));

        let whole_path = whole.clone();
        let whole = fs::read(&whole).expect("read whole");
        assert!(
            stitch(&parts, channels) == sections_of(&whole),
            "{id}: the parts differ from the whole network"
        );
        for part in &parts {
            let bytes = fs::read(part).expect("read part");
            assert_eq!(bytes[80..88], 6u64.to_le_bytes(), "tick count of {part}");
            assert_eq!(bytes[12..16], [0; 4], "status of {part}");
        }
        // One more tick is another state.
        let run = [&whole_path[..], "--model", model];
        assert_success_with(&spikke(&run, &[]), "now at tick 7");
        let later = spikke(&["digest", &whole_path], &[]);
        assert_success_with(&later, "at tick 7: ");
        let (now, then) = (text(&later.stdout), digests.last().expect("a digest"));
        assert_ne!(
            now[now.len() - 65..],
            then[then.len() - 65..],
            "{id}: digest"
        );
    }
}

/// The paths of the three shard files `spikke create` makes beside `dir/net.yaml`.
fn net_parts(dir: &Path) -> Vec<String> {
    (0..3)
        .map(|shard| path_str(&dir.join(format!("net.{shard}of3.bin"))).to_string())
        .collect()
}

/// A network file gives its shards sizes of their own: 600, 300 and 101 nodes of a 7x11x13
/// network of [`RING_MODEL`]. `spikke create NETWORK` makes the three beside the file, each
/// saying where it starts; put together they are the whole network created with flags, with its
/// digest, and they stay it over 5 ticks run together in each tier.
#[test]
fn unequal_shards_from_a_network_file_give_the_whole_network() {
    let dir = tempfile::tempdir().expect("tempdir");
    // The network file names its model from its own folder.
    fs::copy(RING_MODEL, dir.path().join("ring.wesl")).expect("copy the model");
    let network = dir.path().join("net.yaml");
    let described = format!(
        "network: a7\nspace: {SPACE}\nedges: 3\nmodel: ring.wesl\n\
         shards: [{{nodes: 600}}, {{nodes: 300}}, {{}}]\n"
    );
    fs::write(&network, described).expect("write the network file");
    let whole = path_str(&dir.path().join("whole.bin")).to_string();
    let create = [SPACE, "3", &whole, "--model", RING_MODEL, "--network", "a7"];
    assert_success_with(&spikke(&create, &[]), "done:");

    let output = spikke(&["create", path_str(&network)], &[]);
    assert_success_with(&output, "done:");
    let parts = net_parts(dir.path());
    let word = |bytes: &[u8], at: usize| {
        u64::from_le_bytes(bytes[at..at + 8].try_into().expect("8 bytes"))
    };
    for (shard, (first, nodes)) in [(0, 600), (600, 300), (900, 101)].into_iter().enumerate() {
        let bytes = fs::read(&parts[shard]).expect("read part");
        assert_eq!(
            (word(&bytes, 88), word(&bytes, 16)),
            (first, nodes),
            "shard {shard}: its first node and how many it holds"
        );
        let line = format!(
            "network 00000000000000a7, shard {shard}/3: nodes {first}..{} of 1001",
            first + nodes
        );
        assert_success_with(&output, &line);
    }
    let created = fs::read(&whole).expect("read whole");
    assert!(stitch(&parts, 2) == sections_of(&created), "new parts");
    let of_whole = digest_of(std::slice::from_ref(&whole));
    assert!(of_whole.starts_with("network 00000000000000a7 at tick 0: "));
    assert_eq!(digest_of(&parts), of_whole, "digests of the new files");

    for tier in &TIERS {
        let whole_in_tier = copies(std::slice::from_ref(&whole), tier.name);
        let run = together(&whole_in_tier, &["--model", RING_MODEL, "--ticks", "5"]);
        let output = spikke(&tier.args(&run), &[]);
        assert_success_with(&output, "now at tick 5");
        tier.assert_in(&output);
        let in_tier = copies(&parts, tier.name);
        let run = together(&in_tier, &["--model", RING_MODEL, "--ticks", "5"]);
        let output = spikke(&tier.args(&run), &[]);
        assert_success_with(&output, "done: 3 parts overwritten");
        tier.assert_in_parts(&output, 3);
        assert!(
            !text(&output.stdout).contains(" 0 signals between parts"),
            "{}: nothing was exchanged",
            tier.name
        );
        let after = fs::read(&whole_in_tier[0]).expect("read whole");
        assert!(
            stitch(&in_tier, 2) == sections_of(&after),
            "{}: the parts differ from the whole network",
            tier.name
        );
        let of_whole = digest_of(&whole_in_tier);
        assert!(of_whole.contains(" at tick 5: "), "{of_whole}");
        assert_eq!(digest_of(&in_tier), of_whole, "{}: digests", tier.name);
    }
}

/// `spikke create NETWORK --shard K` makes one shard, found by its number from any working
/// folder: beside the network file, or where the replica of that shard says (`file`, with its
/// budgets), or in `OUT`. A file that exists is refused, and `create NETWORK` makes no shard
/// when one of them is there.
#[test]
fn create_from_a_network_file_finds_a_shard_by_its_number() {
    let dir = tempfile::tempdir().expect("tempdir");
    let elsewhere = tempfile::tempdir().expect("tempdir");
    let network = dir.path().join("net.yaml");
    let described = format!("space: {SPACE}\nedges: 3\nshards: 3\n");
    fs::write(&network, &described).expect("write the network file");
    let shard_1 = ["create", path_str(&network), "--shard", "1"];
    let output = spikke_in(elsewhere.path(), &shard_1, &[]);
    assert_success_with(&output, "shard 1/3: nodes 333..667 of 1001");
    let parts = net_parts(dir.path());
    assert!(Path::new(&parts[1]).exists(), "the shard beside net.yaml");
    assert!(!Path::new(&parts[0]).exists() && !Path::new(&parts[2]).exists());
    let left = fs::read_dir(elsewhere.path())
        .expect("read the folder")
        .count();
    assert_eq!(left, 0, "nothing is made in the working folder");
    // A file that exists is refused, and all the shards are made or none.
    assert_failure_with(&spikke_in(elsewhere.path(), &shard_1, &[]), "exists");
    let every = spikke(&["create", path_str(&network)], &[]);
    assert_failure_with(&every, "net.1of3.bin exists");
    assert!(!Path::new(&parts[0]).exists() && !Path::new(&parts[2]).exists());
    assert_failure_with(
        &spikke(&["create", path_str(&network), "--shard", "9"], &[]),
        "shard 9 is not a shard of the network",
    );
    let one_out = path_str(&dir.path().join("all.bin")).to_string();
    assert_failure_with(
        &spikke(&["create", path_str(&network), &one_out], &[]),
        "OUT names one file",
    );

    // The replica of shard 1 says where its file is, from the folder of the network file, and
    // what its machine runs with.
    let mut replicas = String::from("replicas:\n");
    for (shard, name) in ["0a", "1a", "2a"].into_iter().enumerate() {
        let key = new_key(&dir.path().join(format!("{name}.key")));
        replicas.push_str(&replica_entry(name, shard, &free_address(), &key));
        if shard == 1 {
            replicas.push_str("    file: data/p1.bin\n    gpu-budget: 12000\n");
        }
    }
    let placed = dir.path().join("placed.yaml");
    fs::write(&placed, format!("{described}{replicas}")).expect("write the network file");
    fs::create_dir(dir.path().join("data")).expect("a folder");
    let shard_1 = ["create", path_str(&placed), "--shard", "1"];
    let output = spikke_in(elsewhere.path(), &shard_1, &[]);
    assert_success_with(&output, "shard 1/3: nodes 333..667 of 1001");
    assert_success_with(&output, "tier: ram");
    assert!(dir.path().join("data/p1.bin").exists(), "where 1a says");
    // By its name too; OUT and a budget on the command line come first.
    let out = path_str(&elsewhere.path().join("out.bin")).to_string();
    let named = ["create", path_str(&placed), &out, "--replica", "1a"];
    let output = spikke(&[&named[..], &["--gpu-budget", "1G"]].concat(), &[]);
    assert_success_with(&output, "shard 1/3: nodes 333..667 of 1001");
    assert_success_with(&output, "tier: gpu");
    assert!(Path::new(&out).exists(), "OUT");
    assert_failure_with(
        &spikke(&["create", path_str(&placed), "--replica", "9z"], &[]),
        "no replica is named '9z'",
    );
}

/// Shards whose sizes don't add up to the space are refused with the line of the file that
/// gives them, and nothing is created.
#[test]
fn a_network_file_whose_sizes_do_not_add_up_is_refused() {
    let dir = tempfile::tempdir().expect("tempdir");
    let network = dir.path().join("net.yaml");
    let described = format!("space: {SPACE}\nedges: 3\nshards: [{{nodes: 600}}, {{nodes: 300}}]\n");
    fs::write(&network, described).expect("write the network file");
    let output = spikke(&["create", path_str(&network)], &[]);
    assert_failure_with(&output, "the shards hold 900 nodes and the space has 1001");
    assert_failure_with(&output, "net.yaml: line 3");
    let made = fs::read_dir(dir.path()).expect("read the folder").count();
    assert_eq!(made, 1, "only the network file is in the folder");
}

/// Parts of one network cut two ways aren't a network: shard 0 of three equal shards (333
/// nodes) with shards 1 and 2 of the 600, 300 and 101 split, same id, model and space, are
/// refused together with the place where they stop following each other.
#[test]
fn parts_of_different_splits_are_not_one_network() {
    let dir = tempfile::tempdir().expect("tempdir");
    let network = dir.path().join("net.yaml");
    let described = format!(
        "network: a8\nspace: {SPACE}\nedges: 3\nmodel: {STILL_MODEL}\n\
         shards: [{{nodes: 600}}, {{nodes: 300}}, {{}}]\n"
    );
    fs::write(&network, described).expect("write the network file");
    assert_success_with(&spikke(&["create", path_str(&network)], &[]), "done:");
    let unequal = net_parts(dir.path());
    let third = path_str(&dir.path().join("third.bin")).to_string();
    let create = [SPACE, "3", &third, "--network", "a8", "--shard", "0/3"];
    assert_success_with(&spikke(&create, &[]), "done:");
    let before = fs::read(&unequal[1]).expect("read");
    let output = spikke(&[&third[..], &unequal[1], &unequal[2]], &[]);
    assert_failure_with(&output, "holds nodes 0..333 and");
    assert_failure_with(&output, "starts at node 600");
    assert_failure_with(&output, "follow each other without gaps or overlap");
    assert!(
        fs::read(&unequal[1]).expect("read") == before,
        "a refused run wrote"
    );
    // The three of one split run together.
    assert_success_with(
        &spikke(&together(&unequal, &[]), &[]),
        "done: 3 parts overwritten",
    );
}

/// A part run alone is warned that what it sends to the other parts is lost, and runs the same
/// in every tier; then the parts are out of step and refused together, as are a missing part, a
/// part named twice, two copies of one part, a whole network and a part of another network.
#[test]
fn a_part_run_alone_loses_what_it_sends_and_falls_out_of_step() {
    let dir = tempfile::tempdir().expect("tempdir");
    let (whole, parts) = create_whole_and_parts(dir.path(), RING_MODEL, "c3");

    // The gpu tier runs the part itself, the others a copy of it.
    let part_copies = [
        parts[0].clone(),
        copies(&parts[..1], "ram").remove(0),
        copies(&parts[..1], "file").remove(0),
    ];
    let mut alone: Vec<Vec<u8>> = Vec::new();
    for (tier, part) in TIERS.iter().zip(&part_copies) {
        let output = spikke(&tier.args(&[part, "--model", RING_MODEL]), &[]);
        assert_success_with(&output, "now at tick 1");
        tier.assert_in(&output);
        assert!(
            text(&output.stderr).contains(
                "runs alone: what it sends to the other parts is lost, and the other parts' \
                 incoming lists stop matching its edges that move"
            ),
            "{}: no warning in:\n{}",
            tier.name,
            text(&output.stderr)
        );
        alone.push(fs::read(part).expect("read"));
    }
    assert!(alone[1] == alone[0], "the ram tier differs");
    assert!(alone[2] == alone[0], "the file tier differs");
    let before: Vec<Vec<u8>> = parts.iter().map(|p| fs::read(p).expect("read")).collect();

    let together: Vec<&str> = parts.iter().map(String::as_str).collect();
    let run = [&together[..], &["--model", RING_MODEL]].concat();
    assert_failure_with(&spikke(&run, &[]), "run together from the same tick");
    let run = [&together[1..], &["--model", RING_MODEL]].concat();
    assert_failure_with(&spikke(&run, &[]), "missing: part 0");
    let run = [&together[1..], &[&parts[1][..], "--model", RING_MODEL]].concat();
    assert_failure_with(&spikke(&run, &[]), "is named twice");
    let copy = path_str(&dir.path().join("copy.bin")).to_string();
    fs::copy(&parts[1], &copy).expect("copy");
    let run = [&together[1..], &[&copy[..], "--model", RING_MODEL]].concat();
    assert_failure_with(&spikke(&run, &[]), "are the same part");
    let run = [&together[1..], &[&whole[..], "--model", RING_MODEL]].concat();
    assert_failure_with(&spikke(&run, &[]), "aren't parts of one network");

    let other = path_str(&dir.path().join("other.bin")).to_string();
    let create = [SPACE, "3", &other, "--model", RING_MODEL, "--shard", "0/3"];
    assert_success_with(&spikke(&create, &[]), "done:");
    let run = [&together[1..], &[&other[..], "--model", RING_MODEL]].concat();
    assert_failure_with(&spikke(&run, &[]), "parts of different networks");

    for (part, before) in parts.iter().zip(&before) {
        assert!(fs::read(part).expect("read") == *before, "{part} changed");
    }
}

/// A process a test started: one still running when this is dropped (a test that failed, or
/// returned, before it waited) is killed, and every one is waited for, so no test leaves a
/// process of its own behind.
struct Spawned(Option<std::process::Child>);

impl Spawned {
    /// Waits for the process to end and returns what it printed.
    fn wait_with_output(mut self) -> std::io::Result<Output> {
        self.0
            .take()
            .expect("a process is waited for once")
            .wait_with_output()
    }
}

impl std::ops::Deref for Spawned {
    type Target = std::process::Child;

    fn deref(&self) -> &std::process::Child {
        self.0.as_ref().expect("a process not waited for yet")
    }
}

impl std::ops::DerefMut for Spawned {
    fn deref_mut(&mut self) -> &mut std::process::Child {
        self.0.as_mut().expect("a process not waited for yet")
    }
}

impl Drop for Spawned {
    fn drop(&mut self) {
        if let Some(child) = self.0.as_mut() {
            if matches!(child.try_wait(), Ok(None)) {
                let _ = child.kill();
            }
            let _ = child.wait();
        }
    }
}

/// Starts the binary with `args` and extra environment variables, with its output captured;
/// the caller waits for it. The budgets are those of the chunks, as with [`spikke`].
fn start_spikke(args: &[&str], env: &[(&str, &str)]) -> Spawned {
    start_spikke_in(None, args, env)
}

/// [`start_spikke`] from the working folder `folder`, when it isn't the tests' own.
fn start_spikke_in(folder: Option<&Path>, args: &[&str], env: &[(&str, &str)]) -> Spawned {
    let mut command = Command::new(env!("CARGO_BIN_EXE_spikke"));
    command.args(args);
    if let Some(folder) = folder {
        command.current_dir(folder);
    }
    command.env(STATE_DIR, state_dir());
    command.env(CHUNK_BUDGETS.0, CHUNK_BUDGETS.1);
    for (key, value) in env {
        command.env(key, value);
    }
    let child = command
        .stdout(std::process::Stdio::piped())
        .stderr(std::process::Stdio::piped())
        .spawn()
        .expect("spikke binary starts");
    Spawned(Some(child))
}

/// The three tiers for the replicas of a [`TestRun`], each of which prints its plan line as a
/// run of one process does ([`Tier::assert_in`]): the budgets of [`TIERS`]. A replica's shard (a
/// third of `SPACE`: 333 or 334 nodes, about 19 KB of records and inboxes) is in the `ram` tier
/// with a GPU budget of 6060 bytes, which holds 36 of its nodes, so a tick runs in 10 chunks; and
/// in the `file` tier with a RAM budget of 16 KiB on top, less than its records and inboxes.
const SHARD_TIERS: &[Tier; 3] = &TIERS;

/// The tiers for the replicas of a [`TestRun`] of a [`NUDGE_MODEL`] network: those of
/// [`SHARD_TIERS`], with room in the `file` tier's RAM budget for a tick's edits on top (333
/// nodes ask for 2 edits of 48 bytes each), which the file tier holds whole.
const EDIT_SHARD_TIERS: [Tier; 3] = [
    Tier {
        name: "gpu",
        options: &[],
    },
    Tier {
        name: "ram",
        options: &RAM_TIER,
    },
    Tier {
        name: "file",
        options: &["--gpu-budget", "6060", "--ram-budget", "48K"],
    },
];

/// The network id of scenario `id` run in `tier`: `id` and the tier's place in [`SHARD_TIERS`],
/// so the runs of one scenario in different tiers share no file and nothing a run keeps.
fn id_in(id: &str, tier: &Tier) -> String {
    let place = SHARD_TIERS
        .iter()
        .position(|shard_tier| shard_tier.name == tier.name)
        .unwrap_or_else(|| panic!("{} is not a tier of SHARD_TIERS", tier.name));
    format!("{id}{place}")
}

/// The entry of a replica in the `replicas` list of a network file: who it is, its name
/// first. What it says of its own machine goes on the lines after it.
fn replica_entry(name: &str, shard: usize, address: &str, key: &str) -> String {
    format!("  - name: {name}\n    shard: {shard}\n    address: {address}\n    key: {key}\n")
}

/// The network file `text` without the entry of replica `name`: its `- name` line and the
/// lines after it, up to the next entry.
fn without_replica(text: &str, name: &str) -> String {
    let first = format!("  - name: {name}");
    let lines: Vec<&str> = text.lines().collect();
    let at = lines
        .iter()
        .position(|line| *line == first)
        .unwrap_or_else(|| panic!("no replica {name} in:\n{text}"));
    let rest = &lines[at + 1..];
    let entry = rest
        .iter()
        .position(|line| line.starts_with("  - "))
        .unwrap_or(rest.len());
    let mut kept: Vec<&str> = lines[..at].to_vec();
    kept.extend(&rest[entry..]);
    format!("{}\n", kept.join("\n"))
}

/// One replica of a test run: its name, its shard file and its key file.
struct TestReplica {
    name: String,
    file: String,
    key: String,
}

/// A run of replicas of the three shards of a `SPACE` network.
struct TestRun {
    /// The whole network in one file, to compare with.
    whole: String,
    /// The run's network file: it names the model, and every replica's shard file and key.
    network: String,
    model: String,
    replicas: Vec<TestReplica>,
    /// What the run's failures name it by: its network, and its tier when it has one.
    label: String,
}

impl TestRun {
    /// Creates network `id` with `model`, whole and as three shards, with `groups[k]` replicas
    /// of shard `k` (named `0a`, `0b`, …, each with a copy of the shard file and a key), and
    /// the network file, to which `settings` (lines of YAML) is added: three shards that say
    /// nothing of themselves, unless `settings` has a `shards` of its own. The file names the
    /// model, and for every replica its shard file and its key file.
    fn new(dir: &Path, model: &str, id: &str, groups: [usize; 3], settings: &str) -> TestRun {
        let (whole, parts) = create_whole_and_parts(dir, model, id);
        let mut manifest = format!("network: {id}\nspace: {SPACE}\nedges: 3\n");
        if model != "built-in" {
            manifest.push_str(&format!("model: {model}\n"));
        }
        if !settings.lines().any(|line| line.starts_with("shards:")) {
            manifest.push_str("shards: 3\n");
        }
        if !settings.is_empty() {
            manifest.push_str(&format!("{settings}\n"));
        }
        manifest.push_str("replicas:\n");
        let mut replicas = Vec::new();
        for (shard, (part, &size)) in parts.iter().zip(&groups).enumerate() {
            for letter in ["a", "b", "c"].iter().take(size) {
                let name = format!("{shard}{letter}");
                let file = path_str(&dir.join(format!("{id}.{name}.bin"))).to_string();
                fs::copy(part, &file).expect("copy the shard");
                let key = path_str(&dir.join(format!("{id}.{name}.key"))).to_string();
                let public = new_key(Path::new(&key));
                manifest.push_str(&replica_entry(&name, shard, &free_address(), &public));
                manifest.push_str(&format!("    file: {file}\n    identity: {key}\n"));
                replicas.push(TestReplica { name, file, key });
            }
        }
        let path = path_str(&dir.join(format!("{id}.yaml"))).to_string();
        fs::write(&path, manifest).expect("write the network file");
        TestRun {
            whole,
            network: path,
            model: model.to_string(),
            replicas,
            label: format!("network {id}"),
        }
    }

    /// [`TestRun::new`] for a run whose replicas are all in `tier`: network [`id_in`]`(id, tier)`,
    /// whose failures name the tier.
    fn new_in(
        dir: &Path,
        tier: &Tier,
        model: &str,
        id: &str,
        groups: [usize; 3],
        settings: &str,
    ) -> TestRun {
        let mut run = TestRun::new(dir, model, &id_in(id, tier), groups, settings);
        run.label = format!("{} in the {} tier", run.label, tier.name);
        run
    }

    fn replica(&self, name: &str) -> &TestReplica {
        self.replicas
            .iter()
            .find(|replica| replica.name == name)
            .expect("a replica of the run")
    }

    /// Starts replica `name` for `ticks` ticks.
    fn start(&self, name: &str, ticks: &str, env: &[(&str, &str)]) -> Spawned {
        self.start_with(name, ticks, &[], env)
    }

    /// Starts replica `name` for `ticks` ticks with the options `more` besides.
    fn start_with(&self, name: &str, ticks: &str, more: &[&str], env: &[(&str, &str)]) -> Spawned {
        let mut args = vec![
            "run",
            &self.network[..],
            "--replica",
            name,
            "--ticks",
            ticks,
        ];
        args.extend(more);
        start_spikke(&args, env)
    }

    /// Starts replica `name` for `ticks` ticks in `tier`: the tier's options, then `more`.
    fn start_in(
        &self,
        tier: &Tier,
        name: &str,
        ticks: &str,
        more: &[&str],
        env: &[(&str, &str)],
    ) -> Spawned {
        self.start_with(name, ticks, &[tier.options, more].concat(), env)
    }

    /// Runs the whole network in its one file for `ticks` ticks.
    fn run_whole(&self, ticks: u64) {
        let ticks = ticks.to_string();
        let run = [&self.whole[..], "--model", &self.model, "--ticks", &ticks];
        assert_success_with(&spikke(&run, &[]), "done:");
    }

    /// [`TestRun::assert_equal_to_whole`] for a network of one inbox value per node whose
    /// edges moved, or were added: each replica's lists are those of the whole network's
    /// nodes it holds, and its section holds them and holes of zeros ([`Lists::Moved`]).
    fn assert_moved_equal_to_whole(&self, tick: u64) {
        let whole = fs::read(&self.whole).expect("read whole");
        let label = &self.label;
        for letter in ["a", "b", "c"] {
            let files = self.files_of(letter);
            assert!(
                stitch_sections(&files, 3, EDGE_BYTES, Lists::Moved)
                    == sections_with(&whole, Lists::Moved),
                "{label}: replicas '{letter}' differ from the whole network"
            );
            for file in &files {
                let bytes = fs::read(file).expect("read shard");
                assert_eq!(bytes[80..88], tick.to_le_bytes(), "{label}: tick of {file}");
                assert_eq!(bytes[12..16], [0; 4], "{label}: status of {file}");
            }
        }
    }

    /// The files of replicas `letter` of the three shards, those of `a` where a shard has no
    /// such replica.
    fn files_of(&self, letter: &str) -> Vec<String> {
        (0..3)
            .map(|shard| {
                let name = format!("{shard}{letter}");
                let found = self.replicas.iter().find(|replica| replica.name == name);
                found
                    .unwrap_or(self.replica(&format!("{shard}a")))
                    .file
                    .clone()
            })
            .collect()
    }

    /// Asserts that every replica's file is its shard of the whole network's file, at tick
    /// `tick`.
    fn assert_equal_to_whole(&self, tick: u64, channels: usize) {
        let whole = fs::read(&self.whole).expect("read whole");
        for letter in ["a", "b", "c"] {
            let files: Vec<String> = (0..3)
                .map(|shard| {
                    let name = format!("{shard}{letter}");
                    let found = self.replicas.iter().find(|replica| replica.name == name);
                    found
                        .unwrap_or(self.replica(&format!("{shard}a")))
                        .file
                        .clone()
                })
                .collect();
            assert!(
                stitch(&files, channels) == sections_of(&whole),
                "{}: replicas '{letter}' differ from the whole network",
                self.label
            );
            for file in &files {
                let bytes = fs::read(file).expect("read shard");
                let label = &self.label;
                assert_eq!(
                    bytes[80..88],
                    tick.to_le_bytes(),
                    "{label}: tick count of {file}"
                );
                assert_eq!(bytes[12..16], [0; 4], "{label}: status of {file}");
            }
        }
    }
}

/// Waits for every started replica and returns their outputs in the same order. If they take
/// longer than two minutes they are stopped, and the test fails with what they printed: a
/// replica that waits for one that never came up would wait for good.
fn finish(mut children: Vec<Spawned>) -> Vec<Output> {
    let started = std::time::Instant::now();
    let mut late = false;
    while !children
        .iter_mut()
        .all(|child| child.try_wait().expect("wait").is_some())
    {
        if started.elapsed().as_secs() > 120 {
            late = true;
            for child in &mut children {
                let _ = child.kill();
            }
            break;
        }
        std::thread::sleep(std::time::Duration::from_millis(50));
    }
    let outputs: Vec<Output> = children
        .into_iter()
        .map(|child| child.wait_with_output().expect("the replica ends"))
        .collect();
    if late {
        let all: Vec<String> = outputs
            .iter()
            .map(|output| {
                let (out, err) = (text(&output.stdout), text(&output.stderr));
                format!("[{}]\n{out}\n{err}", output.status)
            })
            .collect();
        panic!("the replicas didn't end:\n{}", all.join("\n----\n"));
    }
    outputs
}

/// Stops every started replica and returns what each printed: for a test that gives up on a run.
fn finish_now(mut children: Vec<Spawned>) -> Vec<Output> {
    for child in &mut children {
        let _ = child.kill();
    }
    finish(children)
}

/// The three shards of a network, each run for 6 ticks by a process of its own (one replica
/// each, a quorum of 1), with the [`RING_MODEL`] and with the built-in model: every process
/// sends signals to the others, and the files are those of the whole network after 6 ticks.
/// Every replica of the run is in the same tier, in each tier in turn.
#[test]
fn shards_in_processes_of_their_own_give_the_same_bytes_as_the_whole_network() {
    let dir = tempfile::tempdir().expect("tempdir");
    for tier in SHARD_TIERS {
        for (model, channels, id) in [(RING_MODEL, 2, "d1"), ("built-in", 1, "d2")] {
            let run = TestRun::new_in(dir.path(), tier, model, id, [1, 1, 1], "");
            let children = ["0a", "1a", "2a"].map(|name| run.start_in(tier, name, "6", &[], &[]));
            for output in finish(children.into()) {
                assert_success_with(&output, "now at tick 6, 6 tick(s) from tick 0");
                assert_success_with(&output, "quorum 1 of 1 replica(s)");
                tier.assert_in(&output);
                assert!(
                    !text(&output.stdout).contains(" 0 signals sent"),
                    "{}: nothing was sent in:\n{}",
                    run.label,
                    text(&output.stdout)
                );
            }
            run.run_whole(6);
            run.assert_equal_to_whole(6, channels);
        }
    }
}

/// The tiers for replicas of shards of 600, 300 and 101 nodes of `SPACE`: the budgets of
/// [`SHARD_TIERS`], with a RAM budget for the `file` tier that the smallest shard (about 6 KB of
/// records and inboxes) doesn't fit in either.
const UNEQUAL_SHARD_TIERS: [Tier; 3] = [
    Tier {
        name: "gpu",
        options: &[],
    },
    Tier {
        name: "ram",
        options: &RAM_TIER,
    },
    Tier {
        name: "file",
        options: &["--gpu-budget", "6060", "--ram-budget", "4K"],
    },
];

/// A folder `name` in `dir` with a network file, `net.yaml`, of network `id`: `SPACE` with 3
/// edges per node and `model`, the shards `shards` describes, and a replica for each of three
/// shards (`0a`, `1a`, `2a`) whose key file is in the folder, named from it (`0a.key`).
/// `more(shard)` is added to each replica's entry. Returns the network file's path.
fn network_folder(
    dir: &Path,
    name: &str,
    id: &str,
    model: &str,
    shards: &str,
    more: impl Fn(usize) -> String,
) -> String {
    let folder = dir.join(name);
    fs::create_dir(&folder).expect("a folder");
    let mut described =
        format!("network: {id}\nspace: {SPACE}\nedges: 3\nshards: {shards}\nreplicas:\n");
    if model != "built-in" {
        described.insert_str(0, &format!("model: {model}\n"));
    }
    for (shard, name) in ["0a", "1a", "2a"].into_iter().enumerate() {
        let key = new_key(&folder.join(format!("{name}.key")));
        described.push_str(&replica_entry(name, shard, &free_address(), &key));
        described.push_str(&format!("    identity: {name}.key\n{}", more(shard)));
    }
    let network = folder.join("net.yaml");
    fs::write(&network, described).expect("write the network file");
    path_str(&network).to_string()
}

/// Replicas of shards of sizes of their own: 600, 300 and 101 nodes of a [`RING_MODEL`]
/// network, created from its network file, each run for 10 ticks by a replica found by its
/// shard's number. Every replica of a run is in the same tier, in each tier in turn; the files
/// are those of the whole network after 10 ticks, with its digest.
#[test]
fn replicas_of_unequal_shards_agree_with_the_whole_network() {
    let dir = tempfile::tempdir().expect("tempdir");
    for tier in &UNEQUAL_SHARD_TIERS {
        let id = id_in("fb", tier);
        let sizes = "[{nodes: 600}, {nodes: 300}, {}]";
        let network = network_folder(dir.path(), tier.name, &id, RING_MODEL, sizes, |_| {
            String::new()
        });
        let folder = dir.path().join(tier.name);
        assert_success_with(&spikke(&["create", &network], &[]), "done:");
        let whole = path_str(&folder.join("whole.bin")).to_string();
        let create = [SPACE, "3", &whole, "--model", RING_MODEL, "--network", &id];
        assert_success_with(&spikke(&create, &[]), "done:");

        let children: Vec<Spawned> = ["0", "1", "2"]
            .iter()
            .map(|shard| {
                let run = ["run", &network[..], "--shard", shard, "--ticks", "10"];
                start_spikke(&tier.args(&run), &[])
            })
            .collect();
        for (shard, output) in finish(children).iter().enumerate() {
            assert_success_with(output, "now at tick 10, 10 tick(s) from tick 0");
            assert_success_with(output, &format!("replica '{shard}a' of shard {shard}/3"));
            tier.assert_in(output);
            assert!(
                !text(&output.stdout).contains(" 0 signals sent"),
                "{}: shard {shard} sent nothing in:\n{}",
                tier.name,
                text(&output.stdout)
            );
        }
        let run = [&whole[..], "--model", RING_MODEL, "--ticks", "10"];
        assert_success_with(&spikke(&run, &[]), "now at tick 10");
        let parts = net_parts(&folder);
        let after = fs::read(&whole).expect("read whole");
        assert!(
            stitch(&parts, 2) == sections_of(&after),
            "{}: the shards differ from the whole network",
            tier.name
        );
        let of_whole = digest_of(std::slice::from_ref(&whole));
        assert!(of_whole.contains(" at tick 10: "), "{of_whole}");
        assert_eq!(digest_of(&parts), of_whole, "{}: digests", tier.name);
    }
}

/// A machine says only which shard it runs: `spikke run NETWORK --shard 1`, from another
/// working folder, is the one replica of shard 1, with the key file and the shard file its
/// entry names from the network file's own folder.
#[test]
fn a_replica_is_found_by_its_shard_number() {
    let dir = tempfile::tempdir().expect("tempdir");
    let elsewhere = tempfile::tempdir().expect("tempdir");
    let placed = |shard: usize| format!("    file: data/p{shard}.bin\n");
    let network = network_folder(dir.path(), "run", "fc", "built-in", "3", placed);
    let folder = dir.path().join("run");
    fs::create_dir(folder.join("data")).expect("a folder");
    assert_success_with(&spikke(&["create", &network, "--shard", "0"], &[]), "done:");
    assert_success_with(
        &spikke(&["create", &network, "--replica", "1a"], &[]),
        "done:",
    );
    assert_success_with(&spikke(&["create", &network, "--shard", "2"], &[]), "done:");
    let file = path_str(&folder.join("data/p1.bin")).to_string();
    assert_eq!(tick_of(&file), 0, "the shard file where 1a's entry says");

    let from = Some(elsewhere.path());
    let children = vec![
        start_spikke(&["run", &network, "--replica", "0a", "--ticks", "3"], &[]),
        start_spikke_in(
            from,
            &["run", &network, "--shard", "1", "--ticks", "3"],
            &[],
        ),
        start_spikke(&["run", &network, "--shard", "2", "--ticks", "3"], &[]),
    ];
    let outputs = finish(children);
    for output in &outputs {
        assert_success_with(output, "now at tick 3, 3 tick(s) from tick 0");
    }
    assert_success_with(&outputs[1], "replica '1a' of shard 1/3");
    assert_eq!(tick_of(&file), 3, "1a ran the file its entry names");
    let left = fs::read_dir(elsewhere.path())
        .expect("read the folder")
        .count();
    assert_eq!(left, 0, "nothing is made in the working folder");
}

/// A replica started before its shard file exists is told which file is missing and the
/// command that makes it; that command makes it.
#[test]
fn a_replica_without_its_file_is_told_to_create_it() {
    let dir = tempfile::tempdir().expect("tempdir");
    let network = network_folder(dir.path(), "run", "fd", "built-in", "3", |_| String::new());
    let advice = format!("spikke create {network} --replica 1a");
    for command in ["run", "sync"] {
        let output = spikke(&[command, &network, "--shard", "1"], &[]);
        assert_failure_with(&output, "net.1of3.bin is not there");
        assert_failure_with(&output, &advice);
    }
    let made = dir.path().join("run").join("net.1of3.bin");
    assert!(!made.exists(), "a refused run made the file");
    let follow: Vec<&str> = advice.split(' ').skip(1).collect();
    assert_success_with(&spikke(&follow, &[]), "shard 1/3: nodes 333..667 of 1001");
    assert!(made.exists(), "the command of the message makes the file");
}

/// A shard file made for another split of the network is refused by the replica it is given
/// to: shard 0 of three equal shards (333 nodes) against a network file that gives shard 0
/// 600.
#[test]
fn a_shard_file_of_another_split_is_refused_by_its_replica() {
    let dir = tempfile::tempdir().expect("tempdir");
    let sizes = "[{nodes: 600}, {nodes: 300}, {}]";
    let network = network_folder(dir.path(), "run", "fe", STILL_MODEL, sizes, |_| {
        String::new()
    });
    let third = path_str(&dir.path().join("run").join("net.0of3.bin")).to_string();
    let create = [SPACE, "3", &third, "--network", "fe", "--shard", "0/3"];
    assert_success_with(&spikke(&create, &[]), "nodes 0..333 of 1001");
    let before = fs::read(&third).expect("read");
    for command in ["run", "sync"] {
        let output = spikke(&[command, &network, "--shard", "0"], &[]);
        assert_failure_with(&output, "holds nodes 0..333");
        assert_failure_with(&output, "gives shard 0 the nodes 0..600");
        assert_failure_with(&output, "another split of the network");
    }
    assert!(fs::read(&third).expect("read") == before, "a refusal wrote");
}

/// Three replicas, one per shard, of a [`RING_MODEL`] network, where `0a` and `1a` can't reach
/// each other: both ask `2a` to pass their questions on, and `2a`, which asks nobody, passes
/// them on. Every replica of the run is in the same tier, in each tier in turn; the files are
/// those of the whole network after 6 ticks.
#[test]
fn replicas_that_cannot_reach_each_other_talk_through_a_third() {
    let dir = tempfile::tempdir().expect("tempdir");
    for tier in SHARD_TIERS {
        let run = TestRun::new_in(dir.path(), tier, RING_MODEL, "d7", [1, 1, 1], "");
        // Nothing gets through between 0a and 1a; 2a reaches both and passes their questions on.
        let children = vec![
            run.start_in(
                tier,
                "0a",
                "6",
                &[],
                &[("SPIKKE_TEST_REPLICA_UNREACHABLE", "1a")],
            ),
            run.start_in(
                tier,
                "1a",
                "6",
                &[],
                &[("SPIKKE_TEST_REPLICA_UNREACHABLE", "0a")],
            ),
            run.start_in(tier, "2a", "6", &[], &[]),
        ];
        let outputs = finish(children);
        for output in &outputs {
            assert_success_with(output, "now at tick 6, 6 tick(s) from tick 0");
            tier.assert_in(output);
        }
        for cut in &outputs[..2] {
            assert!(
                !text(&cut.stdout).contains(" 0 question(s) asked through other replicas"),
                "{}: a replica that is cut off asked nobody to pass its questions on:\n{}",
                run.label,
                text(&cut.stdout)
            );
            assert_success_with(cut, "and 0 passed on for them");
        }
        assert_success_with(&outputs[2], " 0 question(s) asked through other replicas");
        assert!(
            !text(&outputs[2].stdout).contains("and 0 passed on for them"),
            "{}: the replica in the middle passed nothing on:\n{}",
            run.label,
            text(&outputs[2].stdout)
        );
        // The signals between shards 0 and 1 went through 2a, checked against the votes.
        run.run_whole(6);
        run.assert_equal_to_whole(6, 2);
    }
}

#[test]
fn what_a_run_kept_is_shown_for_a_file_that_was_moved() {
    let dir = tempfile::tempdir().expect("tempdir");
    let graph = dir.path().join("m.bin");
    let create = [SPACE, "3", path_str(&graph), "--network", "c9d1e5"];
    assert_success_with(&spikke(&create, &[]), "done:");
    let first = spikke(&[path_str(&graph), "--ticks", "2"], &[]);
    assert_success_with(&first, "now at tick 2");
    TIERS[0].assert_in(&first);
    // Moved and renamed: the history is the file's, not the path's.
    let elsewhere = dir.path().join("elsewhere");
    fs::create_dir(&elsewhere).expect("a directory");
    let moved = elsewhere.join("renamed.bin");
    fs::rename(&graph, &moved).expect("moved");

    let monitor = RunningMonitor::start(&[path_str(&moved)]);
    let token = Some(monitor.token.as_str());
    let events = |label: &str| {
        let (status, events) = monitor.get("/api/replicas/renamed.bin/events", token);
        let events = text(&events);
        assert_eq!(status, 200, "{label}: {events}");
        events
    };
    let before = events("after the move");
    assert!(
        before.contains("the run started at tick 0") && before.contains("at tick 2"),
        "the events of the run before the move: {before}"
    );
    // The monitor only read it; the next run of the file takes it up and goes on from it.
    let next = spikke(&[path_str(&moved), "--ticks", "3"], &[]);
    assert_success_with(&next, "now at tick 5");
    TIERS[0].assert_in(&next);
    let after = events("after the next run");
    assert!(
        after.contains("the run started at tick 0") && after.contains("the run started at tick 2"),
        "the events of both runs: {after}"
    );
    // A copy is another file: it has no history.
    let copy = dir.path().join("copy.bin");
    fs::copy(&moved, &copy).expect("copied");
    let monitor = RunningMonitor::start(&[path_str(&copy)]);
    let token = Some(monitor.token.as_str());
    let (status, none) = monitor.get("/api/replicas/copy.bin/events", token);
    assert_eq!(status, 200, "{}", text(&none));
    assert!(text(&none).contains("\"events\":[]"), "{}", text(&none));
}

/// Four replicas of a [`RING_MODEL`] network, `0a` and `0b` of shard 0, `1a` and `2a`, in a
/// chain where each reaches only its neighbours: what `0a` and `2a` ask each other goes through
/// both of the replicas between them. Every replica of the run is in the same tier, in each tier
/// in turn; the files are those of the whole network after 6 ticks.
#[test]
fn a_question_goes_through_two_replicas_when_one_is_not_enough() {
    let dir = tempfile::tempdir().expect("tempdir");
    for tier in SHARD_TIERS {
        let run = TestRun::new_in(dir.path(), tier, RING_MODEL, "d8", [2, 1, 1], "");
        // A chain: 0a reaches only 0b, 0b reaches 0a and 1a, 1a reaches 0b and 2a, 2a only 1a.
        // What 0a and 2a ask each other goes through both of the replicas between them.
        const CUT: &str = "SPIKKE_TEST_REPLICA_UNREACHABLE";
        let children = vec![
            run.start_in(tier, "0a", "6", &[], &[(CUT, "1a,2a")]),
            run.start_in(tier, "0b", "6", &[], &[(CUT, "2a")]),
            run.start_in(tier, "1a", "6", &[], &[(CUT, "0a")]),
            run.start_in(tier, "2a", "6", &[], &[(CUT, "0a,0b")]),
        ];
        let outputs = finish(children);
        for output in &outputs {
            assert_success_with(output, "now at tick 6, 6 tick(s) from tick 0");
            tier.assert_in(output);
            assert!(
                !text(&output.stdout).contains(" 0 question(s) asked through other replicas"),
                "{}: a replica of a chain asked nobody to pass its questions on:\n{}",
                run.label,
                text(&output.stdout)
            );
        }
        // The ends of the chain pass nothing on; the two in the middle pass questions on to each
        // other, for the replica behind the other.
        for end in [&outputs[0], &outputs[3]] {
            assert_success_with(end, "and 0 passed on for them");
        }
        for middle in &outputs[1..3] {
            assert!(
                !text(&middle.stdout).contains(", 0 of those to a replica that passed them on"),
                "{}: a replica in the middle passed nothing on to the other:\n{}",
                run.label,
                text(&middle.stdout)
            );
        }
        run.run_whole(6);
        run.assert_equal_to_whole(6, 2);
    }
}

/// Shard 0 has two replicas, of which `0b` waits 400 ms before every tick: `0a`'s result is
/// committed first, so `0a` takes no result and `0b` takes results instead of computing them.
/// Every replica of the run is in the same tier, in each tier in turn; the files are those of
/// the whole network after 8 ticks.
#[test]
fn the_first_result_wins_and_a_slow_replica_takes_it() {
    let dir = tempfile::tempdir().expect("tempdir");
    for tier in SHARD_TIERS {
        let run = TestRun::new_in(dir.path(), tier, "built-in", "e1", [2, 1, 1], "");
        // Slow enough that 0a is ahead in every tier, the file tier's ten chunks a tick too.
        let slow = [("SPIKKE_TEST_REPLICA_DELAY_MS", "400")];
        let children = vec![
            run.start_in(tier, "0a", "8", &[], &[]),
            run.start_in(tier, "0b", "8", &[], &slow),
            run.start_in(tier, "1a", "8", &[], &[]),
            run.start_in(tier, "2a", "8", &[], &[]),
        ];
        let outputs = finish(children);
        for output in &outputs {
            assert_success_with(output, "now at tick 8");
            tier.assert_in(output);
        }
        assert_success_with(&outputs[0], " 0 result(s) taken from other replicas");
        assert!(
            !text(&outputs[1].stdout).contains(" 0 result(s) taken"),
            "{}: the slow replica computed everything itself:\n{}",
            run.label,
            text(&outputs[1].stdout)
        );
        run.run_whole(8);
        run.assert_equal_to_whole(8, 1);
    }
}

/// Replicas `0a`, `0b` and `0c` of shard 0, each started in the tier of `tiers` at its place,
/// with a quorum of 2: `0c` votes for a result it didn't compute from tick 2 on, and the honest
/// replicas, slowed down so that the lie is always told first, outvote it. The liar is told
/// and takes the committed results; no honest replica is outvoted; the files are those of the
/// whole network after 6 ticks. Shards 1 and 2 have a replica each, in `tiers[0]`.
fn outvote_a_liar(dir: &Path, id: &str, tiers: [&Tier; 3]) {
    let mut run = TestRun::new(
        dir,
        "built-in",
        id,
        [3, 1, 1],
        "shards: [{quorum: 2}, {}, {}]",
    );
    run.label = format!(
        "{} with 0a, 0b and 0c in the {}, {} and {} tiers",
        run.label, tiers[0].name, tiers[1].name, tiers[2].name
    );
    let lies = [("SPIKKE_TEST_REPLICA_LIE_FROM_TICK", "2")];
    let slow = [("SPIKKE_TEST_REPLICA_DELAY_MS", "300")];
    let children = vec![
        run.start_in(tiers[0], "0a", "6", &[], &slow),
        run.start_in(tiers[1], "0b", "6", &[], &slow),
        run.start_in(tiers[2], "0c", "6", &[], &lies),
        run.start_in(tiers[0], "1a", "6", &[], &[]),
        run.start_in(tiers[0], "2a", "6", &[], &[]),
    ];
    let outputs = finish(children);
    for (output, tier) in outputs
        .iter()
        .zip([tiers[0], tiers[1], tiers[2], tiers[0], tiers[0]])
    {
        assert_success_with(output, "now at tick 6");
        tier.assert_in(output);
    }
    assert_success_with(&outputs[0], "quorum 2 of 3 replica(s)");
    let stderr = text(&outputs[2].stderr);
    assert!(
        stderr.contains("result of tick 2 is not the committed one"),
        "{}: the lying replica wasn't told:\n{stderr}",
        run.label
    );
    assert!(
        !text(&outputs[2].stdout).contains(" 0 result(s) taken"),
        "{}: the lying replica took no result:\n{}",
        run.label,
        text(&outputs[2].stdout)
    );
    for honest in &outputs[..2] {
        assert!(
            !text(&honest.stderr).contains("not the committed one"),
            "{}: an honest replica was outvoted:\n{}",
            run.label,
            text(&honest.stderr)
        );
    }
    run.run_whole(6);
    run.assert_equal_to_whole(6, 1);
}

/// [`outvote_a_liar`] with every replica of the run in the same tier, in each tier in turn.
#[test]
fn a_quorum_outvotes_a_replica_that_lies() {
    let dir = tempfile::tempdir().expect("tempdir");
    for tier in SHARD_TIERS {
        outvote_a_liar(dir.path(), &id_in("e2", tier), [tier; 3]);
    }
}

/// [`outvote_a_liar`] with the liar, `0c`, in the `file` tier and the honest replicas of its
/// shard in the other two: `0a` (and the replicas of shards 1 and 2) in `gpu`, `0b` in `ram`.
#[test]
fn a_lie_is_outvoted_in_every_tier() {
    let dir = tempfile::tempdir().expect("tempdir");
    let [gpu, ram, file] = SHARD_TIERS;
    outvote_a_liar(dir.path(), "e20f", [gpu, ram, file]);
}

/// Bytes that a size as the run summary prints it (`progress::human_bytes`: "17.6 KB") stands
/// for, and how far from it the bytes it was made of can be.
fn printed_bytes(size: &str) -> (f64, f64) {
    let (value, unit) = size.split_once(' ').expect("a number and a unit");
    let value: f64 = value.parse().expect("a number");
    let units = ["B", "KB", "MB", "GB", "TB", "PB", "EB"];
    let at = units.iter().position(|&u| u == unit).expect("a unit");
    let scale = 1000f64.powi(at as i32);
    let rounding = if at == 0 { 0.0 } else { 0.05 * scale };
    (value * scale, rounding + 1.0)
}

/// The results a replica's run summary says it took, and their size as it printed it: "N
/// result(s) taken from other replicas (X of their Y over the link)". Asserts that Y, the size
/// of N whole results, is N times what a result of the replica's shard holds: everything in
/// `file` after the header (nodes, edges, inboxes and lists, which no tick of the run changed).
fn assert_size_of_taken_results(stdout: &str, file: &str) -> u64 {
    let (before, after) = stdout
        .split_once(" result(s) taken from other replicas (")
        .unwrap_or_else(|| panic!("no bytes of taken results in:\n{stdout}"));
    let taken: u64 = before
        .rsplit(' ')
        .next()
        .and_then(|count| count.parse().ok())
        .unwrap_or_else(|| panic!("no count of taken results in:\n{stdout}"));
    let sizes = after.split(" over the link)").next().expect("the sizes");
    let (_, whole) = sizes.split_once(" of their ").expect("two sizes");
    let result = fs::read(file).expect("the replica's file").len() as u64 - HEADER as u64;
    let (printed, rounding) = printed_bytes(whole);
    let expected = (taken * result) as f64;
    assert!(
        (printed - expected).abs() <= rounding,
        "{taken} whole result(s) of {result} bytes printed as {whole}:\n{stdout}"
    );
    taken
}

/// Shard 0 has three replicas and a quorum of 2, every replica of the run in `tier`; `0c` flips
/// one bit of what it computed in tick 2, and the others, slowed down, still outvote it. `0c` is
/// told and takes only the digest blocks that differ (its node records), not the whole result,
/// and the size it prints of whole results is that of its shard; the files are those of the
/// whole network after 6 ticks.
fn fault_is_outvoted_and_mended_by_blocks(dir: &Path, tier: &Tier) {
    let run = TestRun::new_in(
        dir,
        tier,
        "built-in",
        "e9",
        [3, 1, 1],
        "shards: [{quorum: 2}, {}, {}]",
    );
    let fault = [("SPIKKE_TEST_REPLICA_FAULT_AT_TICK", "2")];
    let slow = [("SPIKKE_TEST_REPLICA_DELAY_MS", "300")];
    let children = vec![
        run.start_in(tier, "0a", "6", &[], &slow),
        run.start_in(tier, "0b", "6", &[], &slow),
        run.start_in(tier, "0c", "6", &[], &fault),
        run.start_in(tier, "1a", "6", &[], &[]),
        run.start_in(tier, "2a", "6", &[], &[]),
    ];
    let outputs = finish(children);
    for output in &outputs {
        assert_success_with(output, "now at tick 6");
        tier.assert_in(output);
    }
    let faulty = &outputs[2];
    assert!(
        text(&faulty.stderr).contains("result of tick 2 is not the committed one"),
        "{}: the replica with the fault wasn't told:\n{}\n{}",
        tier.name,
        text(&faulty.stdout),
        text(&faulty.stderr)
    );
    // One bit of a node record was wrong: the node block came, the inboxes didn't.
    let stdout = text(&faulty.stdout);
    let taken = stdout
        .split("result(s) taken from other replicas (")
        .nth(1)
        .and_then(|rest| rest.split(" over the link)").next())
        .unwrap_or_else(|| panic!("{}: no bytes of taken results in:\n{stdout}", tier.name));
    let (came, whole) = taken.split_once(" of their ").expect("two sizes");
    assert_ne!(
        came,
        whole,
        "{}: the whole result came:\n{}",
        tier.name,
        text(&faulty.stderr)
    );
    assert_size_of_taken_results(&stdout, &run.replica("0c").file);
    run.run_whole(6);
    run.assert_equal_to_whole(6, 1);
}

/// [`fault_is_outvoted_and_mended_by_blocks`] with every replica in the `gpu` tier. Not in
/// `file`: there the records are in the file, and the fault hook
/// (`SPIKKE_TEST_REPLICA_FAULT_AT_TICK`, `ReplicaRun::fault`) flips nothing, so the replica isn't
/// outvoted; a replica in the `file` tier that is outvoted is
/// [`a_lie_is_outvoted_in_every_tier`]. In `ram` it is
/// [`a_replica_with_a_fault_takes_only_the_blocks_that_differ_in_ram`].
#[test]
fn a_replica_with_a_fault_takes_only_the_blocks_that_differ() {
    let dir = tempfile::tempdir().expect("tempdir");
    fault_is_outvoted_and_mended_by_blocks(dir.path(), &SHARD_TIERS[0]);
}

/// [`fault_is_outvoted_and_mended_by_blocks`] with every replica in the `ram` tier, where a tick
/// is slower and an honest replica sometimes falls a tick behind while the other two disagree on
/// tick 2: nobody holds the result it missed, so it computes that tick from the log and votes
/// (see [`a_replica_a_tick_behind_catches_up_and_votes`]).
#[test]
fn a_replica_with_a_fault_takes_only_the_blocks_that_differ_in_ram() {
    let dir = tempfile::tempdir().expect("tempdir");
    fault_is_outvoted_and_mended_by_blocks(dir.path(), &SHARD_TIERS[1]);
}

/// Shard 0 has three replicas and a quorum of 2: `0c` flips one bit of what it computed in tick
/// 2, `0a` waits 300 ms before every tick and `0b` 1500 ms, so `0a` and `0c` commit ticks 0 and
/// 1 without `0b` and then need its vote for tick 2. Neither keeps the result of the tick `0b`
/// fell behind on (a replica keeps one only when asked before its next tick is committed), so
/// `0b` computes it from the log, or takes a later one if it is held, and votes; every replica
/// ends at tick 6 with the whole network's files. This was a deadlock: `0b` waited for a result
/// nobody kept, gave up after 30 s, and the others waited for its vote. Run in `gpu`.
#[test]
fn a_replica_a_tick_behind_catches_up_and_votes() {
    let dir = tempfile::tempdir().expect("tempdir");
    let run = TestRun::new(
        dir.path(),
        "built-in",
        "e9b",
        [3, 1, 1],
        "shards: [{quorum: 2}, {}, {}]",
    );
    let children = vec![
        run.start("0a", "6", &[("SPIKKE_TEST_REPLICA_DELAY_MS", "300")]),
        run.start("0b", "6", &[("SPIKKE_TEST_REPLICA_DELAY_MS", "1500")]),
        run.start("0c", "6", &[("SPIKKE_TEST_REPLICA_FAULT_AT_TICK", "2")]),
        run.start("1a", "6", &[]),
        run.start("2a", "6", &[]),
    ];
    let outputs = finish(children);
    for output in &outputs {
        assert_success_with(output, "now at tick 6");
        SHARD_TIERS[0].assert_in(output);
    }
    // 0b caught up rather than computing every tick in step with the others.
    let late = text(&outputs[1].stdout);
    let count = |label: &str| -> u64 {
        let before = late
            .split(label)
            .next()
            .and_then(|head| head.rsplit(' ').next())
            .and_then(|number| number.parse().ok());
        before.unwrap_or_else(|| panic!("no count before {label:?} in:\n{late}"))
    };
    let replayed = count(" tick(s) computed from the log");
    let taken = count(" result(s) taken from other replicas");
    assert!(
        replayed + taken > 0,
        "0b neither computed a tick from the log nor took a result:\n{late}"
    );
    run.run_whole(6);
    run.assert_equal_to_whole(6, 1);
}

/// A manifest with `retries: 1`: shard 0 has two replicas and a quorum of 2, and `0b` flips one
/// bit of what it computed in tick 2, so no two votes agree; both compute the tick again, agree
/// and take no result. Every replica of the run is in the same tier: in `gpu` and `ram` the run
/// ends with the files of the whole network after 6 ticks. In `file` every replica refuses to
/// start, and changes nothing: to compute a tick again a replica keeps the records before it, for
/// which the file tier has no room.
#[test]
fn a_tick_without_a_quorum_is_computed_again() {
    let dir = tempfile::tempdir().expect("tempdir");
    let settings = "shards: [{quorum: 2}, {}, {}]\nretries: 1";
    // One of two replicas has a fault in tick 2: no two votes agree, until both compute the
    // tick again.
    let fault = [("SPIKKE_TEST_REPLICA_FAULT_AT_TICK", "2")];
    for tier in SHARD_TIERS {
        let run = TestRun::new_in(dir.path(), tier, "built-in", "ea", [2, 1, 1], settings);
        let before: Vec<Vec<u8>> = run
            .replicas
            .iter()
            .map(|replica| fs::read(&replica.file).expect("read"))
            .collect();
        let children = vec![
            run.start_in(tier, "0a", "6", &[], &[]),
            run.start_in(tier, "0b", "6", &[], &fault),
            run.start_in(tier, "1a", "6", &[], &[]),
            run.start_in(tier, "2a", "6", &[], &[]),
        ];
        let outputs = finish(children);
        for output in &outputs {
            tier.assert_in(output);
        }
        if tier.name == "file" {
            for output in &outputs {
                // The budget printed holds the shard's edgeTarget section too.
                assert_failure_with(output, "doesn't fit the RAM budget (");
                assert_failure_with(
                    output,
                    "), and the network file sets retries: to compute a tick again a replica keeps \
                     the records before it, which the file tier has no room for. Raise \
                     --ram-budget, split the network into more shards, or run without retries",
                );
            }
            for (replica, before) in run.replicas.iter().zip(&before) {
                assert!(
                    fs::read(&replica.file).expect("read") == *before,
                    "{}: {} changed",
                    run.label,
                    replica.file
                );
            }
            continue;
        }
        for output in &outputs {
            assert_success_with(output, "now at tick 6");
        }
        for output in &outputs[..2] {
            let stderr = text(&output.stderr);
            assert!(
                stderr.contains("agrees on tick 2: computing it again (attempt 2 of 2)"),
                "{}: a replica of shard 0 didn't compute the tick again:\n{stderr}",
                run.label
            );
            assert_success_with(output, " 0 result(s) taken from other replicas");
        }
        run.run_whole(6);
        run.assert_equal_to_whole(6, 1);
    }
}

/// Shard 0 has two replicas and needs both (its `quorum: 2`), and `0b` votes for a result it
/// didn't compute from tick 1 on: tick 1 can't be committed, and every replica of the run stops
/// with that reason. Every replica of the run is in the same tier, in each tier in turn. In
/// `gpu` and `ram` a replica holds the tick under way in memory, so every file is as it was, at
/// tick 0. In `file` a tick is computed in the file: the replicas of shard 0, which computed
/// tick 1 to vote on it, say that the file is left as the tick under way made it, marked "being
/// written" for `spikke sync`, and it is; a replica of another shard says the same of its file
/// if it got as far as tick 1, and otherwise that it is at tick 0 and unchanged.
#[test]
fn without_a_quorum_nothing_is_committed_or_written() {
    let dir = tempfile::tempdir().expect("tempdir");
    let settings = "quorum: 1\nshards: [{quorum: 2}, {}, {}]";
    for tier in SHARD_TIERS {
        let run = TestRun::new_in(dir.path(), tier, "built-in", "e3", [2, 1, 1], settings);
        let before: Vec<Vec<u8>> = run
            .replicas
            .iter()
            .map(|replica| fs::read(&replica.file).expect("read"))
            .collect();
        let lies = [("SPIKKE_TEST_REPLICA_LIE_FROM_TICK", "1")];
        let children = vec![
            run.start_in(tier, "0a", "5", &[], &[]),
            run.start_in(tier, "0b", "5", &[], &lies),
            run.start_in(tier, "1a", "5", &[], &[]),
            run.start_in(tier, "2a", "5", &[], &[]),
        ];
        let outputs = finish(children);
        for (output, replica) in outputs.iter().zip(&run.replicas) {
            tier.assert_in(output);
            let stderr = text(&output.stderr);
            let label = &run.label;
            assert!(
                !output.status.success(),
                "{label}: a replica went on:\n{stderr}"
            );
            assert!(
                stderr.contains("tick 1 of shard 0 can't be committed"),
                "{label}: no reason in:\n{stderr}"
            );
            let left = "is left as the tick under way made it (the file tier), marked \"being \
                        written\": spikke sync brings it to a committed tick";
            let in_shard_0 = replica.name.starts_with('0');
            if tier.name == "file" && (in_shard_0 || stderr.contains(left)) {
                assert!(stderr.contains(left), "{label}: {stderr}");
                let bytes = fs::read(&replica.file).expect("read");
                assert_eq!(
                    bytes[12..16],
                    1u32.to_le_bytes(),
                    "{label}: status of {}",
                    replica.file
                );
                assert_eq!(
                    bytes[80..88],
                    0u64.to_le_bytes(),
                    "{label}: tick of {}",
                    replica.file
                );
            } else {
                assert!(
                    stderr.contains("is at tick 0, as last written"),
                    "{label}: {stderr}"
                );
            }
        }
        for ((replica, before), output) in run.replicas.iter().zip(&before).zip(&outputs) {
            if text(&output.stderr).contains("as last written") {
                assert!(
                    fs::read(&replica.file).expect("read") == *before,
                    "{}: {} changed",
                    run.label,
                    replica.file
                );
            }
        }
    }
}

/// The tick count in the header of the graph file `path`.
fn tick_of(path: &str) -> u64 {
    let bytes = fs::read(path).expect("read");
    u64::from_le_bytes(bytes[80..88].try_into().expect("8 bytes"))
}

/// Three replicas, one per shard, run ticks without end, writing a checkpoint every 5 ticks; a
/// Ctrl-C on `1a` after the first checkpoint stops all three at the same tick, each saying it
/// was stopped by a Ctrl-C on a replica, with the files of the whole network at that tick. Every
/// replica of the run is in the same tier, in each tier in turn.
#[test]
fn ctrl_c_on_one_replica_stops_all_at_the_same_tick() {
    let dir = tempfile::tempdir().expect("tempdir");
    for tier in SHARD_TIERS {
        let run = TestRun::new_in(
            dir.path(),
            tier,
            "built-in",
            "e4",
            [1, 1, 1],
            "checkpoint: 5",
        );
        let slow = [("SPIKKE_TEST_REPLICA_DELAY_MS", "50")];
        let children: Vec<Spawned> = ["0a", "1a", "2a"]
            .iter()
            .map(|name| run.start_in(tier, name, "100000", &[], &slow))
            .collect();
        // Far enough in for a checkpoint: every 5 ticks, at a tick they all share.
        let started = std::time::Instant::now();
        while tick_of(&run.replica("1a").file) < 5 {
            assert!(
                started.elapsed().as_secs() < 60,
                "{}: no checkpoint was written",
                run.label
            );
            std::thread::sleep(std::time::Duration::from_millis(50));
        }
        let interrupt = Command::new("kill")
            .args(["-INT", &children[1].id().to_string()])
            .status()
            .expect("kill runs");
        assert!(interrupt.success());
        for output in finish(children) {
            assert_success_with(&output, "(stopped by Ctrl-C on a replica)");
            tier.assert_in(&output);
        }
        let tick = tick_of(&run.replica("0a").file);
        assert!(
            (5..100_000).contains(&tick),
            "{}: stopped at tick {tick}",
            run.label
        );
        run.run_whole(tick);
        run.assert_equal_to_whole(tick, 1);
    }
}

/// `0a`, `1a` and `2a` run 40 ticks; the file of `0b`, the second replica of shard 0, was left
/// "being written" with its first records lost, so a run of it is refused. `spikke sync` takes
/// a committed result of the running replicas into it (the tick between 1 and 40, the status
/// whole), and `0b` then joins the run under way and ends with the others. Every replica of the
/// run is in the same tier, in each tier in turn (a sync has no tier: it takes a result into the
/// file a piece at a time); the files are those of the whole network after 40 ticks.
#[test]
fn sync_repairs_a_file_and_a_late_replica_joins_the_run() {
    let dir = tempfile::tempdir().expect("tempdir");
    for tier in SHARD_TIERS {
        let run = TestRun::new_in(dir.path(), tier, "built-in", "e5", [2, 1, 1], "");
        let late = run.replica("0b");
        let sync = ["sync", &run.network[..], "--replica", &late.name];
        // Nobody runs yet.
        let slow = [
            ("SPIKKE_TEST_REPLICA_DELAY_MS", "100"),
            ("SPIKKE_TEST_START_GRACE_MS", "0"),
        ];
        let mut children: Vec<Spawned> = ["0a", "1a", "2a"]
            .iter()
            .map(|name| run.start_in(tier, name, "40", &[], &slow))
            .collect();
        // The late replica's file was left "being written" by a run that died: no run takes it.
        let mut broken = fs::read(&late.file).expect("read");
        broken[12..16].copy_from_slice(&1u32.to_le_bytes());
        broken[HEADER..HEADER + 64].fill(0xEE);
        fs::write(&late.file, &broken).expect("write");
        let refused = run.start_in(tier, "0b", "40", &[], &[]);
        let refused = refused.wait_with_output().expect("ends");
        assert_failure_with(&refused, "an earlier run was interrupted");

        let synced = spikke(&sync, &[]);
        assert_success_with(&synced, "as 1 replica(s) of its shard voted");
        let at = tick_of(&late.file);
        assert!((1..40).contains(&at), "{}: synced at tick {at}", run.label);
        assert_eq!(
            fs::read(&late.file).expect("read")[12..16],
            [0; 4],
            "{}: status",
            run.label
        );

        children.push(run.start_in(tier, "0b", "40", &[], &slow));
        let outputs = finish(children);
        for output in &outputs {
            assert_success_with(output, "now at tick 40");
            tier.assert_in(output);
        }
        assert_success_with(
            &outputs[3],
            "joining a run that is under way, until tick 40",
        );
        run.run_whole(40);
        run.assert_equal_to_whole(40, 1);
    }
}

/// A [`HEBB_MODEL`] network, whose edges change in every tick, voted on by its replicas:
/// `0a`, `1a` and `2a` run 30 ticks, `0b`'s file lost everything after its header, and `spikke
/// sync` brings it back from the running replicas, edges too; `0b` then joins late and takes
/// results, edges with them, until it has caught up. Every replica of the run is in the same
/// tier, in each tier in turn; the files are those of the whole network after 30 ticks.
#[test]
fn replicas_vote_on_edges_that_change_themselves() {
    let dir = tempfile::tempdir().expect("tempdir");
    for tier in SHARD_TIERS {
        let run = TestRun::new_in(dir.path(), tier, HEBB_MODEL, "e8", [2, 1, 1], "");
        let late = run.replica("0b");
        let slow = [
            ("SPIKKE_TEST_REPLICA_DELAY_MS", "100"),
            ("SPIKKE_TEST_START_GRACE_MS", "0"),
        ];
        let mut children: Vec<Spawned> = ["0a", "1a", "2a"]
            .iter()
            .map(|name| run.start_in(tier, name, "30", &[], &slow))
            .collect();
        // Everything after the header of the late replica's file is lost: the sync must bring
        // the edges too, as the run has changed them since.
        let mut broken = fs::read(&late.file).expect("read");
        broken[12..16].copy_from_slice(&1u32.to_le_bytes());
        let end = sections_end(&broken);
        broken[HEADER..end].fill(0xEE);
        fs::write(&late.file, &broken).expect("write");
        let sync = ["sync", &run.network[..], "--replica", &late.name];
        assert_success_with(&spikke(&sync, &[]), "as 1 replica(s) of its shard voted");
        let at = tick_of(&late.file);
        assert!((1..30).contains(&at), "{}: synced at tick {at}", run.label);

        // It joins late and takes results, edges with them, until it has caught up.
        children.push(run.start_in(tier, "0b", "30", &[], &slow));
        for output in &finish(children) {
            assert_success_with(output, "now at tick 30");
            tier.assert_in(output);
        }
        run.run_whole(30);
        run.assert_equal_to_whole(30, 1);
    }
}

/// A manifest that keeps the votes and batches of the last 1000 ticks (`log: 1000`) and writes a
/// checkpoint every 5: `0a`, `1a` and `2a` run 30 ticks, and `0b`, whose file is still at tick 0,
/// starts after the first checkpoint. It computes the ticks it missed from the log, checked
/// against the votes of the others (at least 3 of them), and ends with the others. Every replica
/// of the run is in the same tier, in each tier in turn; the files are those of the whole
/// network after 30 ticks.
#[test]
fn a_replica_that_was_away_computes_the_ticks_it_missed_from_the_log() {
    let dir = tempfile::tempdir().expect("tempdir");
    let settings = "log: 1000\ncheckpoint: 5";
    for tier in SHARD_TIERS {
        let run = TestRun::new_in(dir.path(), tier, "built-in", "eb", [2, 1, 1], settings);
        let slow = [
            ("SPIKKE_TEST_REPLICA_DELAY_MS", "100"),
            ("SPIKKE_TEST_START_GRACE_MS", "0"),
        ];
        let mut children: Vec<Spawned> = ["0a", "1a", "2a"]
            .iter()
            .map(|name| run.start_in(tier, name, "30", &[], &slow))
            .collect();
        // The run is under way without 0b, whose file is still at tick 0: the others have
        // written a checkpoint.
        let first = &run.replica("0a").file;
        let started = std::time::Instant::now();
        while tick_of(first) < 5 {
            assert!(
                started.elapsed().as_secs() < 60,
                "{}: no checkpoint was written",
                run.label
            );
            std::thread::sleep(std::time::Duration::from_millis(20));
        }
        children.push(run.start_in(tier, "0b", "30", &[], &[]));
        let outputs = finish(children);
        for output in &outputs {
            assert_success_with(output, "now at tick 30");
            tier.assert_in(output);
        }
        // Every tick it missed it computed, and checked against the votes of the others. (Once
        // it has caught up it may still take a result, as any replica that is slower for a
        // moment.)
        let late = text(&outputs[3].stdout);
        let replayed: u64 = late
            .split(" tick(s) computed from the log")
            .next()
            .and_then(|before| before.rsplit(' ').next())
            .and_then(|count| count.parse().ok())
            .unwrap_or_else(|| panic!("{}: no count of ticks from the log in:\n{late}", run.label));
        assert!(
            replayed >= 3,
            "{}: only {replayed} tick(s) came from the log",
            run.label
        );
        run.run_whole(30);
        run.assert_equal_to_whole(30, 1);
    }
}

/// Nodes of a [`NUDGE_MODEL`] network edit edges of other shards: the edits go in the
/// batches, and every barrier applies them. Two replicas join late and take results of ticks in
/// which other shards edited their edges (shard 1's of shard 0, shard 2's of shard 1): `0b`
/// in the `file` tier and `1b` in the tier of the run: each must end with the whole network's
/// records. Every other replica of the run is in the same tier, in each tier of
/// [`EDIT_SHARD_TIERS`] in turn (`0b` is in `file` in all three).
#[test]
fn replicas_of_a_model_that_edits_agree() {
    let dir = tempfile::tempdir().expect("tempdir");
    let in_file = &EDIT_SHARD_TIERS[2];
    for tier in &EDIT_SHARD_TIERS {
        let id = id_in("f1", tier);
        let run = TestRun::new_in(
            dir.path(),
            tier,
            NUDGE_MODEL,
            "f1",
            [2, 2, 1],
            "checkpoint: 5",
        );
        let label = &run.label;
        let late = run.replica("0b");
        let slow = [
            ("SPIKKE_TEST_REPLICA_DELAY_MS", "100"),
            ("SPIKKE_TEST_START_GRACE_MS", "0"),
        ];
        let mut children: Vec<Spawned> = ["0a", "1a", "2a"]
            .iter()
            .map(|name| run.start_in(tier, name, "40", &[], &slow))
            .collect();
        // Everything after the header of the late replica's file is lost: the sync must bring
        // the edges the edits changed, and apply the edits of the tick it takes.
        let mut broken = fs::read(&late.file).expect("read");
        broken[12..16].copy_from_slice(&1u32.to_le_bytes());
        let end = sections_end(&broken);
        broken[HEADER..end].fill(0xEE);
        fs::write(&late.file, &broken).expect("write");
        let sync = ["sync", &run.network[..], "--replica", &late.name];
        assert_success_with(&spikke(&sync, &[]), "as 1 replica(s) of its shard voted");
        let at = tick_of(&late.file);
        assert!((1..20).contains(&at), "{label}: synced at tick {at}");
        // It holds shard 0 of the whole network at that tick: the edits of the tick it took,
        // which shard 1 asked for of its edges, too.
        let whole_at = path_str(&dir.path().join(format!("{id}.at.bin"))).to_string();
        fs::copy(&run.whole, &whole_at).expect("copy the whole network");
        let ticks = at.to_string();
        let to_tick = [&whole_at[..], "--model", NUDGE_MODEL, "--ticks", &ticks];
        assert_success_with(&spikke(&to_tick, &[]), "done:");
        let (whole, synced) = (
            fs::read(&whole_at).expect("read"),
            fs::read(&late.file).expect("read"),
        );
        let shard_nodes = 333;
        let sections = |bytes: &[u8], nodes: usize| -> Vec<Vec<u8>> {
            let edges = HEADER + nodes * NODE_BYTES;
            let inboxes = edges + nodes * 3 * EDGE_BYTES;
            vec![
                bytes[HEADER..][..shard_nodes * NODE_BYTES].to_vec(),
                bytes[edges..][..shard_nodes * 3 * EDGE_BYTES].to_vec(),
                bytes[inboxes..][..shard_nodes * 4].to_vec(),
            ]
        };
        // Its lists are those of the whole network's first 333 nodes, which no tick moves yet:
        // the section `create` wrote for them, kept by `sync`.
        let lists: Vec<Vec<(u64, u32)>> = lists_of(&whole)[..shard_nodes].to_vec();
        let entries: usize = lists.iter().map(Vec::len).sum();
        assert_eq!(
            synced.len(),
            HEADER
                + shard_nodes * (NODE_BYTES + 3 * EDGE_BYTES + 4)
                + 8
                + 8 * shard_nodes
                + entries * 18,
            "{label}: length of the synced shard"
        );
        assert_created_section(&synced, &lists, &format!("{label}: the synced shard"));
        assert!(
            sections(&synced, shard_nodes) == sections(&whole, SPACE_NODES),
            "{label}: the synced shard isn't the whole network's at tick {at}"
        );
        // The others are further on than the log reaches back: the late ones take results.
        let first = &run.replica("0a").file;
        let started = std::time::Instant::now();
        while tick_of(first) < at + 10 {
            assert!(
                started.elapsed().as_secs() < 60,
                "{label}: no checkpoint was written"
            );
            std::thread::sleep(std::time::Duration::from_millis(20));
        }
        children.push(run.start_in(in_file, "0b", "40", &[], &[]));
        children.push(run.start_in(tier, "1b", "40", &[], &[]));
        let outputs = finish(children);
        for output in &outputs {
            assert_success_with(output, "now at tick 40");
        }
        for output in [&outputs[0], &outputs[1], &outputs[2], &outputs[4]] {
            tier.assert_in(output);
        }
        // Node 3, of shard 0, names an edge that doesn't exist in every tick.
        assert_success_with(&outputs[0], "edits to edges that don't exist");
        assert_success_with(&outputs[3], "tier: file");
        for output in &outputs[3..] {
            let late = text(&output.stdout);
            assert!(
                !late.contains(" 0 result(s) taken"),
                "{label}: a late replica took no result:\n{late}"
            );
        }
        run.run_whole(40);
        run.assert_equal_to_whole(40, 1);
    }
}

/// [`a_replica_that_was_away_computes_the_ticks_it_missed_from_the_log`] with nodes that edit
/// edges of other shards: the edits of the ticks it computes come from the logged batches.
/// Every replica of the run is in the same tier, in each tier of [`EDIT_SHARD_TIERS`] in turn.
#[test]
fn a_replica_that_was_away_applies_the_edits_from_the_log() {
    let dir = tempfile::tempdir().expect("tempdir");
    let settings = "log: 1000\ncheckpoint: 5";
    for tier in &EDIT_SHARD_TIERS {
        let run = TestRun::new_in(dir.path(), tier, NUDGE_MODEL, "f2", [2, 1, 1], settings);
        let label = &run.label;
        let slow = [
            ("SPIKKE_TEST_REPLICA_DELAY_MS", "100"),
            ("SPIKKE_TEST_START_GRACE_MS", "0"),
        ];
        let mut children: Vec<Spawned> = ["0a", "1a", "2a"]
            .iter()
            .map(|name| run.start_in(tier, name, "30", &[], &slow))
            .collect();
        let first = &run.replica("0a").file;
        let started = std::time::Instant::now();
        while tick_of(first) < 5 {
            assert!(
                started.elapsed().as_secs() < 60,
                "{label}: no checkpoint was written"
            );
            std::thread::sleep(std::time::Duration::from_millis(20));
        }
        children.push(run.start_in(tier, "0b", "30", &[], &[]));
        let outputs = finish(children);
        for output in &outputs {
            assert_success_with(output, "now at tick 30");
            tier.assert_in(output);
        }
        let late = text(&outputs[3].stdout);
        let replayed: u64 = late
            .split(" tick(s) computed from the log")
            .next()
            .and_then(|before| before.rsplit(' ').next())
            .and_then(|count| count.parse().ok())
            .unwrap_or_else(|| panic!("{label}: no count of ticks from the log in:\n{late}"));
        assert!(
            replayed >= 3,
            "{label}: only {replayed} tick(s) came from the log"
        );
        run.run_whole(30);
        run.assert_equal_to_whole(30, 1);
    }
}

/// Replicas whose shard doesn't fit their RAM budget keep it in the file: ticks read and write
/// it chunk by chunk, a result the others ask for is a copy beside it, and a result taken goes
/// straight into it.
#[test]
fn replicas_in_the_file_tier_give_and_take_results() {
    let dir = tempfile::tempdir().expect("tempdir");
    let run = TestRun::new(dir.path(), HEBB_MODEL, "ec", [2, 1, 1], "checkpoint: 5");
    let slow = [
        ("SPIKKE_TEST_REPLICA_DELAY_MS", "100"),
        ("SPIKKE_TEST_START_GRACE_MS", "0"),
    ];
    let mut children = vec![
        run.start_with("0a", "30", &FILE_TIER, &slow),
        run.start("1a", "30", &slow),
        run.start("2a", "30", &slow),
    ];
    // The run is ten ticks in, further than the log reaches back: the late replica takes the
    // whole result, edges too, from the one in the file tier.
    let first = &run.replica("0a").file;
    let started = std::time::Instant::now();
    while tick_of(first) < 10 {
        assert!(
            started.elapsed().as_secs() < 60,
            "no checkpoint was written"
        );
        std::thread::sleep(std::time::Duration::from_millis(20));
    }
    children.push(run.start_with("0b", "30", &FILE_TIER, &[]));
    let outputs = finish(children);
    for output in &outputs {
        assert_success_with(output, "now at tick 30");
    }
    // 1a and 2a run in the default plan: the gpu tier.
    for output in &outputs[1..3] {
        SHARD_TIERS[0].assert_in(output);
    }
    for output in [&outputs[0], &outputs[3]] {
        assert_success_with(output, "tier: file");
        assert!(
            text(&output.stderr).contains("tick by tick (the file tier)"),
            "no warning in:\n{}",
            text(&output.stderr)
        );
    }
    let late = text(&outputs[3].stdout);
    assert!(
        !late.contains(" 0 result(s) taken"),
        "the late replica took no result:\n{late}"
    );
    assert_size_of_taken_results(&late, &run.replica("0b").file);
    run.run_whole(30);
    run.assert_equal_to_whole(30, 1);
    // No copy of a result is left beside the files.
    let left: Vec<String> = fs::read_dir(dir.path())
        .expect("list")
        .map(|entry| {
            entry
                .expect("entry")
                .file_name()
                .to_string_lossy()
                .into_owned()
        })
        .filter(|name| name.contains(".result."))
        .collect();
    assert!(left.is_empty(), "left behind: {left:?}");
}

#[test]
fn a_replica_in_the_file_tier_that_is_outvoted_checks_its_file_against_the_votes() {
    let dir = tempfile::tempdir().expect("tempdir");
    let run = TestRun::new(
        dir.path(),
        "built-in",
        "ed",
        [3, 1, 1],
        "shards: [{quorum: 2}, {}, {}]",
    );
    let lies = [("SPIKKE_TEST_REPLICA_LIE_FROM_TICK", "2")];
    let slow = [("SPIKKE_TEST_REPLICA_DELAY_MS", "300")];
    let children = vec![
        run.start("0a", "6", &slow),
        run.start("0b", "6", &slow),
        run.start_with("0c", "6", &FILE_TIER, &lies),
        run.start("1a", "6", &[]),
        run.start("2a", "6", &[]),
    ];
    let outputs = finish(children);
    for output in &outputs {
        assert_success_with(output, "now at tick 6");
    }
    assert_success_with(&outputs[2], "tier: file");
    // Every other replica runs in the default plan: the gpu tier.
    for output in [&outputs[0], &outputs[1], &outputs[3], &outputs[4]] {
        SHARD_TIERS[0].assert_in(output);
    }
    assert!(
        text(&outputs[2].stderr).contains("result of tick 2 is not the committed one"),
        "the lying replica wasn't told"
    );
    assert!(
        !text(&outputs[2].stdout).contains(" 0 result(s) taken"),
        "the lying replica took no result"
    );
    run.run_whole(6);
    run.assert_equal_to_whole(6, 1);
}

/// The digest words a replica votes on don't depend on its tier: the three replicas of shard 0
/// of a [`HEBB_MODEL`] network (whose edges change in every tick, so the edge records are
/// voted on too) run in different tiers, `0a` in `gpu`, `0b` in `ram` and `0c` in `file`, with a
/// quorum of 3, and shards 1 and 2 have a replica each, in `gpu`. Every one of the 6 ticks is
/// committed, so every vote of the three agreed: no replica takes a result, the three files of
/// shard 0 are the same bytes, and all are the whole network's after 6 ticks.
#[test]
fn replicas_in_different_tiers_agree() {
    let dir = tempfile::tempdir().expect("tempdir");
    let run = TestRun::new(
        dir.path(),
        HEBB_MODEL,
        "e3d1",
        [3, 1, 1],
        "shards: [{quorum: 3}, {}, {}]",
    );
    let [gpu, ram, file] = SHARD_TIERS;
    let tiers = [gpu, ram, file, gpu, gpu];
    let names = ["0a", "0b", "0c", "1a", "2a"];
    let children: Vec<Spawned> = names
        .iter()
        .zip(tiers)
        .map(|(name, tier)| run.start_in(tier, name, "6", &[], &[]))
        .collect();
    let outputs = finish(children);
    for (output, tier) in outputs.iter().zip(tiers) {
        assert_success_with(output, "now at tick 6, 6 tick(s) from tick 0");
        assert_success_with(output, " 0 result(s) taken from other replicas");
        tier.assert_in(output);
    }
    assert_success_with(&outputs[0], "quorum 3 of 3 replica(s)");
    let first = fs::read(&run.replica("0a").file).expect("read");
    for name in ["0b", "0c"] {
        assert!(
            fs::read(&run.replica(name).file).expect("read") == first,
            "{name} differs from 0a"
        );
    }
    run.run_whole(6);
    run.assert_equal_to_whole(6, 1);
}

/// A run goes on with another manifest from a tick on: here one that adds a replica to shard 0
/// and asks for both of its replicas to agree. `0a`, `1a` and `2a` start 40 ticks with a
/// manifest without `0b`; after the first checkpoint they are given `<manifest>.next` (`from:
/// 20`), and `0b` is started with it. Every replica says it goes on with that manifest from tick
/// 20, `0b` joins the run under way with a quorum of 2 of 2, and all end at tick 40. Every
/// replica of the run is in the same tier, in each tier in turn; the files are those of the
/// whole network after 40 ticks.
#[test]
fn the_replicas_of_a_run_change_while_it_runs() {
    // A race seen once, in gpu, and not since (the test passed alone): `0b` stopped with
    // "replica 1a runs with another manifest" and the others waited for it. If it comes back,
    // it is in how a replica compares the manifests it is shown, not the Metal start-up hang.
    let dir = tempfile::tempdir().expect("tempdir");
    for tier in SHARD_TIERS {
        let run = TestRun::new_in(
            dir.path(),
            tier,
            "built-in",
            "ee",
            [2, 1, 1],
            "checkpoint: 5",
        );
        // The run starts with a manifest without 0b.
        let full = fs::read_to_string(&run.network).expect("read the network file");
        fs::write(&run.network, without_replica(&full, "0b")).expect("write the network file");
        let slow = [
            ("SPIKKE_TEST_REPLICA_DELAY_MS", "100"),
            ("SPIKKE_TEST_START_GRACE_MS", "0"),
        ];
        let mut children: Vec<Spawned> = ["0a", "1a", "2a"]
            .iter()
            .map(|name| run.start_in(tier, name, "40", &[], &slow))
            .collect();
        let first = &run.replica("0a").file;
        let started = std::time::Instant::now();
        while tick_of(first) < 5 {
            assert!(
                started.elapsed().as_secs() < 60,
                "{}: no checkpoint was written",
                run.label
            );
            std::thread::sleep(std::time::Duration::from_millis(20));
        }
        // Every replica of the run is given the next manifest (here they share the file), and
        // the new replica is started with it.
        let next = format!("{}.next", run.network);
        let asks_both = "shards: [{quorum: 2}, {}, {}]\nfrom: 20\n";
        fs::write(&next, full.replace("shards: 3\n", asks_both)).expect("write");
        let args = ["run", &next[..], "--replica", "0b", "--ticks", "40"];
        children.push(start_spikke(&tier.args(&args), &[]));
        let outputs = finish(children);
        for output in &outputs {
            assert_success_with(output, "now at tick 40");
            tier.assert_in(output);
        }
        for output in &outputs[..3] {
            assert_success_with(output, "from tick 20 the run goes on with the network file");
        }
        assert_success_with(&outputs[3], "quorum 2 of 2 replica(s)");
        assert_success_with(
            &outputs[3],
            "joining a run that is under way, until tick 40",
        );
        run.run_whole(40);
        run.assert_equal_to_whole(40, 1);
    }
}

/// The window every replica of a balance test judges from: 10 ticks, not the 100 of a real run.
const BALANCE_WINDOW: (&str, &str) = ("SPIKKE_TEST_BALANCE_WINDOW", "10");

/// What a slow machine is in a balance test: 150 ms before it computes each tick, several
/// times what a tick of these networks takes also while every other test runs beside it.
const SLOW_MACHINE: (&str, &str) = ("SPIKKE_TEST_REPLICA_DELAY_MS", "150");

/// The numbers after `shard K ` in the comma-separated `list`, in shard order.
fn sizes_in(list: &str) -> Vec<u64> {
    list.split(", ")
        .map(|size| {
            let number = size.rsplit(' ').next().expect("a size");
            number
                .parse()
                .unwrap_or_else(|_| panic!("'{size}' is no size in '{list}'"))
        })
        .collect()
}

/// The sizes a balance warning of `stderr` that starts with `finding` suggests for every shard,
/// and those it says the shards have now.
fn suggested_sizes(stderr: &str, finding: &str) -> (Vec<u64>, Vec<u64>) {
    let line = stderr
        .lines()
        .find(|line| line.starts_with(finding))
        .unwrap_or_else(|| panic!("no '{finding}' in:\n{stderr}"));
    let (_, sizes) = line
        .split_once("Sizes that would even the ticks: ")
        .unwrap_or_else(|| panic!("no sizes in: {line}"));
    let (suggested, now) = sizes
        .split_once(" (now ")
        .expect("the sizes the shards have");
    (
        sizes_in(suggested),
        sizes_in(now.strip_suffix(").").expect("the end of the warning")),
    )
}

/// A run diagnoses itself: of three replicas, one per shard, run for 30 ticks, `1a` is a slow
/// machine. It says that its shard holds the network back, with sizes for every shard that add
/// up to the space and give its own shard fewer nodes than it has; the other two say that
/// their shards wait, with sizes of their own estimate that shrink shard 1 too. Each judges
/// from its own clock, from a window of 10 ticks, and the diagnosis only reads the clock: the
/// files are those of the whole network.
#[test]
fn a_slow_shard_is_told_to_shrink_and_the_others_that_they_wait() {
    let dir = tempfile::tempdir().expect("tempdir");
    let run = TestRun::new(dir.path(), "built-in", "ba", [1, 1, 1], "");
    let children: Vec<Spawned> = ["0a", "1a", "2a"]
        .iter()
        .map(|name| {
            let slow = [BALANCE_WINDOW, SLOW_MACHINE];
            let fast = [BALANCE_WINDOW];
            run.start(name, "30", if *name == "1a" { &slow } else { &fast })
        })
        .collect();
    let outputs = finish(children);
    for output in &outputs {
        assert_success_with(output, "now at tick 30, 30 tick(s) from tick 0");
        assert_success_with(output, "tier: gpu");
    }
    let said: Vec<String> = outputs.iter().map(|output| text(&output.stderr)).collect();
    let holds = "WARNING: shard 1 holds the network back: its ticks take ";
    let (suggested, now) = suggested_sizes(&said[1], holds);
    assert_eq!(now.iter().sum::<u64>(), SPACE_NODES as u64, "{}", said[1]);
    assert_eq!(suggested.len(), 3, "{}", said[1]);
    assert_eq!(
        suggested.iter().sum::<u64>(),
        SPACE_NODES as u64,
        "the suggested sizes share out the space: {}",
        said[1]
    );
    assert!(
        suggested[1] < now[1] && suggested[1] >= 1,
        "the slow shard is to hold fewer nodes: {}",
        said[1]
    );
    assert!(
        said[1].contains("(last 10 ticks). It should hold fewer nodes."),
        "{}",
        said[1]
    );
    assert!(!said[1].contains("waited for"), "{}", said[1]);
    for shard in [0, 2] {
        let waits = format!("WARNING: shard {shard} waited for the other shards ");
        let (suggested, _) = suggested_sizes(&said[shard], &waits);
        assert_eq!(
            suggested.iter().sum::<u64>(),
            SPACE_NODES as u64,
            "{}",
            said[shard]
        );
        assert!(
            suggested[1] < now[1],
            "the shard it waits for is to hold fewer nodes: {}",
            said[shard]
        );
        assert!(
            said[shard].contains("(last 10 ticks): it could hold more nodes."),
            "{}",
            said[shard]
        );
        assert!(
            !said[shard].contains("holds the network back"),
            "{}",
            said[shard]
        );
    }
    assert!(
        said.iter().all(|said| !said.contains("is slower than")),
        "no shard of the run has a second replica to be slower than: {said:?}"
    );
    run.run_whole(30);
    run.assert_equal_to_whole(30, 1);
    assert_eq!(
        digest_of(&run.files_of("a")),
        digest_of(std::slice::from_ref(&run.whole))
    );
}

/// A replica slower than the other replica of its shard says so, and the other doesn't, in a run
/// of 30 ticks judged from a window of 10. With a quorum of 2 the shard waits for the slow
/// machine, which compares its own time to vote with when the other's votes reached it, and
/// both say that the shard holds the network back, each with its own time. With a quorum of 1
/// the shard's ticks are committed without the slow machine, which says how many: it holds
/// nobody back, and computes its ticks from the log or takes their results. What holds when the
/// run ends is said again after the closing summary.
#[test]
fn a_replica_slower_than_its_group_is_told_so() {
    let dir = tempfile::tempdir().expect("tempdir");
    let slower = "WARNING: replica 0b is slower than the other replicas of shard 0: ";
    let end = "This machine is slow for the shard: the shard's size is not the cause.";
    let names = ["0a", "0b", "1a", "2a"];
    let cases = [
        ("bb", "shards: [{quorum: 2}, {}, {}]", "its ticks take "),
        ("bc", "quorum: 1", " ticks were committed without it"),
    ];
    for (id, settings, how) in cases {
        let run = TestRun::new(dir.path(), "built-in", id, [2, 1, 1], settings);
        let children: Vec<Spawned> = names
            .iter()
            .map(|name| {
                let slow = [BALANCE_WINDOW, SLOW_MACHINE];
                let fast = [BALANCE_WINDOW];
                run.start(name, "30", if *name == "0b" { &slow } else { &fast })
            })
            .collect();
        let outputs = finish(children);
        for output in &outputs {
            assert_success_with(output, "now at tick 30");
            assert_success_with(output, "tier: gpu");
        }
        let said: Vec<String> = outputs.iter().map(|output| text(&output.stderr)).collect();
        let told: Vec<&str> = said[1]
            .lines()
            .filter(|line| line.starts_with(slower))
            .collect();
        // When it first held, and after the closing summary.
        assert!(told.len() >= 2, "{id}: 0b says:\n{}", said[1]);
        for line in told {
            assert!(line.contains(how) && line.ends_with(end), "{id}: {line}");
        }
        for (name, said) in names.iter().zip(&said) {
            assert!(
                *name == "0b" || !said.contains("slower"),
                "{id}: only 0b is slower than its group, and {name} says:\n{said}"
            );
        }
        // The shard waits for the slow machine when its quorum needs it: both of its replicas
        // then say that it holds the network back, each with its own time, which shows that
        // one machine is slow and not the shard too large.
        for (name, said) in names.iter().zip(&said).take(2) {
            let own = format!("(last 10 ticks); replica {name} itself votes after ");
            let mut warnings = said.lines();
            let holds =
                warnings.find(|line| line.starts_with("WARNING: shard 0 holds the network back"));
            assert!(
                id != "bb" || holds.is_some_and(|line| line.contains(&own)),
                "{id}: {name} says:\n{said}"
            );
        }
        run.run_whole(30);
        run.assert_equal_to_whole(30, 1);
    }
}

#[test]
fn a_replica_is_refused_what_is_not_its_shard_or_its_run() {
    let dir = tempfile::tempdir().expect("tempdir");
    let run = TestRun::new(dir.path(), "built-in", "e6", [1, 1, 1], "");
    let (first, second) = (run.replica("0a"), run.replica("1a"));
    let with = |file: &str, key: &str| spikke(&["run", &run.network, file, "--identity", key], &[]);
    assert_failure_with(&with(&second.file, &first.key), "a replica of shard 0/3");
    assert_failure_with(&with(&run.whole, &first.key), "a replica of shard 0/3");
    let stranger = path_str(&dir.path().join("stranger.key")).to_string();
    new_key(Path::new(&stranger));
    assert_failure_with(
        &with(&first.file, &stranger),
        "lists no replica with the key",
    );
    let other = TestRun::new(dir.path(), "built-in", "e7", [1, 1, 1], "");
    assert_failure_with(
        &with(&other.replica("0a").file, &first.key),
        "is of network",
    );
    let sync = ["sync", &run.network[..], "--replica", &first.name];
    let before = fs::read(&first.file).expect("read");
    assert_failure_with(
        &spikke(&sync, &[("SPIKKE_TEST_GIVE_UP_MS", "300")]),
        "A sync needs a run of the shard's replicas under way",
    );
    assert!(fs::read(&first.file).expect("read") == before, "sync wrote");
}

#[test]
fn the_monitor_shows_a_replica_while_it_runs() {
    let dir = tempfile::tempdir().expect("tempdir");
    // The still model counts a node's ticks in its first info byte.
    let run = TestRun::new(dir.path(), STILL_MODEL, "f7", [1, 1, 1], "");
    let file = run.replica("0a").file.clone();
    let before = fs::read(&file).expect("read the shard");
    let nodes = (sections_end(&before) - HEADER) / (NODE_BYTES + 3 * EDGE_BYTES + 4);
    let name = "f7.0a.bin";
    let monitor = RunningMonitor::start(&[&file, &run.replica("1a").file]);
    let token = Some(monitor.token.as_str());
    let list = text(&monitor.get("/api/replicas", token).1);
    assert!(list.contains("\"running\":false"), "list: {list}");
    assert!(!list.contains("\"running\":true"), "list: {list}");

    let slow = [("SPIKKE_TEST_REPLICA_DELAY_MS", "150")];
    let children = ["0a", "1a", "2a"].map(|name| run.start(name, "40", &slow));

    // Both monitored files are held by replicas, some ticks into the run.
    let started = std::time::Instant::now();
    let list = loop {
        let list = text(&monitor.get("/api/replicas", token).1);
        let live = list.matches("\"running\":true").count() == 2;
        if live && !list.contains("\"tick\":0,") {
            break list;
        }
        assert!(
            started.elapsed().as_secs() < 60,
            "the replicas never showed as running: {list}"
        );
        std::thread::sleep(std::time::Duration::from_millis(100));
    };
    assert!(list.contains("\"name\":\"f7.0a.bin\""), "list: {list}");
    assert!(list.contains("\"sizes\":[7,11,13]"), "list: {list}");
    assert!(list.contains("\"tier\":\"gpu\""), "list: {list}");
    assert!(list.contains("\"replica\":\"0a\""), "list: {list}");
    assert!(!list.contains("held by"), "list: {list}");

    let (status, traffic) = monitor.get(&format!("/api/replicas/{name}/traffic"), token);
    let traffic = text(&traffic);
    assert_eq!(status, 200, "traffic: {traffic}");
    assert_eq!(traffic.matches("\"second\":").count(), 30, "{traffic}");
    assert!(traffic.contains("\"name\":\"1a\""), "traffic: {traffic}");
    assert!(traffic.contains("\"name\":\"2a\""), "traffic: {traffic}");
    assert!(!traffic.contains("\"name\":\"0a\""), "traffic: {traffic}");
    // The longer view has whole minutes only, and the run is younger than one.
    let url = format!("/api/replicas/{name}/traffic?history=minutes");
    let (status, history) = monitor.get(&url, token);
    assert_eq!(status, 200, "history: {}", text(&history));
    assert!(
        text(&history).starts_with("{\"minutes\":["),
        "{}",
        text(&history)
    );
    // What happened in the run so far: at least how it started.
    let (status, events) = monitor.get(&format!("/api/replicas/{name}/events?after=0"), token);
    let events = text(&events);
    assert_eq!(status, 200, "events: {events}");
    assert!(events.contains("\"kind\":\"run\""), "events: {events}");
    // It started the run, or joined it: whichever replica was up first.
    assert!(events.contains("until tick 40"), "events: {events}");
    let (_, none) = monitor.get(&format!("/api/replicas/{name}/events?after=100000"), token);
    assert!(text(&none).contains("\"events\":[]"), "{}", text(&none));

    // Records between two ticks: every node has been through the same number of ticks.
    let bytes = format!("/api/replicas/{name}/bytes");
    let (status, records) = monitor.get(&format!("{bytes}?section=nodes&first=0&count=3"), token);
    assert_eq!(status, 200, "nodes: {}", text(&records));
    assert_eq!(records.len(), 3 * NODE_BYTES);
    assert!(records[1] > 0, "no tick in the node records");
    assert_eq!(records[1], records[NODE_BYTES + 1]);
    assert_eq!(records[1], records[2 * NODE_BYTES + 1]);
    let (status, edges) = monitor.get(&format!("{bytes}?section=edges&first=7&count=2"), token);
    assert_eq!(status, 200);
    let from = HEADER + nodes * NODE_BYTES + 7 * EDGE_BYTES;
    assert_eq!(edges, before[from..from + 2 * EDGE_BYTES]);
    let last = nodes - 1;
    let (status, inboxes) = monitor.get(
        &format!("{bytes}?section=inboxes&first={last}&count=5"),
        token,
    );
    assert_eq!(status, 200);
    assert_eq!(inboxes.len(), 4, "one inbox value of the last node");
    // What the nodes returned in the tick before: a u32 each, of the replica's own tick.
    let (status, outputs) = monitor.get(
        &format!("{bytes}?section=outputs&first={}&count=5", last - 1),
        token,
    );
    assert_eq!(status, 200, "outputs: {}", text(&outputs));
    assert_eq!(outputs.len(), 8, "the outputs of the last two nodes");
    let (status, _) = monitor.get(
        &format!("{bytes}?section=nodes&first=0&count=99999999"),
        token,
    );
    assert_eq!(status, 400);

    for output in finish(children.into()) {
        assert_success_with(&output, "now at tick 40");
    }
    let list = text(&monitor.get("/api/replicas", token).1);
    assert!(!list.contains("\"running\":true"), "list: {list}");
    assert!(list.contains("\"tick\":40"), "list: {list}");
    run.run_whole(40);
    run.assert_equal_to_whole(40, 1);
}

/// What node `node` last read on channel 0 with the ring model, from a whole graph file.
fn ring_read(file: &[u8], node: usize) -> i32 {
    let at = HEADER + node * NODE_BYTES + 1;
    i32::from_le_bytes(file[at..at + 4].try_into().expect("4 bytes"))
}

/// Signals from outside (`--input`) are read at their tick, once, whatever the pieces of the run:
/// the same bytes in every tier, run in pieces, and as three parts run together in every tier;
/// without them the bytes differ, and a signal for a node outside the network is refused.
#[test]
fn inputs_are_read_at_their_tick_in_every_tier_and_split() {
    let dir = tempfile::tempdir().expect("tempdir");
    let input = dir.path().join("in.txt");
    // Node 5 is in the first shard, node 700 in the last.
    let signals =
        "# tick node channel amount\n0 5 0 100\n2 700 0 -9\n2 700 0 50\n5 5 0 7\n9 5 0 1\n";
    fs::write(&input, signals).expect("write the input");
    let input = path_str(&input);
    let (whole, parts) = create_whole_and_parts(dir.path(), RING_MODEL, "a7");
    let copy = |name: &str| {
        let path = path_str(&dir.path().join(name)).to_string();
        fs::copy(&whole, &path).expect("copy the network");
        path
    };
    let (in_ram, in_file, in_steps, without, one_tick) = (
        copy("ram.bin"),
        copy("file.bin"),
        copy("steps.bin"),
        copy("without.bin"),
        copy("one.bin"),
    );
    let ring = ["--model", RING_MODEL];

    // After the first tick node 5 has read the input and nothing else: nothing was sent yet.
    let run = [&[&one_tick[..], "--input", input][..], &ring].concat();
    assert_success_with(
        &spikke(&run, &[]),
        "input: 1 signal(s) for the ticks of this run",
    );
    let after_one = fs::read(&one_tick).expect("read");
    assert_eq!(ring_read(&after_one, 5), 100);
    assert_eq!(ring_read(&after_one, 6), 0);

    // Six ticks: the last one reads tick count 5, where every node gets 1 + 3 on channel 0.
    let run = [&[&whole[..], "--ticks", "6", "--input", input][..], &ring].concat();
    assert_success_with(&spikke(&run, &[]), "input: 4 signal(s)");
    let expected = fs::read(&whole).expect("read");
    assert_eq!(ring_read(&expected, 5), 4 + 7);
    assert_eq!(ring_read(&expected, 700), 4);
    // The sum of everything node 700 read on channel 0: five ticks of 4, and the inputs.
    let at = HEADER + 700 * NODE_BYTES + 9;
    let sum = i32::from_le_bytes(expected[at..at + 4].try_into().expect("4 bytes"));
    assert_eq!(sum, 5 * 4 - 9 + 50);

    for (tier, file) in [(&TIERS[1], &in_ram), (&TIERS[2], &in_file)] {
        let run = [&[&file[..], "--ticks", "6", "--input", input][..], &ring].concat();
        let output = spikke(&tier.args(&run), &[]);
        assert_success_with(&output, "input: 4 signal(s)");
        tier.assert_in(&output);
        assert!(
            fs::read(file).expect("read") == expected,
            "the {} tier differs",
            tier.name
        );
    }

    // Stopped and run on: every signal is read once.
    for ticks in ["2", "1", "3"] {
        let run = [
            &[&in_steps[..], "--ticks", ticks, "--input", input][..],
            &ring,
        ]
        .concat();
        assert_success_with(&spikke(&run, &[]), "done:");
    }
    assert!(
        fs::read(&in_steps).expect("read") == expected,
        "three runs differ from one"
    );

    for tier in &TIERS {
        let parts = copies(&parts, tier.name);
        let run = together(&parts, &["--ticks", "6", "--input", input]);
        let output = spikke(&tier.args(&[&run[..], &ring].concat()), &[]);
        assert_success_with(&output, "done:");
        tier.assert_in_parts(&output, 3);
        assert!(
            stitch(&parts, 2) == sections_of(&expected),
            "{}: the parts differ from the whole",
            tier.name
        );
    }

    let run = [&[&without[..], "--ticks", "6"][..], &ring].concat();
    assert_success_with(&spikke(&run, &[]), "done:");
    assert!(
        fs::read(&without).expect("read") != expected,
        "the inputs changed nothing"
    );

    // What isn't a signal of this network is refused before anything runs.
    let bad = dir.path().join("bad.txt");
    fs::write(&bad, "0 5 0 1\n0 1001 0 1\n").expect("write");
    let run = [&[&without[..], "--input", path_str(&bad)][..], &ring].concat();
    let before = fs::read(&without).expect("read");
    assert_failure_with(
        &spikke(&run, &[]),
        "line 2: node 1001 is not in a network of 1001",
    );
    assert!(fs::read(&without).expect("read") == before, "file changed");
    assert_failure_with(
        &spikke(&[SPACE, "3", "new.bin", "--input", input], &[]),
        "only apply when ticks of existing files run",
    );
}

/// The options of a run of 3 ticks of [`RING_MODEL`] that records nodes 330..340 into `rec`.
fn record_options(rec: &str) -> Vec<&str> {
    let mut options = vec!["--ticks", "3", "--model", RING_MODEL];
    options.extend(["--record", rec, "--record-nodes", "330..340"]);
    options
}

/// A recording (`--record`) holds the records of the nodes it names after every tick, the last
/// what the file holds; it is the same in every tier, whole and as three parts run together in
/// every tier. A recording is never replaced, and only nodes of the run can be recorded.
#[test]
fn a_recording_holds_the_nodes_after_every_tick() {
    let dir = tempfile::tempdir().expect("tempdir");
    let (whole, parts) = create_whole_and_parts(dir.path(), RING_MODEL, "a8");
    let record = |name: &str| path_str(&dir.path().join(name)).to_string();
    let in_ram = record("ram.bin");
    fs::copy(&whole, &in_ram).expect("copy the network");
    let in_file = record("file.bin");
    fs::copy(&whole, &in_file).expect("copy the network");
    let gpu = record("gpu.rec");
    // Nodes 330..340 lie across the first two of the three parts: the second starts at 333.

    let run = [&[&whole[..]][..], &record_options(&gpu)].concat();
    let output = spikke(&run, &[]);
    TIERS[0].assert_in(&output);
    assert_success_with(&output, "recording nodes 330..340 after every tick");
    assert_success_with(&output, "recorded 3 tick(s)");
    let recording = fs::read(&gpu).expect("read the recording");
    let frame = 10 * NODE_BYTES;
    assert_eq!(recording.len(), 48 + 3 * frame);
    assert_eq!(&recording[0..8], b"spikkrec");
    assert_eq!(recording[24..32], 330u64.to_le_bytes(), "first node");
    assert_eq!(recording[32..40], 10u64.to_le_bytes(), "nodes");
    assert_eq!(
        recording[40..48],
        1u64.to_le_bytes(),
        "tick of the first frame"
    );
    // Frame k is after tick k + 1, which the model wrote as tick k (info bytes 12..16); the
    // last is what the file holds.
    for tick in 0..3 {
        assert_eq!(
            i32_at(&recording[48 + tick * frame + 1..], 12),
            tick as i32,
            "frame {tick}"
        );
    }
    let after = fs::read(&whole).expect("read");
    let nodes = HEADER + 330 * NODE_BYTES..HEADER + 340 * NODE_BYTES;
    assert_eq!(recording[48 + 2 * frame..], after[nodes]);

    for (tier, file) in [(&TIERS[1], &in_ram), (&TIERS[2], &in_file)] {
        let rec = record(&format!("{}.rec", tier.name));
        let run = [&[&file[..]][..], &record_options(&rec)].concat();
        let output = spikke(&tier.args(&run), &[]);
        assert_success_with(&output, "recorded 3 tick(s)");
        tier.assert_in(&output);
        assert!(
            fs::read(&rec).expect("read") == recording,
            "the {} tier recorded other bytes",
            tier.name
        );
    }

    for tier in &TIERS {
        let parts = copies(&parts, tier.name);
        let split = record(&format!("split.{}.rec", tier.name));
        let output = spikke(&tier.args(&together(&parts, &record_options(&split))), &[]);
        assert_success_with(&output, "recorded 3 tick(s)");
        tier.assert_in_parts(&output, 3);
        assert!(
            fs::read(&split).expect("read") == recording,
            "the parts in the {} tier recorded other bytes",
            tier.name
        );
    }

    // A recording is never replaced, and only nodes of the run can be recorded.
    let run = [&[&whole[..]][..], &record_options(&gpu)].concat();
    assert_failure_with(&spikke(&run, &[]), "creating the recording");
    let other = record("other.rec");
    let run = [&parts[2][..], "--model", RING_MODEL, "--record", &other];
    let run = [&run[..], &["--record-nodes", "0..10"]].concat();
    assert_failure_with(&spikke(&run, &[]), "this run holds nodes 667..1001");
    assert_failure_with(
        &spikke(&[&whole, "--record-nodes", "0..10"], &[]),
        "--record-nodes needs --record FILE",
    );
}

/// The outputs of a tick are what the model's `node` returned, whatever the tier and however
/// the network is split: the whole network and its three parts run together, in every tier.
#[test]
fn a_recording_of_outputs_holds_what_the_nodes_returned() {
    let dir = tempfile::tempdir().expect("tempdir");
    let (whole, parts) = create_whole_and_parts(dir.path(), ECHO_MODEL, "a9");
    let name = |name: &str| path_str(&dir.path().join(name)).to_string();
    // Nodes 330..340 lie across the first two of the three parts.
    let expected: Vec<u8> = (0..2u32)
        .flat_map(|tick| (330..340u32).map(move |node| 1 + node % 7 + 1000 * tick))
        .flat_map(u32::to_le_bytes)
        .collect();
    for tier in &TIERS {
        let wholes = copies(std::slice::from_ref(&whole), tier.name);
        for (kind, files) in [("whole", &wholes), ("split", &copies(&parts, tier.name))] {
            let recording = name(&format!("{kind}.{}.out", tier.name));
            let kind = format!("{kind} {}", tier.name);
            let mut run = together(files, &["--ticks", "2", "--model", ECHO_MODEL]);
            run.extend([
                "--record-outputs",
                &recording[..],
                "--record-nodes",
                "330..340",
            ]);
            let output = spikke(&tier.args(&run), &[]);
            assert_success_with(&output, "recording the outputs of nodes 330..340");
            assert_success_with(&output, "recorded the outputs of 2 tick(s)");
            tier.assert_in_parts(&output, files.len());
            let bytes = fs::read(&recording).expect("read the recording");
            assert_eq!(&bytes[0..8], b"spikkrec", "{kind}");
            assert_eq!(
                bytes[12..16],
                4u32.to_le_bytes(),
                "{kind}: bytes of a record"
            );
            assert_eq!(bytes[24..32], 330u64.to_le_bytes(), "{kind}: first node");
            assert_eq!(bytes[40..48], 1u64.to_le_bytes(), "{kind}: first frame");
            assert!(bytes[48..] == expected, "{kind}: other outputs");
        }
    }
}

/// Replicas read signals from outside and record like a run of one process: the files are
/// those of the whole network run with the same input, a file never holds an input (a
/// checkpoint is written with the next tick's input already on the GPU), and replicas that
/// read other signals don't start. `1a`, the one replica of shard 1, records nodes and outputs
/// of 6 ticks: the same node records as the whole network's recording, and an output of 1 per
/// node and tick ([`RING_MODEL`]); 4 more ticks read every signal once. Every replica of the
/// run is in the same tier, in each tier in turn.
#[test]
fn replicas_take_inputs_and_record() {
    let dir = tempfile::tempdir().expect("tempdir");
    let input = dir.path().join("in.txt");
    // Node 5 is in the first shard, node 700 in the last. Ticks 2 and 6 are read right after a
    // checkpoint, tick 9 after the run of 6 ticks ended.
    let signals = "0 5 0 100\n2 700 0 -9\n2 5 0 50\n5 5 0 7\n6 700 0 3\n9 5 0 1\n";
    fs::write(&input, signals).expect("write the input");
    let input = path_str(&input);
    for tier in SHARD_TIERS {
        let id = id_in("e5", tier);
        let run = TestRun::new_in(
            dir.path(),
            tier,
            RING_MODEL,
            "e5",
            [2, 1, 1],
            "checkpoint: 2",
        );
        let name = |name: &str| path_str(&dir.path().join(format!("{id}.{name}"))).to_string();
        let (nodes, outputs, whole_nodes) = (name("1a.rec"), name("1a.out"), name("whole.rec"));
        let feeds = ["--input", input];
        let recording = ["--record", &nodes, "--record-outputs", &outputs];
        let recording = [&feeds[..], &recording, &["--record-nodes", "335..341"]].concat();

        // A replica without the input isn't one of this run: both notice when they meet.
        let odd = vec![
            run.start_in(tier, "1a", "6", &[], &[]),
            run.start_in(tier, "2a", "6", &feeds, &[]),
        ];
        for output in finish(odd) {
            assert_failure_with(
                &output,
                "run with other signals from outside: every replica of a run needs the same \
                 --input",
            );
            tier.assert_in(&output);
        }

        // Shard 1 has one replica, which computes every tick itself: a replica of a larger group
        // may take a tick's result from its group, and that comes without outputs.
        let mut children = vec![run.start_in(tier, "1a", "6", &recording, &[])];
        for name in ["0a", "0b", "2a"] {
            children.push(run.start_in(tier, name, "6", &feeds, &[]));
        }
        let done = finish(children);
        for output in &done {
            assert_success_with(output, "now at tick 6");
            tier.assert_in(output);
        }
        assert_success_with(&done[0], "recorded 6 tick(s)");
        assert_success_with(&done[0], "recorded the outputs of 6 tick(s)");
        let whole = [&run.whole[..], "--model", RING_MODEL, "--ticks", "6"];
        let whole = [
            &whole[..],
            &feeds,
            &["--record", &whole_nodes, "--record-nodes", "335..341"],
        ]
        .concat();
        assert_success_with(&spikke(&whole, &[]), "done:");
        run.assert_equal_to_whole(6, 2);
        assert!(
            fs::read(&nodes).expect("read") == fs::read(&whole_nodes).expect("read"),
            "{}: the replica recorded other node records than the whole network",
            run.label
        );
        let outputs = fs::read(&outputs).expect("read");
        assert_eq!(
            outputs[40..48],
            1u64.to_le_bytes(),
            "{}: first frame",
            run.label
        );
        // In the ring model every node's output is 1 in every tick.
        let ones: Vec<u8> = [1u32; 36]
            .iter()
            .flat_map(|one| one.to_le_bytes())
            .collect();
        assert!(outputs[48..] == ones, "{}: other outputs", run.label);

        // Run on: every signal is read once, whatever the pieces of the run.
        let children =
            ["0a", "0b", "1a", "2a"].map(|name| run.start_in(tier, name, "4", &feeds, &[]));
        for output in finish(children.into()) {
            assert_success_with(&output, "now at tick 10");
            tier.assert_in(&output);
        }
        let whole = [&run.whole[..], "--model", RING_MODEL, "--ticks", "4"];
        assert_success_with(&spikke(&[&whole[..], &feeds].concat(), &[]), "done:");
        run.assert_equal_to_whole(10, 2);
    }
}

/// Parts that don't fit their share of the RAM budget stay in their files while they run
/// together, and give the bytes of the whole network; inputs, recordings and Ctrl-C work as
/// in the other tiers.
#[test]
fn parts_run_together_in_the_file_tier() {
    let dir = tempfile::tempdir().expect("tempdir");
    let (whole, parts) = create_whole_and_parts(dir.path(), RING_MODEL, "b3");
    let input = dir.path().join("in.txt");
    fs::write(&input, "0 5 0 100\n1 700 1 -9\n3 340 0 7\n").expect("write the input");
    let name = |name: &str| path_str(&dir.path().join(name)).to_string();
    let (rec, out, whole_rec, whole_out) =
        (name("p.rec"), name("p.out"), name("w.rec"), name("w.out"));
    let feeds = |rec: &'static str, out: &'static str| -> Vec<&'static str> {
        let input: &'static str = Box::leak(path_str(&input).to_string().into_boxed_str());
        let mut feeds = vec!["--model", RING_MODEL, "--input", input, "--record", rec];
        feeds.extend(["--record-outputs", out, "--record-nodes", "330..340"]);
        feeds
    };
    let leak = |text: &String| -> &'static str { Box::leak(text.clone().into_boxed_str()) };

    // A Ctrl-C in the second tick (each part is 28 chunks of 12 nodes: step 130 is in tick 2)
    // ends the run with that tick, and every part is whole.
    let mut run: Vec<&str> = parts.iter().map(String::as_str).collect();
    run.extend(["--ticks", "5"]);
    run.extend(feeds(leak(&rec), leak(&out)));
    run.extend(FILE_TIER);
    let output = spikke(&run, &[("SPIKKE_TEST_INTERRUPT_AFTER_CHUNKS", "130")]);
    assert_success_with(&output, "tier: file");
    assert_success_with(&output, "stopped by Ctrl-C after 2 of 5 ticks");
    assert!(
        text(&output.stderr).contains("now being overwritten, tick by tick"),
        "no warning in:\n{}",
        text(&output.stderr)
    );
    let run_whole = |ticks: &'static str, more: &[&'static str]| {
        let run = [&[&whole[..], "--ticks", ticks][..], more].concat();
        assert_success_with(&spikke(&run, &[]), "done:");
    };
    run_whole("2", &feeds(leak(&whole_rec), leak(&whole_out)));
    let whole_bytes = fs::read(&whole).expect("read whole");
    assert!(
        stitch(&parts, 2) == sections_of(&whole_bytes),
        "the parts differ from the whole network after 2 ticks"
    );
    for (ours, theirs) in [(&rec, &whole_rec), (&out, &whole_out)] {
        assert!(
            fs::read(ours).expect("read") == fs::read(theirs).expect("read"),
            "{ours} differs from the whole network's recording"
        );
    }

    // Run on to tick 5: the input of tick 3 is read once.
    let input = leak(&path_str(&input).to_string());
    let more = ["--model", RING_MODEL, "--input", input];
    let mut run: Vec<&str> = parts.iter().map(String::as_str).collect();
    run.extend(["--ticks", "3"]);
    run.extend(more);
    run.extend(FILE_TIER);
    assert_success_with(&spikke(&run, &[]), "now at tick 5");
    run_whole("3", &more);
    let whole_bytes = fs::read(&whole).expect("read whole");
    assert!(
        stitch(&parts, 2) == sections_of(&whole_bytes),
        "the parts differ from the whole network after 5 ticks"
    );
    for part in &parts {
        assert_eq!(
            fs::read(part).expect("read")[12..16],
            [0; 4],
            "status of {part}"
        );
    }

    // A forced quit inside a tick leaves the parts marked, and they are refused.
    let mut run: Vec<&str> = parts.iter().map(String::as_str).collect();
    run.extend(["--model", RING_MODEL]);
    run.extend(FILE_TIER);
    let output = spikke(&run, &[("SPIKKE_TEST_QUIT_AFTER_CHUNKS", "50")]);
    assert_eq!(output.status.code(), Some(130));
    for part in &parts {
        assert!(
            text(&output.stderr).contains(&format!("interrupted: {part} is corrupted")),
            "{part} not reported in:\n{}",
            text(&output.stderr)
        );
    }
    assert_failure_with(&spikke(&run, &[]), "interrupted");
}

/// A run of one process answers the monitor while it holds its files: where it is, and its
/// records and outputs between two ticks.
#[test]
fn the_monitor_shows_a_run_of_one_process() {
    let dir = tempfile::tempdir().expect("tempdir");
    let (whole, parts) = create_whole_and_parts(dir.path(), ECHO_MODEL, "b7");
    let before = fs::read(&whole).expect("read the network");
    let mut files = vec![&whole[..]];
    files.extend(parts.iter().map(String::as_str));
    let monitor = RunningMonitor::start(&files);
    let token = Some(monitor.token.as_str());
    let wait_for = |running: usize| wait_for_running(&monitor, running);
    let u32_at = |bytes: &[u8], at: usize| {
        u32::from_le_bytes(bytes[at * 4..at * 4 + 4].try_into().expect("4 bytes"))
    };

    // One file, about ten seconds of ticks.
    let run = start_spikke(&[&whole, "--model", ECHO_MODEL, "--ticks", "8000"], &[]);
    let list = wait_for(1);
    assert!(list.contains("\"tier\":\"gpu\""), "list: {list}");
    assert!(list.contains("\"end\":8000"), "list: {list}");
    let bytes = "/api/replicas/b7.whole.bin/bytes";
    let (status, nodes) = monitor.get(&format!("{bytes}?section=nodes&first=0&count=3"), token);
    assert_eq!(status, 200, "nodes: {}", text(&nodes));
    assert_eq!(nodes[0], nodes[NODE_BYTES], "records of two ticks");
    assert_eq!(nodes[0], nodes[2 * NODE_BYTES], "records of two ticks");
    let (status, edges) = monitor.get(&format!("{bytes}?section=edges&first=7&count=2"), token);
    assert_eq!(status, 200);
    let from = EDGE_OFFSET + 7 * EDGE_BYTES;
    assert_eq!(edges, before[from..from + 2 * EDGE_BYTES]);
    // An output of the echo model is 1 + coordinate 0 + 1000 · tick: nodes 0, 1 and 2 of one
    // tick.
    let started = std::time::Instant::now();
    let outputs = loop {
        let (status, outputs) =
            monitor.get(&format!("{bytes}?section=outputs&first=0&count=3"), token);
        if status == 200 {
            break outputs;
        }
        assert_eq!(status, 404, "outputs: {}", text(&outputs));
        assert!(started.elapsed().as_secs() < 30, "never an output");
    };
    let first = u32_at(&outputs, 0);
    assert_eq!((first - 1) % 1000, 0, "node 0 is at coordinate 0");
    assert_eq!(u32_at(&outputs, 1), first + 1);
    assert_eq!(u32_at(&outputs, 2), first + 2);
    let (status, traffic) = monitor.get("/api/replicas/b7.whole.bin/traffic", token);
    assert_eq!(status, 200, "traffic: {}", text(&traffic));
    let (status, events) = monitor.get("/api/replicas/b7.whole.bin/events", token);
    let events = text(&events);
    assert_eq!(status, 200, "events: {events}");
    assert!(
        events.contains("the run started at tick"),
        "events: {events}"
    );
    assert_success_with(&finish(vec![run]).remove(0), "now at tick 8000");
    let list = text(&monitor.get("/api/replicas", token).1);
    assert!(!list.contains("\"running\":true"), "list: {list}");
    assert!(list.contains("\"tick\":8000"), "list: {list}");
    // The run is over: what it kept is still shown, and a request that waits for more comes
    // back empty when its wait is over.
    let (_, events) = monitor.get("/api/replicas/b7.whole.bin/events", token);
    let events = text(&events);
    assert!(events.contains("the run started at tick"), "kept: {events}");
    assert!(
        events.contains("writing the file at tick 8000"),
        "kept: {events}"
    );
    let waited = std::time::Instant::now();
    let url = "/api/replicas/b7.whole.bin/events?after=100000&wait=1";
    let (status, none) = monitor.get(url, token);
    assert_eq!(status, 200, "{}", text(&none));
    assert!(text(&none).contains("\"events\":[]"), "{}", text(&none));
    assert!(waited.elapsed().as_millis() >= 900, "it didn't wait");

    // The parts of a network run together: each answers for its own file.
    let mut args: Vec<&str> = parts.iter().map(String::as_str).collect();
    args.extend(["--model", ECHO_MODEL, "--ticks", "4000"]);
    let run = start_spikke(&args, &[]);
    let list = wait_for(3);
    assert!(list.contains("\"shardCount\":3"), "list: {list}");
    let bytes = "/api/replicas/b7.part1.bin/bytes";
    let (status, nodes) = monitor.get(&format!("{bytes}?section=nodes&first=0&count=2"), token);
    assert_eq!(status, 200, "nodes: {}", text(&nodes));
    assert_eq!(nodes[0], nodes[NODE_BYTES], "records of two ticks");
    assert_success_with(&finish(vec![run]).remove(0), "now at tick 4000");
}

/// A model whose `edge` returns new info changes its edges in every tick, and every tier
/// and the parts of a network run together give the same bytes, edges included.
#[test]
fn edges_change_themselves_the_same_in_every_tier() {
    let dir = tempfile::tempdir().expect("tempdir");
    let (whole, parts) = create_whole_and_parts(dir.path(), HEBB_MODEL, "c4");
    let copy = |name: &str| {
        let path = path_str(&dir.path().join(name)).to_string();
        fs::copy(&whole, &path).expect("copy the network");
        path
    };
    let (in_ram, in_file, in_steps) = (copy("ram.bin"), copy("file.bin"), copy("steps.bin"));
    let before = fs::read(&whole).expect("read");
    let hebb = ["--model", HEBB_MODEL, "--ticks", "5"];
    assert_success_with(
        &spikke(&[&[&whole[..]][..], &hebb].concat(), &[]),
        "tier: gpu",
    );
    let after = fs::read(&whole).expect("read");
    assert!(
        after[..80] == before[..80] && after[88..HEADER] == before[88..HEADER],
        "the header's shape changed"
    );

    // Edge `i` of a node starts with weight `i + 1` and gains one in every tick its node
    // fires in: node 0 (coordinate 0) in ticks 0, 2 and 4, node 1 in ticks 1 and 3.
    let edge = |bytes: &[u8], node: usize, i: usize| -> [u8; 3] {
        let at = EDGE_OFFSET + (node * 3 + i) * EDGE_BYTES;
        // The version byte, then after the 3 coordinates the weight and the tick it last
        // changed in.
        [bytes[at], bytes[at + 7], bytes[at + 8]]
    };
    assert_eq!(edge(&before, 0, 0), [0, 1, 0]);
    assert_eq!(edge(&after, 0, 0), [0, 4, 4]);
    assert_eq!(edge(&after, 0, 2), [0, 6, 4]);
    assert_eq!(edge(&after, 1, 1), [0, 4, 3]);
    // Node 3 reads what nodes 2, 1 and 0 sent it through their edges 0, 1 and 2, with
    // the weights they had before each tick: 1, 2, 3 at first.
    let read = |bytes: &[u8], node: usize| -> i32 {
        let at = HEADER + node * NODE_BYTES + 1;
        i32::from_le_bytes(bytes[at..at + 4].try_into().expect("4 bytes"))
    };
    // Sent in ticks 0..4 and read by the end of tick 4: nodes 0 and 2 fire in ticks 0 and 2
    // (weights 3, 4 and 1, 2), node 1 in ticks 1 and 3 (weights 2, 3).
    assert_eq!(read(&after, 3), (3 + 4) + (1 + 2) + (2 + 3));

    for (tier, file, options) in [
        ("ram", &in_ram, &RAM_TIER[..]),
        ("file", &in_file, &FILE_TIER),
    ] {
        let run = [&[&file[..]][..], &hebb, options].concat();
        assert_success_with(&spikke(&run, &[]), &format!("tier: {tier}"));
        assert!(
            fs::read(file).expect("read") == after,
            "the {tier} tier differs"
        );
    }
    // In pieces: 2 ticks, then 3.
    for ticks in ["2", "3"] {
        let run = [&in_steps[..], "--model", HEBB_MODEL, "--ticks", ticks];
        assert_success_with(&spikke(&run, &[]), "done:");
    }
    assert!(
        fs::read(&in_steps).expect("read") == after,
        "a run in pieces differs"
    );
    // The parts together, in every tier.
    for tier in &TIERS {
        let files = copies(&parts, tier.name);
        let output = spikke(&tier.args(&together(&files, &hebb)), &[]);
        assert_success_with(&output, "now at tick 5");
        tier.assert_in_parts(&output, 3);
        assert!(
            stitch(&files, 1) == sections_of(&after),
            "{}: the parts differ from the whole network",
            tier.name
        );
    }
}

/// Budgets that put a [`HOP_MODEL`] graph of 8 nodes of one edge each (a space of one
/// dimension) into each tier, whole (chunks of 4 nodes in the `ram` and `file` tiers) and as two
/// halves run together (chunks of 2): 148 GPU bytes for a chunk of 4 of the whole, 114 for one
/// of 2 of a half; 300 bytes of RAM for a chunk of 4 in the file tier, 150 for one of 2. The
/// room for the lists to grow is the run's own (see [`CHUNK_BUDGETS`]).
const HOP_TIERS: [Tier; 3] = [
    Tier {
        name: "gpu",
        options: &[],
    },
    Tier {
        name: "ram",
        options: &["--gpu-budget", "280"],
    },
    Tier {
        name: "file",
        options: &["--gpu-budget", "280", "--ram-budget", "380"],
    },
];

/// An edge that returns another destination leads there from the next tick on: it sends
/// with the destination it had when the tick began. The same bytes in every tier.
#[test]
fn a_edge_moves_itself() {
    let dir = tempfile::tempdir().expect("tempdir");
    let out = dir.path().join("hop.bin");
    let path = path_str(&out);
    assert_success_with(
        &spikke(&["8", "1", path, "--model", HOP_MODEL], &[]),
        "done:",
    );
    let created = fs::read(&out).expect("read");
    let mut files: Vec<Vec<u8>> = Vec::new();
    for tier in &HOP_TIERS {
        fs::write(&out, &created).expect("write");
        let output = spikke(
            &tier.args(&[path, "--model", HOP_MODEL, "--ticks", "6"]),
            &[],
        );
        assert_success_with(&output, "now at tick 6");
        tier.assert_in(&output);
        let bytes = fs::read(&out).expect("read");
        let case = tier.name;
        // A space of one dimension: an edge is the version byte, one coordinate and 5 info
        // bytes.
        let (nodes, edge_bytes) = (8, 8);
        let edge_offset = HEADER + nodes * NODE_BYTES;
        let inbox_offset = edge_offset + nodes * edge_bytes;
        // Node 0's edge moved once: its entry left a hole in the list of node 1, and a
        // new one of 14 bytes ends the list of node 2.
        assert_eq!(
            bytes.len(),
            inbox_offset + nodes * 4 + whole_targets_bytes(nodes, 1, edge_bytes) + 14,
            "{case}: file length"
        );
        let lists = lists_of(&bytes);
        assert!(
            by_source(&lists) == inverted_edges(&[&bytes]),
            "{case}: the lists aren't the edges by destination"
        );
        assert_eq!(lists[2], [(1, 0), (0, 0)], "{case}: the list of node 2");
        assert_eq!(holes_of(&bytes, case), 1, "{case}: holes");
        let word = |at: usize| i32::from_le_bytes(bytes[at..at + 4].try_into().expect("4 bytes"));
        let read: Vec<i32> = (0..nodes)
            .map(|node| word(HEADER + node * NODE_BYTES + 1))
            .collect();
        // Node 1 reads the sends of ticks 0, 1 and 2; node 2 those of ticks 3 and 4, and the
        // send of tick 5 waits in its inbox.
        assert_eq!(
            read,
            [0, 3, 2, 0, 0, 0, 0, 0],
            "{case}: what each node read"
        );
        let inboxes: Vec<i32> = (0..nodes)
            .map(|node| word(inbox_offset + node * 4))
            .collect();
        assert_eq!(inboxes, [0, 0, 1, 0, 0, 0, 0, 0], "{case}: inboxes");
        let to = |node: usize| {
            let at = edge_offset + node * edge_bytes + 1;
            u16::from_le_bytes(bytes[at..at + 2].try_into().expect("2 bytes"))
        };
        assert_eq!(to(0), 2, "{case}: node 0's edge moved");
        for node in 1..nodes {
            assert_eq!(
                usize::from(to(node)),
                (node + 1) % nodes,
                "{case}: edge of node {node}"
            );
        }
        files.push(bytes);
    }
    assert!(files[1] == files[0], "the ram tier differs");
    assert!(files[2] == files[0], "the file tier differs");
}

/// Budgets that put a [`NUDGE_MODEL`] graph of 8 nodes (in a space of 8 or of 1 × 8) in the
/// `ram` tier (chunks of 4) and in the `file` tier: 300 or 324 bytes for the chunks, and 768 for
/// a tick's edits (2 per node, 48 bytes each), which the host holds in every tier.
const NUDGE_RAM_TIER: [&str; 2] = ["--gpu-budget", "700"];
const NUDGE_FILE_TIER: [&str; 4] = ["--gpu-budget", "700", "--ram-budget", "1160"];

/// The tiers of [`NUDGE_RAM_TIER`] and [`NUDGE_FILE_TIER`]. They put the two halves of such a
/// graph, run together, into the same tiers, in chunks of 2: each gets half the budgets.
const NUDGE_TIERS: [Tier; 3] = [
    Tier {
        name: "gpu",
        options: &[],
    },
    Tier {
        name: "ram",
        options: &NUDGE_RAM_TIER,
    },
    Tier {
        name: "file",
        options: &NUDGE_FILE_TIER,
    },
];

/// What each node of a graph of 8 nodes of `model` (either nudge model) adds up in 4 ticks:
/// with [`NUDGE_ECHO_MODEL`], byte 0 of its incoming edge as ticks 1 and 2 read it, the edits
/// of ticks 0 and 1 (see `nodes_edit_edges_the_same_in_every_tier`).
fn nudge_sums(model: &str) -> [i32; 8] {
    if model == NUDGE_ECHO_MODEL {
        [41, 41, 21, 41, 41, 41, 41, 21]
    } else {
        [0; 8]
    }
}

/// Nodes edit edges of other nodes, and the edits are applied in the order of the
/// edge, then of the node that asked, the same in every tier, also where records share
/// words (a space of two dimensions has records of 10 bytes). The next tick reads the edited
/// edges, also in the `gpu` tier, where they stay on the GPU between ticks.
#[test]
fn nodes_edit_edges_the_same_in_every_tier() {
    let dir = tempfile::tempdir().expect("tempdir");
    for (label, model) in [("nudge", NUDGE_MODEL), ("echo", NUDGE_ECHO_MODEL)] {
        for (space, edge_bytes) in [("8", 8), ("1x8", 10)] {
            let g = dir.path().join(format!("{label}-{space}.bin"));
            let path = path_str(&g);
            assert_success_with(&spikke(&[space, "1", path, "--model", model], &[]), "done:");
            let created = fs::read(&g).expect("read");
            let mut files: Vec<Vec<u8>> = Vec::new();
            for tier in &NUDGE_TIERS {
                let case = format!("{label} {space} {}", tier.name);
                fs::write(&g, &created).expect("write");
                let run = [path, "--model", model, "--ticks", "4"];
                let output = spikke(&tier.args(&run), &[]);
                assert_success_with(&output, "now at tick 4");
                tier.assert_in(&output);
                let stdout = text(&output.stdout);
                // Node 3's second edit names an edge that doesn't exist, in each of 4 ticks.
                assert!(stdout.contains("dropped 4 edits"), "{case}:\n{stdout}");
                let bytes = fs::read(&g).expect("read");
                let edge_offset = HEADER + 8 * NODE_BYTES;
                let weights: Vec<u8> = (0..8)
                    .map(|s| bytes[edge_offset + (s + 1) * edge_bytes - 5])
                    .collect();
                // Edge 6's editors are nodes 7 (10 + t) and 0 (20 + t), and 0 comes first;
                // edge 1 lost its second edit; every other one gets 20 + t last. t = 3.
                assert_eq!(
                    weights,
                    [23, 13, 23, 23, 23, 23, 13, 23],
                    "{case}: byte 0 of each edge's info"
                );
                // A node reads in tick t what its edge sent in t - 1, which is what the
                // edits of t - 2 left: in ticks 2 and 3, 20 + 21, or 10 + 11 from edges 1 and
                // 6. The first tick reads the 0 of tick 0.
                let sums: Vec<i32> = (0..8)
                    .map(|n| {
                        let at = HEADER + n * NODE_BYTES + 1;
                        i32::from_le_bytes(bytes[at..at + 4].try_into().expect("4 bytes"))
                    })
                    .collect();
                assert_eq!(sums, nudge_sums(model), "{case}: what each node read");
                files.push(bytes);
            }
            assert!(
                files[0] == files[1],
                "{label} {space}: the ram tier differs"
            );
            assert!(
                files[0] == files[2],
                "{label} {space}: the file tier differs"
            );
        }
    }
}

/// Edits to edges of another shard reach it at the barrier: the two parts together give the
/// whole network in every tier, whether they stay on the GPU from one tick to the next, are
/// streamed through it from RAM, or stay in their files.
#[test]
fn shards_that_edit_give_the_whole_network() {
    let dir = tempfile::tempdir().expect("tempdir");
    for (label, model) in [("nudge", NUDGE_MODEL), ("echo", NUDGE_ECHO_MODEL)] {
        let name = |file: &str| path_str(&dir.path().join(format!("{label}-{file}"))).to_string();
        let whole = name("whole.bin");
        let create = ["8", "1", &whole, "--model", model, "--network", "5e"];
        assert_success_with(&spikke(&create, &[]), "done:");
        let mut parts: Vec<String> = Vec::new();
        for shard in ["0/2", "1/2"] {
            let part = name(&format!("part{}.bin", &shard[..1]));
            let create = ["8", "1", &part, "--model", model, "--network", "5e"];
            let create = [&create[..], &["--shard", shard]].concat();
            assert_success_with(&spikke(&create, &[]), "done:");
            parts.push(part);
        }
        let created: Vec<Vec<u8>> = parts
            .iter()
            .map(|part| fs::read(part).expect("read"))
            .collect();
        let run = [&whole, "--model", model, "--ticks", "4"];
        assert_success_with(&spikke(&run, &[]), "dropped 4 edits");
        let of_whole = spikke(&["digest", &whole], &[]);
        assert_success_with(&of_whole, "at tick 4: ");
        let bytes = fs::read(&whole).expect("read");
        let sums: Vec<i32> = (0..8)
            .map(|n| {
                let at = HEADER + n * NODE_BYTES + 1;
                i32::from_le_bytes(bytes[at..at + 4].try_into().expect("4 bytes"))
            })
            .collect();
        assert_eq!(sums, nudge_sums(model), "{label}: what each node read");
        for tier in &NUDGE_TIERS {
            for (part, bytes) in parts.iter().zip(&created) {
                fs::write(part, bytes).expect("write");
            }
            let run = together(&parts, &["--model", model, "--ticks", "4"]);
            let output = spikke(&tier.args(&run), &[]);
            assert_success_with(&output, "dropped 4 edits");
            tier.assert_in_parts(&output, 2);
            let digest = spikke(&[&["digest"][..], &together(&parts, &[])].concat(), &[]);
            assert_eq!(
                text(&digest.stdout),
                text(&of_whole.stdout),
                "{label} {}: the parts differ from the whole network",
                tier.name
            );
        }
    }
}

/// Bytes `5·k + j` of a pattern for the info bytes of the edge records: non-zero, and they differ
/// from one record to the next.
fn edge_info_pattern(record: usize) -> [u8; 5] {
    let mut info = [0u8; 5];
    for (j, byte) in info.iter_mut().enumerate() {
        *byte = ((record * 5 + j) % 251 + 1) as u8;
    }
    info
}

/// Writes [`edge_info_pattern`] into the 5 info bytes (the last of each record) of every edge
/// record of `file` that `fill` names, `edges` records of `edge_bytes` from `edge_offset`. Where
/// each edge leads stays as it is: a valid position.
fn fill_edge_info(
    file: &mut [u8],
    edge_offset: usize,
    edges: usize,
    edge_bytes: usize,
    fill: impl Fn(usize) -> bool,
) {
    let section = &mut file[edge_offset..edge_offset + edges * edge_bytes];
    for (record, bytes) in section.chunks_exact_mut(edge_bytes).enumerate() {
        if fill(record) {
            bytes[edge_bytes - 5..].copy_from_slice(&edge_info_pattern(record));
        }
    }
}

/// A run whose edges don't change writes no edge record, in any tier: every byte of the edge
/// section stays as it was, and the run says it wrote none.
#[test]
fn a_tick_that_changes_no_edge_writes_none() {
    let dir = tempfile::tempdir().expect("tempdir");
    let g = dir.path().join("g.bin");
    let mut before = create_graph(&g);
    fill_edge_info(
        &mut before,
        EDGE_OFFSET,
        SPACE_NODES * 3,
        EDGE_BYTES,
        |_| true,
    );
    for tier in &TIERS {
        fs::write(&g, &before).expect("write the pattern");
        let output = spikke(&tier.args(&[path_str(&g), "--ticks", "2"]), &[]);
        tier.assert_in(&output);
        let tier = tier.name;
        assert_success_with(&output, "processed, 0 edge record(s) written");
        let after = fs::read(&g).expect("read");
        assert!(
            after[EDGE_OFFSET..INBOX_OFFSET] == before[EDGE_OFFSET..INBOX_OFFSET],
            "the {tier} tier changed the edges"
        );
        assert_eq!(node_ticks(&after, 0), 2, "the {tier} tier ran 2 ticks");
    }
}

/// Of edges that run every tick, only the record of the one that changed is written, once,
/// in the tick it moved in: every other keeps the bytes it had in the file.
#[test]
fn only_changed_edges_are_written() {
    let dir = tempfile::tempdir().expect("tempdir");
    let g = dir.path().join("hop.bin");
    let path = path_str(&g);
    // A line of 1000 nodes, one edge each: a record is the version, one coordinate and the
    // 5 info bytes.
    let (nodes, edge_bytes) = (1000, 8);
    assert_success_with(
        &spikke(&["1000", "1", path, "--model", HOP_MODEL], &[]),
        "done:",
    );
    let edge_offset = HEADER + nodes * NODE_BYTES;
    let mut before = fs::read(&g).expect("read");
    fill_edge_info(&mut before, edge_offset, nodes, edge_bytes, |record| {
        record != 0
    });
    let to = |bytes: &[u8], node: usize| {
        let at = edge_offset + node * edge_bytes + 1;
        u16::from_le_bytes(bytes[at..at + 2].try_into().expect("2 bytes"))
    };
    for tier in &TIERS {
        fs::write(&g, &before).expect("write the pattern");
        let output = spikke(
            &tier.args(&[path, "--model", HOP_MODEL, "--ticks", "6"]),
            &[],
        );
        tier.assert_in(&output);
        let tier = tier.name;
        assert_success_with(&output, "processed, 1 edge record(s) written");
        let after = fs::read(&g).expect("read");
        assert_eq!(to(&after, 0), 2, "{tier}: node 0's edge moved");
        let record = |bytes: &[u8], node: usize| {
            let at = edge_offset + node * edge_bytes;
            bytes[at..at + edge_bytes].to_vec()
        };
        for node in 1..nodes {
            assert_eq!(
                record(&after, node),
                record(&before, node),
                "{tier}: edge of node {node}"
            );
        }
    }
}

/// The file tier writes the edges that changed in each tick: a run of 6 ticks one at a time
/// gives the file one run of 6 gives, and so does the gpu tier, which writes each edge that
/// changed once.
#[test]
fn ticks_in_pieces_write_what_one_run_writes() {
    let dir = tempfile::tempdir().expect("tempdir");
    let whole = dir.path().join("whole.bin");
    let path = path_str(&whole);
    assert_success_with(
        &spikke(&[SPACE, "3", path, "--model", HEBB_MODEL], &[]),
        "done:",
    );
    let copy = |name: &str| {
        let to = dir.path().join(name);
        fs::copy(&whole, &to).expect("copy");
        path_str(&to).to_string()
    };
    let (pieces, in_gpu) = (copy("pieces.bin"), copy("gpu.bin"));
    let hebb = ["--model", HEBB_MODEL];
    // The edges of a node change in the ticks it fires in: of each row of 7 nodes, the 4
    // of an even coordinate 0 in even ticks, the other 3 in odd ones.
    let changed_in = |tick: usize| {
        if tick.is_multiple_of(2) {
            4 * 143 * 3
        } else {
            3 * 143 * 3
        }
    };
    let run = [&[path, "--ticks", "6"][..], &hebb, &FILE_TIER].concat();
    let output = spikke(&run, &[]);
    assert_success_with(&output, "tier: file");
    let written: usize = (0..6).map(changed_in).sum();
    assert_success_with(&output, &format!("processed, {written} edge record(s)"));
    for tick in 0..6 {
        let run = [&[&pieces[..], "--ticks", "1"][..], &hebb, &FILE_TIER].concat();
        let output = spikke(&run, &[]);
        assert_success_with(&output, "tier: file");
        let written = changed_in(tick);
        assert_success_with(&output, &format!("processed, {written} edge record(s)"));
    }
    let run = [&[&in_gpu[..], "--ticks", "6"][..], &hebb].concat();
    let output = spikke(&run, &[]);
    assert_success_with(&output, "tier: gpu");
    assert_success_with(&output, "processed, 3003 edge record(s)");
    let expected = fs::read(&whole).expect("read");
    assert_eq!(expected[80..88], 6u64.to_le_bytes(), "tick count");
    assert!(
        fs::read(&pieces).expect("read") == expected,
        "6 runs of one tick differ from one run of 6"
    );
    assert!(
        fs::read(&in_gpu).expect("read") == expected,
        "the gpu tier differs from the file tier"
    );
}

/// A network whose node count (7 × 5 × 3 = 105) is a multiple neither of 4 nor of the chunks the
/// budgets give: the GPU runs 4 nodes an invocation (the last runs 1), the `ram` tier takes
/// chunks of 16 nodes (the last of 9) and the `file` tier chunks of 8 (the last of 1). Created
/// and run 3 ticks of [`RING_MODEL`] in each tier, it gives the model's closed form, and the same
/// bytes in every tier.
#[test]
fn a_last_chunk_smaller_than_the_others_in_every_tier() {
    const ODD_TIERS: [Tier; 3] = [
        Tier {
            name: "gpu",
            options: &[],
        },
        Tier {
            name: "ram",
            options: &["--gpu-budget", "2000"],
        },
        Tier {
            name: "file",
            options: &["--gpu-budget", "1000", "--ram-budget", "2K"],
        },
    ];
    // How many chunks each tier's plan line says. Chunks other than the only one are a multiple
    // of 4 nodes, so 7 chunks of 105 nodes are of 16 (the last of 9) and 14 are of 8 (the last
    // of 1).
    let chunk_counts = [1, 7, 14];
    let nodes = 105;
    let edge_offset = HEADER + nodes * NODE_BYTES;
    let inbox_offset = edge_offset + nodes * 3 * EDGE_BYTES;
    let dir = tempfile::tempdir().expect("tempdir");
    let mut files: Vec<Vec<u8>> = Vec::new();
    for (tier, count) in ODD_TIERS.iter().zip(chunk_counts) {
        let chunks = format!(" per chunk, {count} chunks");
        let g = dir.path().join(format!("{}.bin", tier.name));
        let create = [
            "7x5x3",
            "3",
            path_str(&g),
            "--model",
            RING_MODEL,
            "--network",
            "75",
        ];
        let output = spikke(&tier.args(&create), &[]);
        tier.assert_in(&output);
        assert_success_with(&output, &chunks);
        let run = [path_str(&g), "--model", RING_MODEL, "--ticks", "3"];
        let output = spikke(&tier.args(&run), &[]);
        tier.assert_in(&output);
        assert_success_with(&output, &chunks);
        assert_success_with(&output, "now at tick 3");
        let file = fs::read(&g).expect("read");
        assert_eq!(
            file.len(),
            inbox_offset + nodes * 8 + whole_targets_bytes(nodes, 3, EDGE_BYTES),
            "{}: file length",
            tier.name
        );
        // Every node has one incoming edge of each index: edges 0 and 2 send 1 and 3 on channel
        // 0, edge 1 sends 2 on channel 1, in every tick; ticks 1 and 2 read what was sent.
        for (node, record) in file[HEADER..edge_offset]
            .chunks_exact(NODE_BYTES)
            .enumerate()
        {
            let case = format!("{} node {node}", tier.name);
            assert_eq!(record[0], 0, "version of {case}");
            let info = &record[1..];
            assert_eq!(i32_at(info, 0), 4, "channel 0 of {case}");
            assert_eq!(i32_at(info, 4), 2, "channel 1 of {case}");
            assert_eq!(i32_at(info, 8), 8, "sum of {case}");
            assert_eq!(i32_at(info, 12), 2, "last tick of {case}");
        }
        for (node, inbox) in file[inbox_offset..inbox_offset + nodes * 8]
            .chunks_exact(8)
            .enumerate()
        {
            let read = (i32_at(inbox, 0), i32_at(inbox, 4));
            assert_eq!(read, (4, 2), "{}: inbox {node}", tier.name);
        }
        files.push(file);
    }
    assert!(files[1] == files[0], "the ram tier differs");
    assert!(files[2] == files[0], "the file tier differs");
}

/// A space of one node can't be streamed: a chunk is at least one node, and a network that is one
/// chunk is never streamed through the GPU, so it is planned into the `gpu` tier whatever the
/// budgets. Created and run 2 ticks of [`STILL_MODEL`] (its one edge leads to itself) with
/// the budgets of each tier, it prints `tier: gpu` every time and gives the same bytes; a RAM
/// budget too small for the node is refused and writes nothing.
#[test]
fn a_space_of_one_node_is_planned_in_the_gpu_tier_whatever_the_budgets() {
    let dir = tempfile::tempdir().expect("tempdir");
    let mut files: Vec<Vec<u8>> = Vec::new();
    for tier in &TIERS {
        let g = dir.path().join(format!("{}.bin", tier.name));
        let output = spikke(&tier.args(&["1", "1", path_str(&g), "--network", "1"]), &[]);
        assert_success_with(&output, "1 nodes (1 space) × 1 edges per node");
        TIERS[0].assert_in(&output);
        let output = spikke(&tier.args(&[path_str(&g), "--ticks", "2"]), &[]);
        assert_success_with(&output, "now at tick 2");
        TIERS[0].assert_in(&output);
        let file = fs::read(&g).expect("read");
        // The edge leads to position 0, the node itself: its record is all zeros.
        assert_ticks(&file, 1, 1, 2, tier.name);
        files.push(file);
    }
    assert!(files[1] == files[0], "with the ram tier's budgets");
    assert!(files[2] == files[0], "with the file tier's budgets");

    // The node's records take 17 + 8 bytes (a space of one dimension: an edge is a version
    // byte, one coordinate and 5 info bytes). The `file` tier needs room for 3 copies of a
    // chunk, and the `ram` tier for the sections and 2 copies of a chunk: 75 bytes either way,
    // so no budget puts the node in the `file` tier rather than the `ram` one, and that is the
    // `gpu` tier, since the chunk is the whole network. One byte less, besides what the run
    // keeps for the lists ([`list_reserve`]), is refused (a GPU that shares the host's memory
    // needs more still).
    let record_bytes = NODE_BYTES + 8;
    let section = list_reserve(&files[0], 0, false, Barriers::Process) as usize;
    let too_little = (section + 3 * record_bytes - 1).to_string();
    let g = dir.path().join("gpu.bin");
    let output = spikke_as_given(&[path_str(&g), "--ram-budget", &too_little], &[]);
    assert_failure_with(
        &output,
        &format!(
            "the edgeTarget section, room for it to double and what a barrier holds of it, kept \
             for the run, and one node need {section} + {} bytes of host memory, more than the \
             RAM budget of {too_little}",
            3 * record_bytes
        ),
    );
    assert!(
        fs::read(&g).expect("read") == files[0],
        "a refused run wrote"
    );
}

/// `--ticks 0` is refused when the command line is read, before any budget is read or anything
/// is planned or runs, for one file and for the parts of a network run together: every file
/// keeps its bytes. The loop over the tiers' budget options checks only that they don't change
/// the refusal: nothing here is tier-specific.
#[test]
fn zero_ticks_are_refused_and_change_nothing() {
    let dir = tempfile::tempdir().expect("tempdir");
    let (whole, parts) = create_whole_and_parts(dir.path(), RING_MODEL, "c0");
    let files: Vec<&str> = together(&parts, &[&whole[..]]);
    let before: Vec<Vec<u8>> = files.iter().map(|f| fs::read(f).expect("read")).collect();
    for tier in &TIERS {
        for run in [vec![&whole[..]], together(&parts, &[])] {
            let run = [&run[..], &["--ticks", "0", "--model", RING_MODEL]].concat();
            let output = spikke(&tier.args(&run), &[]);
            assert_failure_with(
                &output,
                "--ticks must be a whole number of at least 1, got '0'",
            );
            assert!(
                !text(&output.stdout).contains("tier: "),
                "{}: a refused run was planned",
                tier.name
            );
        }
    }
    for (file, before) in files.iter().zip(&before) {
        assert!(fs::read(file).expect("read") == *before, "{file} changed");
    }
}

/// Five ticks of [`HEBB_MODEL`], whose edges change in every tick, in one run and in two (2,
/// then 3) give the same file, in every tier, and the same in all three.
#[test]
fn a_run_in_pieces_equals_one_run_in_every_tier() {
    let dir = tempfile::tempdir().expect("tempdir");
    let new = dir.path().join("new.bin");
    let create = [SPACE, "3", path_str(&new), "--model", HEBB_MODEL];
    assert_success_with(&spikke(&create, &[]), "done:");
    let new = [path_str(&new).to_string()];
    let mut files: Vec<Vec<u8>> = Vec::new();
    for tier in &TIERS {
        let (one, pieces) = (
            copies(&new, &format!("{}.one", tier.name)),
            copies(&new, tier.name),
        );
        let run = [&one[0][..], "--model", HEBB_MODEL, "--ticks", "5"];
        let output = spikke(&tier.args(&run), &[]);
        assert_success_with(&output, "now at tick 5");
        tier.assert_in(&output);
        for (ticks, now) in [("2", "now at tick 2"), ("3", "now at tick 5")] {
            let run = [&pieces[0][..], "--model", HEBB_MODEL, "--ticks", ticks];
            let output = spikke(&tier.args(&run), &[]);
            assert_success_with(&output, now);
            tier.assert_in(&output);
        }
        let file = fs::read(&one[0]).expect("read");
        assert_eq!(
            file[80..88],
            5u64.to_le_bytes(),
            "{}: tick count",
            tier.name
        );
        assert!(
            fs::read(&pieces[0]).expect("read") == file,
            "{}: a run in pieces differs from one run",
            tier.name
        );
        files.push(file);
    }
    assert!(files[1] == files[0], "the ram tier differs");
    assert!(files[2] == files[0], "the file tier differs");
}

/// [`NUDGE_MOVE_MODEL`] in a space of 1 × 8 (edge records of 10 bytes, so neighbours share
/// words): every edge changes its own info in every tick, while even nodes move edges of
/// the other half of the network, some to lead into the other half, and overwrite the info of
/// their neighbours' edges. Four ticks, whole and as two parts run together, in every tier
/// (whole in the `ram` tier in chunks of 4 nodes, the parts in chunks of 2), give the model's
/// closed form in every record, the lists of its edges by destination, and one digest.
#[test]
fn edits_that_move_and_share_words_in_every_tier() {
    let dir = tempfile::tempdir().expect("tempdir");
    let name = |file: &str| path_str(&dir.path().join(file)).to_string();
    let create = |path: &str, more: &[&str]| {
        let create = [
            "1x8",
            "1",
            path,
            "--model",
            NUDGE_MOVE_MODEL,
            "--network",
            "5e",
        ];
        assert_success_with(&spikke(&[&create[..], more].concat(), &[]), "done:");
    };
    let whole = [name("whole.bin")];
    create(&whole[0], &[]);
    let parts = [name("part0.bin"), name("part1.bin")];
    create(&parts[0], &["--shard", "0/2"]);
    create(&parts[1], &["--shard", "1/2"]);
    let (nodes, edge_bytes) = (8, 10);
    let edge_offset = HEADER + nodes * NODE_BYTES;
    let inbox_offset = edge_offset + nodes * edge_bytes;
    let ticks = ["--model", NUDGE_MOVE_MODEL, "--ticks", "4"];
    let mut digests: Vec<String> = Vec::new();
    for tier in &NUDGE_TIERS {
        let whole = copies(&whole, tier.name);
        let output = spikke(&tier.args(&together(&whole, &ticks)), &[]);
        assert_success_with(&output, "now at tick 4");
        tier.assert_in(&output);
        assert!(
            !text(&output.stdout).contains("dropped"),
            "{}: every edit names an edge",
            tier.name
        );
        let bytes = fs::read(&whole[0]).expect("read");
        // The four edges moved in tick 0 left a hole each and were appended at the end of the
        // lists: an entry of 16 bytes each. They stay where they are from then on.
        assert_eq!(
            bytes.len(),
            inbox_offset + nodes * 4 + whole_targets_bytes(nodes, 1, edge_bytes) + 4 * 16,
            "{}: length",
            tier.name
        );
        for m in 0..nodes {
            let case = format!("{} node {m}", tier.name);
            // Tick 0 sent 1 to every node; ticks 1 and 2 sent 2 to every even one.
            let (read, waiting) = if m % 2 == 0 { (5, 2) } else { (1, 0) };
            let record = &bytes[HEADER + m * NODE_BYTES..][..NODE_BYTES];
            let mut expected = [0u8; NODE_BYTES];
            expected[1..5].copy_from_slice(&i32::to_le_bytes(read));
            assert_eq!(record, expected, "{case}");
            assert_eq!(
                i32_at(&bytes, inbox_offset + m * 4),
                waiting,
                "inbox of {case}"
            );
            // The version, coordinates 0 and 1 of where the edge leads, and its 5 info bytes:
            // moved two on with its own tick count, or one on with its neighbour's edit of tick 3.
            let (to, info) = if m % 2 == 0 {
                ((m + 2) % nodes, [0, 4])
            } else {
                ((m + 1) % nodes, [103, 200])
            };
            let mut expected = vec![0u8, 0, 0];
            expected.extend((to as u16).to_le_bytes());
            expected.extend(info);
            expected.extend([0, 0, 0]);
            let edge = &bytes[edge_offset + m * edge_bytes..][..edge_bytes];
            assert_eq!(edge, expected, "edge of {case}");
        }
        let of_whole = spikke(&[&["digest"][..], &together(&whole, &[])].concat(), &[]);
        assert_success_with(&of_whole, "at tick 4: ");

        let parts = copies(&parts, tier.name);
        let output = spikke(&tier.args(&together(&parts, &ticks)), &[]);
        assert_success_with(&output, "now at tick 4");
        tier.assert_in_parts(&output, 2);
        assert!(
            stitch_sections(&parts, 1, edge_bytes, Lists::Moved)
                == sections_with(&bytes, Lists::Moved),
            "{}: the parts differ from the whole network",
            tier.name
        );
        let of_parts = spikke(&[&["digest"][..], &together(&parts, &[])].concat(), &[]);
        assert_eq!(
            text(&of_parts.stdout),
            text(&of_whole.stdout),
            "{}: digests",
            tier.name
        );
        digests.push(text(&of_whole.stdout));
    }
    assert_eq!(digests[1], digests[0], "the ram tier differs");
    assert_eq!(digests[2], digests[0], "the file tier differs");
}

/// Creates a network of 8 nodes of one edge each with `model`, whole and as its two halves
/// (network `5e`), in `dir` with names that start with `label`; returns the whole and the halves.
fn create_halves(dir: &Path, model: &str, label: &str) -> (String, Vec<String>) {
    let name = |file: &str| path_str(&dir.join(format!("{label}-{file}"))).to_string();
    let whole = name("whole.bin");
    let create = ["8", "1", &whole, "--model", model, "--network", "5e"];
    assert_success_with(&spikke(&create, &[]), "done:");
    let mut halves: Vec<String> = Vec::new();
    for shard in ["0/2", "1/2"] {
        let half = name(&format!("half{}.bin", &shard[..1]));
        let create = ["8", "1", &half, "--model", model, "--network", "5e"];
        let create = [&create[..], &["--shard", shard]].concat();
        assert_success_with(&spikke(&create, &[]), "done:");
        halves.push(half);
    }
    (whole, halves)
}

/// What `spikke digest` prints for the files `files`, after asserting that it ran.
fn digest_of(files: &[String]) -> String {
    let output = spikke(&[&["digest"][..], &together(files, &[])].concat(), &[]);
    assert_success_with(&output, "at tick ");
    text(&output.stdout)
}

/// Edges that move leave the list of the node they led to and join the end of the list of
/// the one they lead to, at the barrier of the tick they moved in, in every tier: in
/// [`HOP_MODEL`] node 0's edge moves itself in tick 2, and in [`NUDGE_MOVE_MODEL`] nodes
/// move edges of the other half of the network in tick 0, then ask for the same destination
/// in every tick after. After 1, 2 and 5 ticks every list of the whole network is the edges
/// that lead to its node, and the section holds those lists, a hole of zeros for each move and
/// the free pointer at its end. The two halves run together have the whole network's lists, so
/// an edge moved by a node of the other half left one half's list and joined the other's,
/// and the same digest.
#[test]
fn lists_are_the_inverted_edges_after_every_tick() {
    let dir = tempfile::tempdir().expect("tempdir");
    // The moves after 1, 2 and 5 ticks: an entry of 14 bytes each (one coordinate) in the whole
    // network, and those of the edges that end in a half in it.
    let cases: [(&str, &str, &[Tier; 3], [usize; 3]); 2] = [
        ("hop", HOP_MODEL, &HOP_TIERS, [0, 0, 1]),
        ("nudge_move", NUDGE_MOVE_MODEL, &NUDGE_TIERS, [4, 4, 4]),
    ];
    for (label, model, tiers, moves) in cases {
        let (whole, halves) = create_halves(dir.path(), model, label);
        let created: Vec<usize> = [&whole, &halves[0], &halves[1]]
            .iter()
            .map(|file| targets_len(&fs::read(file).expect("read")))
            .collect();
        for (ticks, moves) in ["1", "2", "5"].into_iter().zip(moves) {
            for tier in tiers {
                let case = format!("{label}, {ticks} ticks, {}", tier.name);
                let suffix = format!("{ticks}.{}", tier.name);
                let run = ["--model", model, "--ticks", ticks];
                let now = format!("now at tick {ticks}");

                let one = copies(std::slice::from_ref(&whole), &suffix);
                let output = spikke(&tier.args(&together(&one, &run)), &[]);
                assert_success_with(&output, &now);
                tier.assert_in(&output);
                let bytes = fs::read(&one[0]).expect("read");
                let lists = lists_of(&bytes);
                assert!(
                    by_source(&lists) == inverted_edges(&[&bytes]),
                    "{case}: the lists aren't the edges by destination"
                );
                assert_eq!(holes_of(&bytes, &case), moves, "{case}: holes");
                assert_eq!(
                    targets_len(&bytes),
                    created[0] + 14 * moves,
                    "{case}: an entry appended for each move"
                );

                let two = copies(&halves, &suffix);
                let output = spikke(&tier.args(&together(&two, &run)), &[]);
                assert_success_with(&output, &now);
                tier.assert_in_parts(&output, 2);
                let parts: Vec<Vec<u8>> = two
                    .iter()
                    .map(|part| fs::read(part).expect("read"))
                    .collect();
                let mut joined: Vec<Vec<(u64, u32)>> = Vec::new();
                for ((part, file), created) in parts.iter().zip(&two).zip(&created[1..]) {
                    let lists = lists_of(part);
                    let holes = holes_of(part, file);
                    let appended = (targets_len(part) - created) / 14;
                    assert_eq!(appended, holes, "{case}: {file} appended an entry per hole");
                    joined.extend(lists);
                }
                assert!(
                    joined == lists,
                    "{case}: the halves' lists aren't the whole's"
                );
                let refs: Vec<&[u8]> = parts.iter().map(Vec::as_slice).collect();
                assert!(
                    by_source(&joined) == inverted_edges(&refs),
                    "{case}: the halves' lists aren't their edges by destination"
                );
                assert_eq!(digest_of(&two), digest_of(&one), "{case}: digests");
            }
        }
    }
}

/// A half of a network run alone moves only its own edges, as it applies only the edits of
/// its own edges: in each tier, [`NUDGE_MOVE_MODEL`]'s half `1/2` run alone for 1 tick, whose
/// nodes ask to move edges of the other half only, keeps the lists `create` wrote byte for
/// byte, though one of those moves would have joined the list of its node 4; and
/// [`HOP_MODEL`]'s half `0/2` run alone for 5 ticks moves its node 0's edge from the list of
/// node 1 to that of node 2, while the edge of node 7, of the other half, stays in the
/// list of node 0.
#[test]
fn a_shard_run_alone_moves_only_its_own_edges() {
    // Budgets that put a half (4 nodes) of each model into each tier: chunks of 2 nodes.
    const NUDGE_HALF_TIERS: [Tier; 3] = [
        Tier {
            name: "gpu",
            options: &[],
        },
        Tier {
            name: "ram",
            options: &["--gpu-budget", "250"],
        },
        Tier {
            name: "file",
            options: &["--gpu-budget", "250", "--ram-budget", "534"],
        },
    ];
    const HOP_HALF_TIERS: [Tier; 3] = [
        Tier {
            name: "gpu",
            options: &[],
        },
        Tier {
            name: "ram",
            options: &["--gpu-budget", "150"],
        },
        Tier {
            name: "file",
            options: &["--gpu-budget", "150", "--ram-budget", "190"],
        },
    ];
    let dir = tempfile::tempdir().expect("tempdir");
    let (_, nudge) = create_halves(dir.path(), NUDGE_MOVE_MODEL, "nudge_move");
    let (_, hop) = create_halves(dir.path(), HOP_MODEL, "hop");
    let created = fs::read(&nudge[1]).expect("read");
    for tier in &NUDGE_HALF_TIERS {
        let half = copies(&nudge[1..], tier.name);
        let run = [&half[0][..], "--model", NUDGE_MOVE_MODEL, "--ticks", "1"];
        let output = spikke(&tier.args(&run), &[]);
        assert_success_with(&output, "now at tick 1");
        tier.assert_in(&output);
        let bytes = fs::read(&half[0]).expect("read");
        assert_eq!(
            lists_of(&bytes),
            lists_of(&created),
            "{}: the lists of half 1",
            tier.name
        );
        assert!(
            bytes[sections_end(&bytes)..] == created[sections_end(&created)..],
            "{}: the section of half 1 changed",
            tier.name
        );
    }
    let created = fs::read(&hop[0]).expect("read");
    for tier in &HOP_HALF_TIERS {
        let half = copies(&hop[..1], tier.name);
        let run = [&half[0][..], "--model", HOP_MODEL, "--ticks", "5"];
        let output = spikke(&tier.args(&run), &[]);
        assert_success_with(&output, "now at tick 5");
        tier.assert_in(&output);
        let bytes = fs::read(&half[0]).expect("read");
        // Node n's edge leads to n + 1, but node 0's to 2 from tick 2 on; node 7's is of
        // the other half.
        assert_eq!(
            lists_of(&bytes),
            [vec![(7, 0)], vec![], vec![(1, 0), (0, 0)], vec![(2, 0)]],
            "{}: the lists of half 0",
            tier.name
        );
        assert_eq!(holes_of(&bytes, tier.name), 1, "{}: holes", tier.name);
        assert_eq!(
            targets_len(&bytes),
            targets_len(&created) + 14,
            "{}: one entry appended",
            tier.name
        );
    }
}

/// The budgets of [`TIERS`] for a `SPACE` network of [`GROW_MODEL`], whole or its three parts
/// together, with room in the `file` tier's RAM budget for a tick's edges to add on top (1001
/// nodes ask for one of 56 bytes each: `CONNECT_HOST_BYTES` in `src/domain/plan/`), which the
/// file tier holds whole: 16 KiB and those, less than the records and the inboxes.
const GROW_SPACE_TIERS: [Tier; 3] = [
    Tier {
        name: "gpu",
        options: &[],
    },
    Tier {
        name: "ram",
        options: &RAM_TIER,
    },
    Tier {
        name: "file",
        options: &["--gpu-budget", "6060", "--ram-budget", "71K"],
    },
];

/// A run whose incoming lists outgrow the room it planned for them (as much again as the section)
/// stops cleanly, in every tier: [`GROW_MODEL`] adds an edge to every node of `SPACE` in every
/// tick, an entry of 18 bytes each, so its 62 070-byte section grows by 18 018 bytes a tick and
/// outgrows its room in the fourth (a compaction takes nothing back: there are no holes). A run
/// asked for 6 ticks ends after that tick with the error that says so, the file whole at tick 4
/// and complete: byte for byte that of runs of one tick that reached tick 4 (its last tick may
/// outgrow the room, since no tick reads the lists after it), with every list the 3 edges that
/// lead to its node and the 4 it gained, and no hole. A second run plans for the lists as they
/// are and goes on to tick 6, the file then that of six runs of one tick. The three parts of the
/// network run together all stop at tick 4 with the same error, and with the whole's digest there
/// and after a second run.
#[test]
fn a_run_stops_cleanly_when_its_lists_outgrow_their_room() {
    const OUTGROWN: &str = "the incoming lists (edgeTarget) grew past the room this run \
                            planned for them at tick 4: run again to go on; the next run plans \
                            for the lists as they are";
    let dir = tempfile::tempdir().expect("tempdir");
    let (whole, parts) = create_whole_and_parts(dir.path(), GROW_MODEL, "d1");
    let ticks_of = |files: &[String], tier: &Tier, ticks: &str| -> Output {
        let run = ["--model", GROW_MODEL, "--ticks", ticks];
        spikke(&tier.args(&together(files, &run)), &[])
    };
    for tier in &GROW_SPACE_TIERS {
        let case = tier.name;
        let stopped = copies(std::slice::from_ref(&whole), &format!("stopped.{case}"));
        let output = ticks_of(&stopped, tier, "6");
        tier.assert_in(&output);
        assert_failure_with(&output, OUTGROWN);
        let stdout = text(&output.stdout);
        assert!(
            stdout.contains("4 ticks, now at tick 4") && !stdout.contains("Ctrl-C"),
            "{case}: the run didn't end at tick 4 as outgrown lists end it:\n{stdout}"
        );
        let bytes = fs::read(&stopped[0]).expect("read");
        let lists = lists_of(&bytes);
        assert!(
            by_source(&without_connects(&lists)) == inverted_edges(&[&bytes]),
            "{case}: the lists without the connects aren't the edges by destination"
        );
        assert!(
            lists.iter().all(|list| list.len() == 3 + 4),
            "{case}: a list isn't 3 edges and 4 connects"
        );
        assert_eq!(holes_of(&bytes, case), 0, "{case}: no edge moved");
        assert_eq!(
            targets_len(&bytes),
            SPACE_TARGETS_BYTES + 4 * SPACE_NODES * 18,
            "{case}: an entry appended for each connect"
        );

        // The same network in runs that never outgrow their room: one tick each.
        let steps = copies(std::slice::from_ref(&whole), &format!("steps.{case}"));
        let mut digests = Vec::new();
        for tick in 1..=6 {
            let output = ticks_of(&steps, tier, "1");
            assert_success_with(&output, &format!("now at tick {tick}"));
            tier.assert_in(&output);
            digests.push(digest_of(&steps));
            if tick == 4 {
                assert!(
                    fs::read(&steps[0]).expect("read") == bytes,
                    "{case}: the stopped run's file isn't that of runs that reached tick 4"
                );
            }
        }
        assert_eq!(digest_of(&stopped), digests[3], "{case}: digests at tick 4");
        let output = ticks_of(&stopped, tier, "2");
        assert_success_with(&output, "2 ticks, now at tick 6");
        tier.assert_in(&output);
        assert!(
            fs::read(&stopped[0]).expect("read") == fs::read(&steps[0]).expect("read"),
            "{case}: the second run's file isn't that of runs that reached tick 6"
        );
        assert_eq!(digest_of(&stopped), digests[5], "{case}: digests at tick 6");

        let parts = copies(&parts, case);
        let output = ticks_of(&parts, tier, "6");
        tier.assert_in_parts(&output, 3);
        assert_failure_with(&output, OUTGROWN);
        let stdout = text(&output.stdout);
        assert!(
            stdout.contains("3 parts overwritten") && stdout.contains("now at tick 4"),
            "{case}: the parts didn't all end at tick 4:\n{stdout}"
        );
        assert_eq!(
            digest_of(&parts),
            digests[3],
            "{case}: the parts' digest at tick 4"
        );
        let output = ticks_of(&parts, tier, "2");
        assert_success_with(&output, "3 parts overwritten");
        tier.assert_in_parts(&output, 3);
        assert_eq!(
            digest_of(&parts),
            digests[5],
            "{case}: the parts' digest at tick 6"
        );
    }
}

/// Appends `holes` holes of zeros to the `edgeTarget` section of the graph file at `path` (as
/// an edge that moved leaves in it), with the free pointer and the header's length of the
/// section at its new end: the same lists, in a longer section.
fn add_holes(path: &str, holes: usize) {
    let mut bytes = fs::read(path).expect("read");
    let entry_bytes = 2 * sizes_of(&bytes).len() + 12;
    let section = sections_end(&bytes);
    bytes.resize(bytes.len() + holes * entry_bytes, 0);
    let length = (bytes.len() - section) as u64;
    bytes[52..60].copy_from_slice(&length.to_le_bytes());
    bytes[section..section + 8].copy_from_slice(&length.to_le_bytes());
    fs::write(path, bytes).expect("write");
}

/// A run whose view of a chunk's lists outgrows the room the GPU holds for it stops cleanly, in
/// every tier of [`GROW_SPACE_TIERS`], while the section still has room in RAM: the `SPACE`
/// network of [`GROW_MODEL`], whose lists gain an entry of 18 bytes each in every tick, with a
/// hole of zeros added to each file's section for each of its entries before the first run (as
/// many bytes as the lists use, so no barrier compacts them). The host's room, as much again as
/// the 116 124-byte section of the whole, lasts until tick 7, but a view holds the lists alone:
/// a chunk of `c` nodes starts with a view of `8 + 8c + 54c` bytes and room for as much again, and
/// its 7 entries a list after 4 ticks take `8 + 134c`, past it. A run asked for 6 ticks ends after
/// the fourth with the error that names the first chunk's nodes (the whole network only in the
/// `gpu` tier), its view's length and the GPU's room for it; the file is whole
/// at tick 4 and complete, byte for byte that of runs of one tick that reached tick 4, and a
/// second run plans for the lists as they are and goes on to tick 6, the file then that of six
/// runs of one tick. The three parts of the network, with holes of their own, run together all
/// stop at tick 4, with the whole's digest there and after a second run.
#[test]
fn a_view_that_outgrows_its_room_stops_the_run_cleanly() {
    let dir = tempfile::tempdir().expect("tempdir");
    let (whole, parts) = create_whole_and_parts(dir.path(), GROW_MODEL, "d3");
    for file in parts.iter().chain(std::iter::once(&whole)) {
        let nodes = lists_of(&fs::read(file).expect("read")).len();
        add_holes(file, 3 * nodes);
    }
    let holed = fs::read(&whole).expect("read");
    assert_eq!(holes_of(&holed, "holed"), 3 * SPACE_NODES);
    assert_eq!(targets_len(&holed), 116_124, "the holed section's length");
    let ticks_of = |files: &[String], tier: &Tier, ticks: &str| -> Output {
        let run = ["--model", GROW_MODEL, "--ticks", ticks];
        spikke(&tier.args(&together(files, &run)), &[])
    };
    // The chunk a view error names, after checking the rest of it against the chunk's size.
    let outgrown_chunk = |output: &Output, case: &str| -> u64 {
        let stderr = text(&output.stderr);
        let prefix = "the incoming lists (edgeTarget) of nodes 0..";
        let Some((_, rest)) = stderr.split_once(prefix) else {
            panic!("{case}: no view outgrew its room:\n{stderr}");
        };
        let digits: String = rest.chars().take_while(char::is_ascii_digit).collect();
        let chunk: u64 = digits.parse().expect("the end of the chunk");
        assert_failure_with(
            output,
            &format!(
                "{prefix}{chunk} grew to {} bytes on the GPU, past the {} this run holds there \
                 for a chunk's lists, at tick 4: run again to go on; the next run plans for the \
                 lists as they are",
                8 + 134 * chunk,
                2 * (8 + 62 * chunk)
            ),
        );
        chunk
    };
    for tier in &GROW_SPACE_TIERS {
        let case = tier.name;
        let stopped = copies(std::slice::from_ref(&whole), &format!("stopped.{case}"));
        let output = ticks_of(&stopped, tier, "6");
        tier.assert_in(&output);
        let chunk = outgrown_chunk(&output, case);
        assert_eq!(
            chunk == SPACE_NODES as u64,
            case == "gpu",
            "{case}: a chunk of {chunk} nodes"
        );
        let stdout = text(&output.stdout);
        assert!(
            stdout.contains("4 ticks, now at tick 4") && !stdout.contains("Ctrl-C"),
            "{case}: the run didn't end at tick 4 as outgrown lists end it:\n{stdout}"
        );
        let bytes = fs::read(&stopped[0]).expect("read");
        assert_eq!(bytes[12..16], [0; 4], "{case}: status");
        let lists = lists_of(&bytes);
        assert!(
            lists.iter().all(|list| list.len() == 3 + 4),
            "{case}: a list isn't 3 edges and 4 connects"
        );
        assert_eq!(holes_of(&bytes, case), 3 * SPACE_NODES, "{case}: the holes");

        let steps = copies(std::slice::from_ref(&whole), &format!("steps.{case}"));
        let mut digests = Vec::new();
        for tick in 1..=6 {
            let output = ticks_of(&steps, tier, "1");
            assert_success_with(&output, &format!("now at tick {tick}"));
            tier.assert_in(&output);
            digests.push(digest_of(&steps));
            if tick == 4 {
                assert!(
                    fs::read(&steps[0]).expect("read") == bytes,
                    "{case}: the stopped run's file isn't that of runs that reached tick 4"
                );
            }
        }
        let output = ticks_of(&stopped, tier, "2");
        assert_success_with(&output, "2 ticks, now at tick 6");
        tier.assert_in(&output);
        assert!(
            fs::read(&stopped[0]).expect("read") == fs::read(&steps[0]).expect("read"),
            "{case}: the second run's file isn't that of runs that reached tick 6"
        );

        let parts = copies(&parts, case);
        let output = ticks_of(&parts, tier, "6");
        tier.assert_in_parts(&output, 3);
        assert_failure_with(
            &output,
            "this run holds there for a chunk's lists, at tick 4",
        );
        let stdout = text(&output.stdout);
        assert!(
            stdout.contains("3 parts overwritten") && stdout.contains("now at tick 4"),
            "{case}: the parts didn't all end at tick 4:\n{stdout}"
        );
        assert_eq!(
            digest_of(&parts),
            digests[3],
            "{case}: the parts' digest at tick 4"
        );
        let output = ticks_of(&parts, tier, "2");
        assert_success_with(&output, "3 parts overwritten");
        tier.assert_in_parts(&output, 3);
        assert_eq!(
            digest_of(&parts),
            digests[5],
            "{case}: the parts' digest at tick 6"
        );
    }
}

/// Creates a `SPACE` network of [`DRIFT_MODEL`] with 3 edges per node in `dir`, whole in one
/// file; returns the path.
fn create_drift(dir: &Path) -> String {
    let out = path_str(&dir.join("drift.bin")).to_string();
    let create = [SPACE, "3", &out, "--model", DRIFT_MODEL];
    assert_success_with(&spikke(&create, &[]), "done:");
    out
}

/// [`DRIFT_MODEL`] moves every edge of `SPACE` in every tick, so each tick leaves a hole of 18
/// bytes for each of its 3003 edges and appends it again. Before the lists were compacted, a
/// run outgrew its room (as much again as the 62 070-byte section) in the second tick; now a
/// barrier whose holes outweigh the entries in use compacts the heap: the holes equal them after
/// every odd tick and are taken back after every even one. A run of 12 ticks doesn't stop, in
/// every tier: its lists are the edges by destination, with no hole, in a section as long as
/// it was created. The same network in 12 runs of one tick ends with the same file, and after
/// each the lists are the edges by destination, the holes those of the rule, and the section
/// shorter than twice its length after `create`. The three tiers give the same bytes.
#[test]
fn a_model_that_keeps_moving_runs_without_stopping() {
    const TICKS: u64 = 12;
    let dir = tempfile::tempdir().expect("tempdir");
    let created = create_drift(dir.path());
    let ticks_of = |files: &[String], tier: &Tier, ticks: &str| -> Output {
        let run = ["--model", DRIFT_MODEL, "--ticks", ticks];
        spikke(&tier.args(&together(files, &run)), &[])
    };
    let mut files: Vec<Vec<u8>> = Vec::new();
    for tier in &TIERS {
        let case = tier.name;
        let one = copies(std::slice::from_ref(&created), &format!("one.{case}"));
        let output = ticks_of(&one, tier, &TICKS.to_string());
        assert_success_with(&output, &format!("{TICKS} ticks, now at tick {TICKS}"));
        tier.assert_in(&output);
        let bytes = fs::read(&one[0]).expect("read");
        assert!(
            by_source(&lists_of(&bytes)) == inverted_edges(&[&bytes]),
            "{case}: the lists aren't the edges by destination"
        );
        assert_eq!(
            holes_of(&bytes, case),
            0,
            "{case}: holes after tick {TICKS}"
        );
        assert_eq!(
            targets_len(&bytes),
            SPACE_TARGETS_BYTES,
            "{case}: the section's length"
        );

        let steps = copies(std::slice::from_ref(&created), &format!("steps.{case}"));
        for tick in 1..=TICKS {
            let output = ticks_of(&steps, tier, "1");
            assert_success_with(&output, &format!("now at tick {tick}"));
            tier.assert_in(&output);
            let step = fs::read(&steps[0]).expect("read");
            assert!(
                by_source(&lists_of(&step)) == inverted_edges(&[&step]),
                "{case}: the lists aren't the edges by destination at tick {tick}"
            );
            let holes = if tick % 2 == 1 { SPACE_NODES * 3 } else { 0 };
            assert_eq!(holes_of(&step, case), holes, "{case}: holes at tick {tick}");
            assert!(
                targets_len(&step) < 2 * SPACE_TARGETS_BYTES,
                "{case}: a section of {} bytes at tick {tick}",
                targets_len(&step)
            );
        }
        assert!(
            fs::read(&steps[0]).expect("read") == bytes,
            "{case}: runs of one tick differ from one run of {TICKS}"
        );
        files.push(bytes);
    }
    assert!(files[1] == files[0], "the ram tier differs");
    assert!(files[2] == files[0], "the file tier differs");
}

/// The `SPACE` network of [`DRIFT_MODEL`] whole and as its three parts run together, a tick at a
/// time for 6 ticks, in every tier: each file counts its own holes and compacts its own heap (each
/// part's edges all move, and as many join its lists as leave them, so every file has a hole
/// for each of its entries after an odd tick and none after an even one). After every tick the
/// digest of the parts is the whole's, and their lists, put together, are the whole's.
#[test]
fn parts_compact_on_their_own_and_keep_the_lists_of_the_whole() {
    let dir = tempfile::tempdir().expect("tempdir");
    let (whole, parts) = create_whole_and_parts(dir.path(), DRIFT_MODEL, "d2");
    for tier in &TIERS {
        let case = tier.name;
        let one = copies(std::slice::from_ref(&whole), case);
        let three = copies(&parts, case);
        for tick in 1..=6u64 {
            let run = ["--model", DRIFT_MODEL, "--ticks", "1"];
            let output = spikke(&tier.args(&together(&one, &run)), &[]);
            assert_success_with(&output, &format!("now at tick {tick}"));
            tier.assert_in(&output);
            let output = spikke(&tier.args(&together(&three, &run)), &[]);
            assert_success_with(&output, "3 parts overwritten");
            assert_success_with(&output, &format!("now at tick {tick}"));
            tier.assert_in_parts(&output, 3);
            assert_eq!(
                digest_of(&three),
                digest_of(&one),
                "{case}: digests at tick {tick}"
            );
            for part in &three {
                let bytes = fs::read(part).expect("read");
                let nodes = u64::from_le_bytes(bytes[16..24].try_into().expect("8")) as usize;
                let holes = if tick % 2 == 1 { 3 * nodes } else { 0 };
                assert_eq!(
                    holes_of(&bytes, case),
                    holes,
                    "{case}: holes of {part} at tick {tick}"
                );
            }
            let whole_bytes = fs::read(&one[0]).expect("read");
            assert!(
                stitch_sections(&three, 3, EDGE_BYTES, Lists::Moved)
                    == sections_with(&whole_bytes, Lists::Moved),
                "{case}: the parts differ from the whole at tick {tick}"
            );
        }
    }
}

/// A Ctrl-C in the tick that compacts the lists ends the run at the end of that tick, in every
/// tier (in the `file` tier after the first of the tick's 17 chunks): the `SPACE` network of
/// [`DRIFT_MODEL`], run to tick 1 (a hole for each of its 3003 entries), then asked for 3 ticks
/// with a Ctrl-C in the first, whose barrier compacts the heap. The file is complete, opens, holds
/// at tick 2 the edges by destination with no hole, its section as long as when it was created
/// in the header and in the file's length, and is byte for byte, digest too, that of a run of one
/// tick from tick 1.
#[test]
fn ctrl_c_in_the_tick_that_compacts_leaves_the_file_whole() {
    let dir = tempfile::tempdir().expect("tempdir");
    let created = create_drift(dir.path());
    let at_one = copies(std::slice::from_ref(&created), "one");
    let output = spikke(
        &together(&at_one, &["--model", DRIFT_MODEL, "--ticks", "1"]),
        &[],
    );
    assert_success_with(&output, "now at tick 1");
    TIERS[0].assert_in(&output);
    assert_eq!(
        holes_of(&fs::read(&at_one[0]).expect("read"), "tick 1"),
        SPACE_NODES * 3
    );
    // The gpu tier counts its one chunk once a tick, the ram tier each of its chunks once when
    // processed and the file tier each once: step 1 is in the run's first tick.
    for tier in &TIERS {
        let case = tier.name;
        let stopped = copies(&at_one, &format!("stopped.{case}"));
        let run = tier.args(&together(
            &stopped,
            &["--model", DRIFT_MODEL, "--ticks", "3"],
        ));
        let output = spikke(&run, &[("SPIKKE_TEST_INTERRUPT_AFTER_CHUNKS", "1")]);
        tier.assert_in(&output);
        assert_success_with(&output, "stopped by Ctrl-C after 1 of 3 ticks");
        assert_success_with(&output, "now at tick 2,");
        let bytes = fs::read(&stopped[0]).expect("read");
        assert_eq!(
            bytes[12..16],
            [0, 0, 0, 0],
            "{case}: status must be complete"
        );
        assert_eq!(bytes[80..88], 2u64.to_le_bytes(), "{case}: tick count");
        assert_eq!(
            targets_len(&bytes),
            SPACE_TARGETS_BYTES,
            "{case}: the section's length in the header"
        );
        assert_eq!(sections_end(&bytes), INBOX_END, "{case}: the file's length");
        assert!(
            by_source(&lists_of(&bytes)) == inverted_edges(&[&bytes]),
            "{case}: the lists aren't the edges by destination"
        );
        assert_eq!(holes_of(&bytes, case), 0, "{case}: holes");
        let reference = copies(&at_one, &format!("reference.{case}"));
        let run = tier.args(&together(
            &reference,
            &["--model", DRIFT_MODEL, "--ticks", "1"],
        ));
        let output = spikke(&run, &[]);
        assert_success_with(&output, "now at tick 2");
        tier.assert_in(&output);
        assert_eq!(
            digest_of(&stopped),
            digest_of(&reference),
            "{case}: digests"
        );
        assert!(
            bytes == fs::read(&reference[0]).expect("read"),
            "{case}: the file isn't that of a run of 2 ticks"
        );
    }
}

/// Part 0 of 2 of a [`NUDGE_MODEL`] network of 8 nodes, run alone for 4 ticks: the edits its
/// nodes ask for of edges of the other part are dropped and not counted, only node 3's
/// edit of an edge that doesn't exist is (once a tick), and its own edges get its own
/// nodes' edits; the same bytes in every tier.
#[test]
fn a_shard_run_alone_drops_edits_to_other_shards() {
    // Budgets that put the part (4 nodes, edits of 2 a node) into each tier.
    const PART_TIERS: [Tier; 3] = [
        Tier {
            name: "gpu",
            options: &[],
        },
        Tier {
            name: "ram",
            options: &["--gpu-budget", "250"],
        },
        Tier {
            name: "file",
            options: &["--gpu-budget", "250", "--ram-budget", "534"],
        },
    ];
    let dir = tempfile::tempdir().expect("tempdir");
    let part = [path_str(&dir.path().join("part0.bin")).to_string()];
    let create = [
        "8",
        "1",
        &part[0],
        "--model",
        NUDGE_MODEL,
        "--network",
        "5e",
    ];
    assert_success_with(
        &spikke(&[&create[..], &["--shard", "0/2"]].concat(), &[]),
        "done:",
    );
    let edge_offset = HEADER + 4 * NODE_BYTES;
    let mut files: Vec<Vec<u8>> = Vec::new();
    for tier in &PART_TIERS {
        let part = copies(&part, tier.name);
        let run = [&part[0][..], "--model", NUDGE_MODEL, "--ticks", "4"];
        let output = spikke(&tier.args(&run), &[]);
        assert_success_with(&output, "now at tick 4");
        tier.assert_in(&output);
        assert!(
            text(&output.stderr).contains("runs alone: what it sends to the other parts is lost"),
            "{}: no warning in:\n{}",
            tier.name,
            text(&output.stderr)
        );
        // Nodes 0..4 ask for 8 edits a tick: 3 of edges of nodes 4..8, and node 3's
        // second names an edge that doesn't exist. Only that one is counted.
        assert_success_with(&output, "dropped 4 edits to edges that don't exist");
        let bytes = fs::read(&part[0]).expect("read");
        let weights: Vec<u8> = (0..4)
            .map(|s| bytes[edge_offset + (s + 1) * 8 - 5])
            .collect();
        // Edge 0's editors are nodes 1 (10 + t) and 2 (20 + t), edge 1's node 2 (its
        // second, of node 3, was dropped), edge 2's node 3 (its second, of node 4, is
        // in the other part) and edge 3's nodes 4 and 5, of the other part. t = 3.
        assert_eq!(
            weights,
            [23, 13, 13, 0],
            "{}: byte 0 of each edge's info",
            tier.name
        );
        files.push(bytes);
    }
    assert!(files[1] == files[0], "the ram tier differs");
    assert!(files[2] == files[0], "the file tier differs");
}

/// A file run 2 ticks in the `file` tier, then 2 in the `gpu` tier, then 2 in the `ram` tier
/// gives the file one run of 6 ticks gives, with [`HEBB_MODEL`], whose edges change in every
/// tick.
#[test]
fn a_file_moves_between_tiers_between_runs() {
    let dir = tempfile::tempdir().expect("tempdir");
    let one = dir.path().join("one.bin");
    let create = [SPACE, "3", path_str(&one), "--model", HEBB_MODEL];
    assert_success_with(&spikke(&create, &[]), "done:");
    let moved = copies(&[path_str(&one).to_string()], "moved");
    let run = [path_str(&one), "--model", HEBB_MODEL, "--ticks", "6"];
    assert_success_with(&spikke(&run, &[]), "now at tick 6");
    for (tier, now) in [
        (&TIERS[2], "now at tick 2"),
        (&TIERS[0], "now at tick 4"),
        (&TIERS[1], "now at tick 6"),
    ] {
        let run = [&moved[0][..], "--model", HEBB_MODEL, "--ticks", "2"];
        let output = spikke(&tier.args(&run), &[]);
        assert_success_with(&output, now);
        tier.assert_in(&output);
    }
    assert!(
        fs::read(&moved[0]).expect("read") == fs::read(&one).expect("read"),
        "runs in three tiers differ from one run"
    );
}

/// A model whose nodes add an edge in every tick (`connect`), with a closed form: see the
/// file.
const GROW_MODEL: &str = concat!(env!("CARGO_MANIFEST_DIR"), "/tests/models/grow.wesl");

/// The index of an entry `connect` added to a list: an edge its source has no record for
/// (`NO_INDEX` in `src/domain/edge_target/`).
const NO_INDEX: u32 = u32::MAX;

/// Budgets that put an `8x8` network of [`GROW_MODEL`] with 2 edges per node into each tier, whole
/// or its three parts together: the whole in chunks of 16 nodes in the `ram` tier and of 8 in the
/// `file` tier, each of the parts together in chunks of 3 and 2. The `file` tier's RAM budget is
/// 900 bytes for the chunks and 64 × 56 = 3584 for what a barrier holds of a tick's edges to add
/// (`CONNECT_HOST_BYTES` in `src/domain/plan/`), which a run plans for whole.
const GROW_TIERS: [Tier; 3] = [
    Tier {
        name: "gpu",
        options: &[],
    },
    Tier {
        name: "ram",
        options: &["--gpu-budget", "1300"],
    },
    Tier {
        name: "file",
        options: &["--gpu-budget", "1300", "--ram-budget", "4484"],
    },
];

/// [`GROW_TIERS`] for the part `0/3` of that network (21 nodes) alone: chunks of 8 nodes in the
/// `ram` and `file` tiers, the `file` tier's RAM budget 900 bytes for the chunks and
/// 21 × 56 = 1176 for a tick's edges to add.
const GROW_PART_TIERS: [Tier; 3] = [
    Tier {
        name: "gpu",
        options: &[],
    },
    Tier {
        name: "ram",
        options: &["--gpu-budget", "1300"],
    },
    Tier {
        name: "file",
        options: &["--gpu-budget", "1300", "--ram-budget", "2076"],
    },
];

/// The beginning of the error of a run that the lists stopped (`run::outgrown`), up to its tick.
const OUTGREW_AT: &str =
    "the incoming lists (edgeTarget) grew past the room this run planned for them at tick ";

/// Runs `files` (one file, or the parts of a network together) with `options` from tick `from`
/// until they reach tick `to`, as a user does: a run that its lists stopped because they outgrew
/// the room it planned for them (`run::outgrown`) is run again for the ticks left, and the next
/// run plans for the lists as they are. Asserts that every run but the last failed that way, a
/// tick further each time, and that the last reached `to`; returns the outputs of every run.
fn run_to_tick(files: &[String], options: &[&str], from: u64, to: u64) -> Vec<Output> {
    let mut outputs: Vec<Output> = Vec::new();
    let mut now = from;
    while now < to {
        let ticks = (to - now).to_string();
        let run = [options, &["--ticks", &ticks]].concat();
        let output = spikke(&together(files, &run), &[]);
        if output.status.success() {
            assert_success_with(&output, &format!("now at tick {to}"));
            outputs.push(output);
            return outputs;
        }
        let stderr = text(&output.stderr);
        let Some((_, rest)) = stderr.split_once(OUTGREW_AT) else {
            panic!("a run from tick {now} failed:\n{stderr}");
        };
        let digits: String = rest.chars().take_while(char::is_ascii_digit).collect();
        let reached: u64 = digits
            .parse()
            .expect("the tick the lists stopped the run at");
        assert!(
            (now + 1..to).contains(&reached),
            "a run from tick {now} to {to} stopped at tick {reached}:\n{stderr}"
        );
        assert_success_with_or_failure(&output, &format!("now at tick {reached}"));
        now = reached;
        outputs.push(output);
    }
    outputs
}

/// Asserts that the stdout of a run, which may have failed, contains `expected`.
fn assert_success_with_or_failure(output: &Output, expected: &str) {
    let stdout = text(&output.stdout);
    assert!(
        stdout.contains(expected),
        "missing {expected:?} in:\n{stdout}\nstderr:\n{}",
        text(&output.stderr)
    );
}

/// The lists [`GROW_MODEL`] gives the records `records` (indices in the space) of an `8x8`
/// network with 2 edges per node after `ticks` ticks, when only the nodes `run` ran them (the
/// whole network, or a part run alone, whose connects to other parts are dropped): node
/// `(x, y)` starts with the two edges of `(x - 1, y)`, then gains in tick `t` an edge of the
/// node `(x - t - 1, y)`, coordinates modulo 8, which asked for it.
fn grow_lists(records: Range<u64>, run: &Range<u64>, ticks: u64) -> Vec<Vec<(u64, u32)>> {
    let at = |x: u64, back: u64, y: u64| y * 8 + (x + 8 - back % 8) % 8;
    let mut lists: Vec<Vec<(u64, u32)>> = Vec::new();
    for record in records {
        let (x, y) = (record % 8, record / 8);
        let before = at(x, 1, y);
        let mut list = vec![(before, 0), (before, 1)];
        for t in 0..ticks {
            let source = at(x, t + 1, y);
            if run.contains(&source) {
                list.push((source, NO_INDEX));
            }
        }
        lists.push(list);
    }
    lists
}

/// `lists` without the entries `connect` added: the edges their sources have records for.
fn without_connects(lists: &[Vec<(u64, u32)>]) -> Vec<Vec<(u64, u32)>> {
    lists
        .iter()
        .map(|list| {
            list.iter()
                .copied()
                .filter(|&(_, index)| index != NO_INDEX)
                .collect()
        })
        .collect()
}

/// Word `k` of the info of node `node` of a graph file.
fn info_word(file: &[u8], node: usize, k: usize) -> u32 {
    u32::from_le_bytes(
        file[HEADER + NODE_BYTES * node + 1 + 4 * k..][..4]
            .try_into()
            .expect("4"),
    )
}

/// Creates the `8x8` network `id` of [`GROW_MODEL`] with 2 edges per node in `dir`, whole, or as
/// the part `shard` of it; returns the path.
fn create_grow(dir: &Path, id: &str, shard: Option<&str>) -> String {
    let name = match shard {
        Some(shard) => format!("{id}.part{}.bin", &shard[..1]),
        None => format!("{id}.whole.bin"),
    };
    let out = path_str(&dir.join(name)).to_string();
    let mut create = vec!["8x8", "2", &out, "--model", GROW_MODEL, "--network", id];
    if let Some(shard) = shard {
        create.extend(["--shard", shard]);
    }
    assert_success_with(&spikke(&create, &[]), "done:");
    out
}

/// [`GROW_MODEL`] over an `8x8` network with 2 edges per node for 5 ticks, in every tier: every
/// node gains an edge in every tick, 64 entries of 16 bytes a tick, so the lists outgrow the
/// room a run plans for them (as much again as the section) and the run stops cleanly and is run
/// again. Word 0 of every node is `2 + 4`, the list it read in the last tick: the two edges
/// it was created with and the connects of ticks 0 to 3. Every list ends with length `2 + 5`, its
/// entries without the connects are the edges that lead to it, and the connects are those of
/// the closed form, in the order of their ticks. The files of the three tiers are the same.
#[test]
fn a_model_that_connects_grows_the_same_in_every_tier() {
    let dir = tempfile::tempdir().expect("tempdir");
    let created = create_grow(dir.path(), "6a", None);
    let mut files: Vec<Vec<u8>> = Vec::new();
    for tier in &GROW_TIERS {
        let case = tier.name;
        let file = copies(std::slice::from_ref(&created), case);
        let outputs = run_to_tick(&file, &tier.args(&["--model", GROW_MODEL]), 0, 5);
        for output in &outputs {
            tier.assert_in(output);
        }
        assert!(
            outputs.len() > 1,
            "{case}: the lists never outgrew their room, so a run again isn't tested"
        );
        let bytes = fs::read(&file[0]).expect("read");
        assert_eq!(
            bytes[12..16],
            [0, 0, 0, 0],
            "{case}: status must be complete"
        );
        let lists = lists_of(&bytes);
        assert_eq!(lists, grow_lists(0..64, &(0..64), 5), "{case}: the lists");
        assert!(
            by_source(&without_connects(&lists)) == inverted_edges(&[&bytes]),
            "{case}: the lists without the connects aren't the edges by destination"
        );
        assert_eq!(holes_of(&bytes, case), 0, "{case}: no edge moved");
        assert_eq!(
            targets_len(&bytes),
            8 + 8 * 64 + (2 + 5) * 64 * 16,
            "{case}: an entry appended for each connect"
        );
        for node in 0..64 {
            assert_eq!(info_word(&bytes, node, 0), 2 + 4, "{case}: node {node}");
        }
        files.push(bytes);
    }
    assert!(files[1] == files[0], "the ram tier differs");
    assert!(files[2] == files[0], "the file tier differs");
}

/// The three parts of an `8x8` network of [`GROW_MODEL`] (21, 21 and 22 nodes: rows of 8 cut
/// across, so some connects lead into another part) run together for 5 ticks have the lists of
/// the whole network run for 5 ticks, and the same digest, in every tier.
#[test]
fn shards_that_connect_give_the_lists_of_the_whole_network() {
    let dir = tempfile::tempdir().expect("tempdir");
    let whole = create_grow(dir.path(), "6b", None);
    let parts: Vec<String> = ["0/3", "1/3", "2/3"]
        .iter()
        .map(|shard| create_grow(dir.path(), "6b", Some(shard)))
        .collect();
    for tier in &GROW_TIERS {
        let case = tier.name;
        let one = copies(std::slice::from_ref(&whole), case);
        for output in run_to_tick(&one, &tier.args(&["--model", GROW_MODEL]), 0, 5) {
            tier.assert_in(&output);
        }
        let three = copies(&parts, case);
        for output in run_to_tick(&three, &tier.args(&["--model", GROW_MODEL]), 0, 5) {
            tier.assert_in_parts(&output, 3);
        }
        let mut joined: Vec<Vec<(u64, u32)>> = Vec::new();
        for part in &three {
            let bytes = fs::read(part).expect("read");
            assert_eq!(holes_of(&bytes, part), 0, "{case}: no edge moved");
            joined.extend(lists_of(&bytes));
        }
        let lists = lists_of(&fs::read(&one[0]).expect("read"));
        assert_eq!(
            lists,
            grow_lists(0..64, &(0..64), 5),
            "{case}: the whole's lists"
        );
        assert_eq!(joined, lists, "{case}: the parts' lists aren't the whole's");
        assert_eq!(digest_of(&three), digest_of(&one), "{case}: digests");
    }
}

/// A Ctrl-C in tick 3 of a run of [`GROW_MODEL`] ends it at the end of that tick, in every tier
/// (in the `file` tier, half-way through the tick's chunks): the file, written as it was with the
/// tick's connects, is complete, opens, holds the lists of 4 ticks with the header's length and
/// the file's in agreement, and has the digest of a run of the 4 ticks it reports. The file is
/// first run to tick 3 (that run's last tick outgrows the room, which ends no run), so the run
/// stopped is a run's first tick, before its lists outgrow their room.
#[test]
fn ctrl_c_between_ticks_leaves_a_file_that_connects_whole() {
    let dir = tempfile::tempdir().expect("tempdir");
    let created = create_grow(dir.path(), "6c", None);
    let at_three = copies(std::slice::from_ref(&created), "three");
    let output = spikke(
        &together(&at_three, &["--model", GROW_MODEL, "--ticks", "3"]),
        &[],
    );
    assert_success_with(&output, "now at tick 3");
    GROW_TIERS[0].assert_in(&output);
    // The gpu tier counts its one chunk once a tick, the ram tier each of its 4 chunks once when
    // processed and the file tier each of its 8 once: step 1 is in the run's first tick.
    for tier in &GROW_TIERS {
        let case = tier.name;
        let stopped = copies(&at_three, &format!("stopped.{case}"));
        let run = tier.args(&together(
            &stopped,
            &["--model", GROW_MODEL, "--ticks", "2"],
        ));
        let output = spikke(&run, &[("SPIKKE_TEST_INTERRUPT_AFTER_CHUNKS", "1")]);
        tier.assert_in(&output);
        assert_success_with(&output, "stopped by Ctrl-C after 1 of 2 ticks");
        assert_success_with(&output, "now at tick 4,");
        let bytes = fs::read(&stopped[0]).expect("read");
        assert_eq!(
            bytes[12..16],
            [0, 0, 0, 0],
            "{case}: status must be complete"
        );
        assert_eq!(bytes[80..88], 4u64.to_le_bytes(), "{case}: tick count");
        assert_eq!(
            targets_len(&bytes),
            8 + 8 * 64 + (2 + 4) * 64 * 16,
            "{case}: the section's length in the header"
        );
        assert_eq!(
            sections_end(&bytes),
            HEADER + 64 * (NODE_BYTES + 2 * 10 + 4),
            "{case}: the file's length"
        );
        assert_eq!(
            lists_of(&bytes),
            grow_lists(0..64, &(0..64), 4),
            "{case}: the lists"
        );
        assert_eq!(holes_of(&bytes, case), 0, "{case}: no edge moved");
        let reference = copies(&at_three, &format!("reference.{case}"));
        let run = tier.args(&together(
            &reference,
            &["--model", GROW_MODEL, "--ticks", "1"],
        ));
        let output = spikke(&run, &[]);
        assert_success_with(&output, "now at tick 4");
        tier.assert_in(&output);
        assert_eq!(
            digest_of(&stopped),
            digest_of(&reference),
            "{case}: digests"
        );
        assert!(
            bytes == fs::read(&reference[0]).expect("read"),
            "{case}: the file isn't that of a run of 4 ticks"
        );
    }
}

/// Part 0 of 3 of an `8x8` network of [`GROW_MODEL`] (nodes 0 to 20) run alone for 5 ticks,
/// in every tier: the connects its nodes ask for into the other parts are dropped, as a part
/// run alone drops its edits of their edges, and the others' nodes ask for none; its own go
/// to its lists. Every list and word 0 of every node are those of the closed form for the
/// nodes of the part alone, and the three tiers give the same bytes.
#[test]
fn a_shard_run_alone_drops_connects_to_other_shards() {
    let dir = tempfile::tempdir().expect("tempdir");
    let part = create_grow(dir.path(), "6d", Some("0/3"));
    let mut files: Vec<Vec<u8>> = Vec::new();
    let run = 0..21u64;
    for tier in &GROW_PART_TIERS {
        let case = tier.name;
        let alone = copies(std::slice::from_ref(&part), case);
        for output in run_to_tick(&alone, &tier.args(&["--model", GROW_MODEL]), 0, 5) {
            tier.assert_in(&output);
            assert!(
                text(&output.stderr)
                    .contains("runs alone: what it sends to the other parts is lost"),
                "{case}: no warning in:\n{}",
                text(&output.stderr)
            );
        }
        let bytes = fs::read(&alone[0]).expect("read");
        let lists = lists_of(&bytes);
        assert_eq!(lists, grow_lists(0..21, &run, 5), "{case}: the lists");
        // Node 20, (4, 2), gains the connects of nodes 19 to 16 (ticks 0 to 3), and not the
        // one of node 23 (tick 4), of part 1; node 16, (0, 2), only those of nodes 20 and
        // 19 (ticks 3 and 4). What node 20 asked for in tick 0, an edge to node 21, is
        // dropped.
        assert_eq!(lists[20].len(), 2 + 4, "{case}: the list of node 20");
        assert_eq!(
            lists[16][2..],
            [(20, NO_INDEX), (19, NO_INDEX)],
            "{case}: node 16"
        );
        let read = grow_lists(0..21, &run, 4);
        for (node, list) in read.iter().enumerate() {
            assert_eq!(
                info_word(&bytes, node, 0) as usize,
                list.len(),
                "{case}: node {node}"
            );
        }
        files.push(bytes);
    }
    assert!(files[1] == files[0], "the ram tier differs");
    assert!(files[2] == files[0], "the file tier differs");
}

/// The budgets of [`EDIT_SHARD_TIERS`] for the replicas of a [`TestRun`] of a [`NUDGE_MOVE_MODEL`]
/// network: the `file` tier's RAM budget has room for a tick's edits on top, which the file tier
/// holds whole.
const MOVE_SHARD_TIERS: [Tier; 3] = EDIT_SHARD_TIERS;

/// The tiers for the replicas of a [`TestRun`] of a [`GROW_MODEL`] network: those of
/// [`SHARD_TIERS`], with room in the `file` tier's RAM budget for a tick's edges to add on top
/// (334 nodes ask for one of 56 bytes each: `CONNECT_HOST_BYTES` in `src/domain/plan/`), which
/// the file tier holds whole, and less than the records, the inboxes and those.
const GROW_SHARD_TIERS: [Tier; 3] = [
    Tier {
        name: "gpu",
        options: &[],
    },
    Tier {
        name: "ram",
        options: &RAM_TIER,
    },
    Tier {
        name: "file",
        options: &["--gpu-budget", "6060", "--ram-budget", "36K"],
    },
];

/// Replicas of networks whose lists change in their ticks agree on them, and share them: of
/// [`NUDGE_MOVE_MODEL`], whose nodes move edges of other shards in tick 0 (the changes of
/// destination go to every shard in the batches), for 6 ticks, and of [`GROW_MODEL`], whose
/// nodes add an edge to a node of the space in every tick (each goes to the shard of its
/// target), for 3 ticks, in which each shard's lists stay inside the room a run plans for them.
/// Shard 0 has two replicas and needs both (its `quorum: 2`), so a tick is committed only when
/// they voted for the same lists. Every replica of the run is in the same tier, in each tier of
/// [`MOVE_SHARD_TIERS`] and [`GROW_SHARD_TIERS`] in turn; the files, lists too, are those of the
/// whole network.
#[test]
fn replicas_of_a_model_that_moves_and_connects_agree() {
    let dir = tempfile::tempdir().expect("tempdir");
    let cases = [
        (NUDGE_MOVE_MODEL, "f3", 6u64, &MOVE_SHARD_TIERS),
        (GROW_MODEL, "f4", 3, &GROW_SHARD_TIERS),
    ];
    for (model, id, ticks, tiers) in cases {
        for tier in tiers {
            let run = TestRun::new_in(
                dir.path(),
                tier,
                model,
                id,
                [2, 1, 1],
                "shards: [{quorum: 2}, {}, {}]",
            );
            let count = ticks.to_string();
            let children =
                ["0a", "0b", "1a", "2a"].map(|name| run.start_in(tier, name, &count, &[], &[]));
            for output in finish(children.into()) {
                assert_success_with(&output, &format!("now at tick {ticks}"));
                tier.assert_in(&output);
            }
            run.run_whole(ticks);
            run.assert_moved_equal_to_whole(ticks);
        }
    }
}

/// Shard 0 has three replicas and a quorum of 2, every replica of the run in the same tier, in
/// each tier in turn: `0c` flips one bit of the source of an entry of its lists at the start of
/// tick 2, after it took the digest words of the lists its vote for tick 2 names
/// (`SPIKKE_TEST_REPLICA_TARGET_FAULT_AT_TICK`), and the others, slowed down, outvote it in tick
/// 3, whose vote names those lists. `0c` is told, and takes the committed lists whole with the
/// result, but none of its records, which are the committed ones (the built-in model reads no
/// list): less comes over the link than the result holds. The files, lists too, are those of the
/// whole network after 6 ticks. The lists are in RAM in every tier, so the hook works in `file`
/// too.
#[test]
fn a_replica_with_a_fault_in_its_lists_takes_the_committed_ones() {
    let dir = tempfile::tempdir().expect("tempdir");
    for tier in SHARD_TIERS {
        let run = TestRun::new_in(
            dir.path(),
            tier,
            "built-in",
            "f5",
            [3, 1, 1],
            "shards: [{quorum: 2}, {}, {}]",
        );
        let fault = [("SPIKKE_TEST_REPLICA_TARGET_FAULT_AT_TICK", "2")];
        let slow = [("SPIKKE_TEST_REPLICA_DELAY_MS", "300")];
        let children = vec![
            run.start_in(tier, "0a", "6", &[], &slow),
            run.start_in(tier, "0b", "6", &[], &slow),
            run.start_in(tier, "0c", "6", &[], &fault),
            run.start_in(tier, "1a", "6", &[], &[]),
            run.start_in(tier, "2a", "6", &[], &[]),
        ];
        let outputs = finish(children);
        for output in &outputs {
            assert_success_with(output, "now at tick 6");
            tier.assert_in(output);
        }
        let label = &run.label;
        let faulty = &outputs[2];
        let stderr = text(&faulty.stderr);
        assert!(
            stderr.contains("result of tick 3 is not the committed one"),
            "{label}: the replica with the fault wasn't told:\n{stderr}"
        );
        assert!(
            !stderr.contains("result of tick 2 is not the committed one"),
            "{label}: the vote for tick 2 named the lists as they were before the fault:\n{stderr}"
        );
        let stdout = text(&faulty.stdout);
        let taken = assert_size_of_taken_results(&stdout, &run.replica("0c").file);
        assert_eq!(taken, 1, "{label}: one result taken:\n{stdout}");
        let sizes = stdout
            .split("result(s) taken from other replicas (")
            .nth(1)
            .and_then(|rest| rest.split(" over the link)").next())
            .unwrap_or_else(|| panic!("{label}: no bytes of taken results in:\n{stdout}"));
        let (came, whole) = sizes.split_once(" of their ").expect("two sizes");
        let (came, whole) = (printed_bytes(came).0, printed_bytes(whole).0);
        // The lists and the digest words came; the records and inboxes, 19 KB, didn't.
        let lists = targets_len(&fs::read(&run.replica("0c").file).expect("read")) as f64;
        assert!(
            came >= lists && came < whole - 10_000.0,
            "{label}: {came} bytes came of a result of {whole} with {lists} bytes of lists"
        );
        run.run_whole(6);
        run.assert_equal_to_whole(6, 1);
    }
}

/// [`a_replica_that_was_away_computes_the_ticks_it_missed_from_the_log`] with a
/// [`NUDGE_MOVE_MODEL`] network, whose nodes move edges of other shards in tick 0, into the
/// lists of shard 0 too: `0b` computes the ticks it missed from the log, tick 0 among them, and
/// its lists follow the changes of destination the logged batches of the other shards carry. It
/// says it computes the ticks from tick 0 from the log, so the lists of that tick are its own,
/// and at least the 5 ticks the others had completed when it started come from the log (one
/// that falls behind again later may take a result). Every replica of the run is in the same
/// tier, in each tier of [`MOVE_SHARD_TIERS`] in turn; the files, lists too, are those of the
/// whole network after 30 ticks.
#[test]
fn a_replica_that_was_away_rebuilds_the_lists_from_the_log() {
    let dir = tempfile::tempdir().expect("tempdir");
    let settings = "log: 1000\ncheckpoint: 5";
    for tier in &MOVE_SHARD_TIERS {
        let run = TestRun::new_in(
            dir.path(),
            tier,
            NUDGE_MOVE_MODEL,
            "f6",
            [2, 1, 1],
            settings,
        );
        let label = &run.label;
        let slow = [
            ("SPIKKE_TEST_REPLICA_DELAY_MS", "100"),
            ("SPIKKE_TEST_START_GRACE_MS", "0"),
        ];
        let mut children: Vec<Spawned> = ["0a", "1a", "2a"]
            .iter()
            .map(|name| run.start_in(tier, name, "30", &[], &slow))
            .collect();
        let first = &run.replica("0a").file;
        let started = std::time::Instant::now();
        while tick_of(first) < 5 {
            assert!(
                started.elapsed().as_secs() < 60,
                "{label}: no checkpoint was written"
            );
            std::thread::sleep(std::time::Duration::from_millis(20));
        }
        // 0a's lists at the checkpoint are no longer those 0b starts with.
        let late = fs::read(&run.replica("0b").file).expect("read");
        let ahead = fs::read(first).expect("read");
        assert_ne!(
            lists_of(&late),
            lists_of(&ahead),
            "{label}: tick 0 moved no edge of shard 0's lists"
        );
        children.push(run.start_in(tier, "0b", "30", &[], &[]));
        let outputs = finish(children);
        for output in &outputs {
            assert_success_with(output, "now at tick 30");
            tier.assert_in(output);
        }
        let late = text(&outputs[3].stdout);
        let replayed: u64 = late
            .split(" tick(s) computed from the log")
            .next()
            .and_then(|before| before.rsplit(' ').next())
            .and_then(|count| count.parse().ok())
            .unwrap_or_else(|| panic!("{label}: no count of ticks from the log in:\n{late}"));
        // It computed tick 0 from the log, not from a result taken (a replica that falls behind
        // again later may take one), and at least the 5 ticks the others had completed when it
        // started.
        let warnings = text(&outputs[3].stderr);
        assert!(
            warnings.contains("behind the others: computing the ticks from 0 from the log"),
            "{label}: 0b didn't compute tick 0 from the log:\n{late}\n{warnings}"
        );
        assert!(
            replayed >= 5,
            "{label}: only {replayed} tick(s) came from the log"
        );
        run.run_whole(30);
        run.assert_moved_equal_to_whole(30);
    }
}

/// A [`NUDGE_MOVE_MODEL`] network, whose nodes move edges of other shards in tick 0: `0a`,
/// `1a` and `2a` run 30 ticks, and everything after the header of `0b`'s file is lost, its lists
/// too. `spikke sync` says the lists are damaged and takes them whole with a committed result,
/// checked against the vote, and makes them follow the changes of destination of that tick's
/// batches: the synced file holds the whole network's lists of shard 0 at that tick, and its
/// records. `0b` then joins the run under way and ends with the others. Every replica of the run
/// is in the same tier, in each tier of [`MOVE_SHARD_TIERS`] in turn; the files, lists too, are
/// those of the whole network after 30 ticks. The replicas write a checkpoint every tick, and
/// `sync` starts once one has (the run has committed a tick to take); no replica, nor `sync`,
/// gives up on the others for two minutes, so a slow start of the GPU doesn't end the run.
#[test]
fn sync_brings_the_lists_with_the_rest() {
    let dir = tempfile::tempdir().expect("tempdir");
    for tier in &MOVE_SHARD_TIERS {
        let id = id_in("f7", tier);
        let run = TestRun::new_in(
            dir.path(),
            tier,
            NUDGE_MOVE_MODEL,
            "f7",
            [2, 1, 1],
            "checkpoint: 1",
        );
        let label = &run.label;
        let late = run.replica("0b");
        // A replica of a slow start may wait long for the others: none gives up on them.
        let patient = ("SPIKKE_TEST_GIVE_UP_MS", "120000");
        let slow = [
            ("SPIKKE_TEST_REPLICA_DELAY_MS", "100"),
            ("SPIKKE_TEST_START_GRACE_MS", "0"),
            patient,
        ];
        let mut children: Vec<Spawned> = ["0a", "1a", "2a"]
            .iter()
            .map(|name| run.start_in(tier, name, "30", &[], &slow))
            .collect();
        // `sync` takes a committed result: it starts once the run has committed a tick.
        let first = &run.replica("1a").file;
        let started = std::time::Instant::now();
        while tick_of(first) < 1 {
            if started.elapsed().as_secs() > 60 {
                let outputs: Vec<String> = finish_now(children)
                    .iter()
                    .map(|output| format!("{}\n{}", text(&output.stdout), text(&output.stderr)))
                    .collect();
                panic!(
                    "{label}: no checkpoint was written:\n{}",
                    outputs.join("\n----\n")
                );
            }
            std::thread::sleep(std::time::Duration::from_millis(20));
        }
        let mut broken = fs::read(&late.file).expect("read");
        broken[12..16].copy_from_slice(&1u32.to_le_bytes());
        let end = broken.len();
        broken[HEADER..end].fill(0xEE);
        fs::write(&late.file, &broken).expect("write");
        let sync = ["sync", &run.network[..], "--replica", &late.name];
        let synced = spikke(&sync, &[patient]);
        assert_success_with(&synced, "as 1 replica(s) of its shard voted");
        assert_success_with(&synced, "its edgeTarget section is damaged");
        assert_success_with(&synced, "they are taken whole");
        let at = tick_of(&late.file);
        assert!((1..30).contains(&at), "{label}: synced at tick {at}");
        let synced = fs::read(&late.file).expect("read");
        assert_eq!(synced[12..16], [0; 4], "{label}: status");
        // Shard 0 of the whole network at that tick: its records and its lists.
        let whole_at = path_str(&dir.path().join(format!("{id}.at.bin"))).to_string();
        fs::copy(&run.whole, &whole_at).expect("copy the whole network");
        let ticks = at.to_string();
        let to_tick = [
            &whole_at[..],
            "--model",
            NUDGE_MOVE_MODEL,
            "--ticks",
            &ticks,
        ];
        assert_success_with(&spikke(&to_tick, &[]), "done:");
        let whole = fs::read(&whole_at).expect("read");
        let shard_nodes = 333;
        assert_eq!(
            lists_of(&synced),
            lists_of(&whole)[..shard_nodes],
            "{label}: the synced shard's lists"
        );
        holes_of(&synced, label);
        let edges = HEADER + shard_nodes * NODE_BYTES;
        let whole_edges = HEADER + SPACE_NODES * NODE_BYTES;
        assert!(
            synced[HEADER..edges] == whole[HEADER..][..shard_nodes * NODE_BYTES]
                && synced[edges..][..shard_nodes * 3 * EDGE_BYTES]
                    == whole[whole_edges..][..shard_nodes * 3 * EDGE_BYTES],
            "{label}: the synced shard's records aren't the whole network's at tick {at}"
        );
        children.push(run.start_in(tier, "0b", "30", &[], &slow));
        let outputs = finish(children);
        for output in &outputs {
            assert_success_with(output, "now at tick 30");
            tier.assert_in(output);
        }
        assert_success_with(
            &outputs[3],
            "joining a run that is under way, until tick 30",
        );
        run.run_whole(30);
        run.assert_moved_equal_to_whole(30);
    }
}

/// Replicas of a [`DRIFT_MODEL`] network, whose edges all move in every tick, so every file's
/// lists compact at every even tick (see [`a_model_that_keeps_moving_runs_without_stopping`]),
/// compact them the same way, at the same ticks, to the same bytes, on every path that makes a
/// barrier: live; after taking a result; and computing missed ticks from the log. Shard 0 has
/// three replicas and a quorum of 2: `0c` flips one bit of the source of an entry of its lists at
/// the start of tick 2 (`SPIKKE_TEST_REPLICA_TARGET_FAULT_AT_TICK`), is outvoted in tick 3 and
/// takes the committed lists whole, then applies the barriers that follow, compactions among
/// them, to them. Shard 1 has two replicas: `1b` starts once the others are past tick 4 and
/// computes the ticks it missed from the log, compacting ticks among them. After 14 ticks every
/// file is the whole network's, lists too, with its digest; it has no hole, as after every even
/// tick; and the files of the replicas of a shard are the same byte for byte. Every replica of the
/// run is in the same tier, in each tier in turn.
#[test]
fn replicas_compact_the_lists_the_same_way() {
    let dir = tempfile::tempdir().expect("tempdir");
    for tier in SHARD_TIERS {
        let run = TestRun::new_in(
            dir.path(),
            tier,
            DRIFT_MODEL,
            "f9",
            [3, 2, 1],
            "shards: [{quorum: 2}, {}, {}]\nlog: 1000\ncheckpoint: 1",
        );
        let label = &run.label;
        let fault = [("SPIKKE_TEST_REPLICA_TARGET_FAULT_AT_TICK", "2")];
        let slow = [("SPIKKE_TEST_REPLICA_DELAY_MS", "300")];
        let mut children = vec![
            run.start_in(tier, "0a", "14", &[], &slow),
            run.start_in(tier, "0b", "14", &[], &slow),
            run.start_in(tier, "0c", "14", &[], &fault),
            run.start_in(tier, "1a", "14", &[], &slow),
            run.start_in(tier, "2a", "14", &[], &slow),
        ];
        let first = &run.replica("1a").file;
        let started = std::time::Instant::now();
        while tick_of(first) < 5 {
            if started.elapsed().as_secs() > 60 {
                for child in &mut children {
                    let _ = child.kill();
                }
                let outputs: Vec<String> = finish(children)
                    .iter()
                    .map(|output| format!("{}\n{}", text(&output.stdout), text(&output.stderr)))
                    .collect();
                panic!(
                    "{label}: no checkpoint was written:\n{}",
                    outputs.join("\n----\n")
                );
            }
            std::thread::sleep(std::time::Duration::from_millis(20));
        }
        children.push(run.start_in(tier, "1b", "14", &[], &[]));
        let outputs = finish(children);
        for output in &outputs {
            assert_success_with(output, "now at tick 14");
            tier.assert_in(output);
        }
        let stderr = text(&outputs[2].stderr);
        assert!(
            stderr.contains("result of tick 3 is not the committed one"),
            "{label}: the replica with the fault wasn't told:\n{stderr}"
        );
        let faulty = text(&outputs[2].stdout);
        assert!(
            !faulty.contains(" 0 result(s) taken"),
            "{label}: 0c took no result:\n{faulty}"
        );
        let late = text(&outputs[5].stdout);
        assert_success_with(
            &outputs[5],
            "joining a run that is under way, until tick 14",
        );
        let replayed: u64 = late
            .split(" tick(s) computed from the log")
            .next()
            .and_then(|before| before.rsplit(' ').next())
            .and_then(|count| count.parse().ok())
            .unwrap_or_else(|| panic!("{label}: no count of ticks from the log in:\n{late}"));
        assert!(
            replayed >= 2,
            "{label}: only {replayed} tick(s) came from the log:\n{late}"
        );
        run.run_whole(14);
        run.assert_moved_equal_to_whole(14);
        let whole = digest_of(std::slice::from_ref(&run.whole));
        for letter in ["a", "b", "c"] {
            assert_eq!(
                digest_of(&run.files_of(letter)),
                whole,
                "{label}: digest of replicas '{letter}'"
            );
        }
        for names in [&["0a", "0b", "0c"][..], &["1a", "1b"], &["2a"]] {
            let first = fs::read(&run.replica(names[0]).file).expect("read");
            assert_eq!(holes_of(&first, label), 0, "{label}: holes of {}", names[0]);
            for name in &names[1..] {
                assert!(
                    fs::read(&run.replica(name).file).expect("read") == first,
                    "{label}: {name}'s file isn't {}'s",
                    names[0]
                );
            }
        }
    }
}

/// Replicas whose lists outgrow the room their runs planned for them: [`GROW_MODEL`] adds an edge
/// to every node in every tick, so each shard's lists grow by an 18-byte entry for each of its
/// nodes a tick, and outgrow the room (as much again as the section) in the fourth, at the same
/// tick for every shard, as every replica started from a file of the same tick (none starts
/// before all are up). So the replicas stop every replica there, as a Ctrl-C does, before any
/// starts tick 4: the run stops at tick 4, and resumes when they are run again. Each says it
/// stopped for the lists of a shard and fails with the error of a run the lists stopped, and its file is whole and complete at tick 4:
/// the whole network's, lists too, and its digest. Run again with a log, `0a`, `1a` and `2a` plan
/// for the lists as they are and go on to tick 7, and `0b`, started once they are past tick 4,
/// catches up from the log and ends with them; the files and the digest are the whole network's
/// at tick 7. Every replica of the run is in the same tier, in each tier of [`GROW_SHARD_TIERS`]
/// in turn.
#[test]
fn replicas_whose_lists_outgrow_their_room_stop_and_resume() {
    const OUTGROWN: &str = "the incoming lists (edgeTarget) grew past the room this run \
                            planned for them at tick 4: run again to go on; the next run plans \
                            for the lists as they are";
    let dir = tempfile::tempdir().expect("tempdir");
    for tier in &GROW_SHARD_TIERS {
        let run = TestRun::new_in(
            dir.path(),
            tier,
            GROW_MODEL,
            "f8",
            [2, 1, 1],
            "log: 1000\ncheckpoint: 1",
        );
        let label = &run.label;
        // Every replica takes part from tick 0, however long its GPU takes to start: a replica
        // that came up after the others stopped would wait for them for good.
        let together = [("SPIKKE_TEST_START_GRACE_MS", "60000")];
        let children =
            ["0a", "0b", "1a", "2a"].map(|name| run.start_in(tier, name, "7", &[], &together));
        for output in finish(children.into()) {
            tier.assert_in(&output);
            assert_failure_with(&output, OUTGROWN);
            assert_success_with_or_failure(
                &output,
                "now at tick 4 (stopped for the lists of shard ",
            );
            assert_success_with_or_failure(&output, "), 4 tick(s) from tick 0");
        }
        let whole = &run.whole;
        run_to_tick(std::slice::from_ref(whole), &["--model", GROW_MODEL], 0, 4);
        run.assert_moved_equal_to_whole(4);
        let at_four = digest_of(std::slice::from_ref(whole));
        for letter in ["a", "b"] {
            assert_eq!(
                digest_of(&run.files_of(letter)),
                at_four,
                "{label}: digest of replicas '{letter}' at tick 4"
            );
        }

        // Run again: the room is that of the lists as they are, enough for 7 more ticks.
        let slow = [
            ("SPIKKE_TEST_REPLICA_DELAY_MS", "300"),
            ("SPIKKE_TEST_START_GRACE_MS", "0"),
        ];
        let mut children: Vec<Spawned> = ["0a", "1a", "2a"]
            .iter()
            .map(|name| run.start_in(tier, name, "3", &[], &slow))
            .collect();
        let first = &run.replica("0a").file;
        let started = std::time::Instant::now();
        while tick_of(first) < 5 {
            if started.elapsed().as_secs() > 60 {
                for child in &mut children {
                    let _ = child.kill();
                }
                let outputs: Vec<String> = finish(children)
                    .iter()
                    .map(|output| format!("{}\n{}", text(&output.stdout), text(&output.stderr)))
                    .collect();
                panic!(
                    "{label}: no checkpoint was written:\n{}",
                    outputs.join("\n----\n")
                );
            }
            std::thread::sleep(std::time::Duration::from_millis(20));
        }
        children.push(run.start_in(tier, "0b", "3", &[], &[]));
        let outputs = finish(children);
        for output in &outputs {
            assert_success_with(output, "now at tick 7");
            tier.assert_in(output);
        }
        assert_success_with(&outputs[3], "joining a run that is under way, until tick 7");
        let late = text(&outputs[3].stdout);
        let count = |label: &str| -> u64 {
            let before = late
                .split(label)
                .next()
                .and_then(|head| head.rsplit(' ').next())
                .and_then(|number| number.parse().ok());
            before.unwrap_or_else(|| panic!("no count before {label:?} in:\n{late}"))
        };
        assert!(
            count(" tick(s) computed from the log") > 0,
            "{label}: 0b computed no tick it missed from the log:\n{late}"
        );
        run_to_tick(std::slice::from_ref(whole), &["--model", GROW_MODEL], 4, 7);
        run.assert_moved_equal_to_whole(7);
        let at_seven = digest_of(std::slice::from_ref(whole));
        for letter in ["a", "b"] {
            assert_eq!(
                digest_of(&run.files_of(letter)),
                at_seven,
                "{label}: digest of replicas '{letter}' at tick 7"
            );
        }
    }
}

/// A model whose nodes add edges that all lead into shard 0 of three of a `SPACE` network,
/// with a closed form: see the file.
const FUNNEL_MODEL: &str = concat!(env!("CARGO_MANIFEST_DIR"), "/tests/models/funnel.wesl");

/// The tick a run's `done:` line says its file is at, of a run that may have failed.
fn now_at_tick(output: &Output) -> u64 {
    let stdout = text(&output.stdout);
    stdout
        .split("now at tick ")
        .nth(1)
        .map(|rest| {
            rest.chars()
                .take_while(char::is_ascii_digit)
                .collect::<String>()
        })
        .and_then(|digits| digits.parse().ok())
        .unwrap_or_else(|| panic!("no tick in:\n{stdout}\nstderr:\n{}", text(&output.stderr)))
}

/// Replicas of a [`FUNNEL_MODEL`] network, whose added edges all lead into shard 0: only that
/// shard's lists grow (by 501 entries of 18 bytes a tick), so its replicas outgrow the room their
/// runs planned for them (as much again as the section, or a chunk's view) at the barrier of
/// tick 2, and those of shards 1 and 2 never do. Its replicas stop every replica (a common stop,
/// as a Ctrl-C makes one), at the tick the furthest replica is in: every replica stops at the
/// same tick, 3, or 4 when another shard had started tick 3, which shard 0 then computes with
/// lists past its room in a view buffer grown for them (what happens in every tier on the
/// machine these tests were written on). Shard 0's
/// replicas fail with the error of a run the lists stopped, the others with one that names shard
/// 0 and the tick everyone stopped at. Every file is whole and complete at that tick: the whole
/// network's, lists too, with its digest. Run again for the ticks left, every replica reaches tick
/// 8, and the files and the digest are the whole network's at tick 8. Shard 0 has two replicas;
/// none starts before all are up. Every replica of the run is in the same tier, in each tier of
/// [`GROW_SHARD_TIERS`] in turn.
#[test]
fn replicas_stop_together_when_one_shards_lists_outgrow_their_room() {
    let dir = tempfile::tempdir().expect("tempdir");
    let names = ["0a", "0b", "1a", "2a"];
    for tier in &GROW_SHARD_TIERS {
        let run = TestRun::new_in(dir.path(), tier, FUNNEL_MODEL, "fa", [2, 1, 1], "");
        let label = &run.label;
        let together = [("SPIKKE_TEST_START_GRACE_MS", "60000")];
        let children = names.map(|name| run.start_in(tier, name, "8", &[], &together));
        let outputs = finish(children.into());
        // Shard 0's lists outgrow their room at the barrier of tick 2 in every tier; the stop
        // is at tick 3, or at 4 when a replica of another shard had started tick 3.
        let at = now_at_tick(&outputs[0]);
        assert!((3..=4).contains(&at), "{label}: stopped at tick {at}");
        let elsewhere = format!(
            "the incoming lists (edgeTarget) of shard 0 grew past the room its run planned for \
             them: every replica stopped at tick {at}; run again to go on"
        );
        for (output, name) in outputs.iter().zip(names) {
            tier.assert_in(output);
            assert_eq!(now_at_tick(output), at, "{label}: {name} stopped elsewhere");
            if name.starts_with('0') {
                assert_failure_with(output, &format!("{OUTGREW_AT}3: run again to go on"));
            } else {
                assert_failure_with(output, &elsewhere);
            }
        }
        let whole = &run.whole;
        run_to_tick(
            std::slice::from_ref(whole),
            &["--model", FUNNEL_MODEL],
            0,
            at,
        );
        run.assert_moved_equal_to_whole(at);
        let at_stop = digest_of(std::slice::from_ref(whole));
        for letter in ["a", "b"] {
            assert_eq!(
                digest_of(&run.files_of(letter)),
                at_stop,
                "{label}: digest of replicas '{letter}' at tick {at}"
            );
        }

        let ticks = (8 - at).to_string();
        let children = names.map(|name| run.start_in(tier, name, &ticks, &[], &together));
        for output in finish(children.into()) {
            assert_success_with(&output, "now at tick 8");
            tier.assert_in(&output);
        }
        run_to_tick(
            std::slice::from_ref(whole),
            &["--model", FUNNEL_MODEL],
            at,
            8,
        );
        run.assert_moved_equal_to_whole(8);
        let at_eight = digest_of(std::slice::from_ref(whole));
        for letter in ["a", "b"] {
            assert_eq!(
                digest_of(&run.files_of(letter)),
                at_eight,
                "{label}: digest of replicas '{letter}' at tick 8"
            );
        }
    }
}

/// A network file of `SPACE` with 3 edges per node in three shards, of `model`, and `more`
/// keys after those, written as `net.yaml` in `dir`.
fn one_process_network(dir: &Path, model: &str, more: &str) -> std::path::PathBuf {
    let network = dir.join("net.yaml");
    let text = format!("space: {SPACE}\nedges: 3\nshards: 3\nmodel: {model}\n{more}");
    fs::write(&network, text).expect("write the network file");
    network
}

/// A running network's output up to its socket line, read from `run`'s stdout: its address and
/// the lines before it. The rest of the output is read on, so the run never waits for it.
fn socket_of(run: &mut Spawned, tier: &Tier, parts: usize) -> String {
    use std::io::{BufRead, BufReader};

    let stdout = run.stdout.take().expect("stdout is piped");
    let mut lines = BufReader::new(stdout).lines().map_while(Result::ok);
    let mut seen: Vec<String> = Vec::new();
    let mut address = None;
    while address.is_none()
        || seen
            .iter()
            .filter(|line| line.starts_with("tier: "))
            .count()
            < parts
    {
        let line = lines
            .next()
            .unwrap_or_else(|| panic!("the run ended:\n{}", seen.join("\n")));
        if let Some(rest) = line.strip_prefix("socket: ws://") {
            address = rest.split_whitespace().next().map(str::to_string);
        }
        seen.push(line);
    }
    let tiers = seen
        .iter()
        .filter(|line| line.starts_with("tier: "))
        .count();
    let in_tier = seen
        .iter()
        .filter(|line| line.starts_with(&format!("tier: {} ", tier.name)))
        .count();
    assert_eq!(
        in_tier,
        tiers,
        "every part in tier {}:\n{}",
        tier.name,
        seen.join("\n")
    );
    std::thread::spawn(move || lines.for_each(drop));
    address.expect("the run prints its socket")
}

/// A message from the socket, as JSON.
fn socket_message(socket: &mut tungstenite::WebSocket<std::net::TcpStream>) -> serde_json::Value {
    match socket.read().expect("a message from the run") {
        tungstenite::Message::Text(text) => serde_json::from_str(&text).expect("JSON"),
        other => panic!("not text: {other:?}"),
    }
}

/// A network run from its network file takes the signals a client sends over the socket into
/// its input nodes at the next tick, refuses a signal to a node that isn't an input, and
/// sends the outputs of its output nodes after every tick, in the order the file names them,
/// in every tier. The outputs of [`TALLY_MODEL`] are what each node received so far, so they
/// show the signals in every frame after them, however many frames the client misses.
#[test]
fn the_socket_takes_signals_and_sends_outputs_while_a_network_runs() {
    use serde_json::json;
    use std::time::{Duration, Instant};
    use tungstenite::Message;

    for tier in &TIERS {
        let dir = tempfile::tempdir().expect("tempdir");
        let keys = "inputs: [0..4, 990]\noutputs: [990, 1, 500]\nsocket: 127.0.0.1:0\n";
        let network = one_process_network(dir.path(), TALLY_MODEL, keys);
        assert_success_with(&spikke(&["create", path_str(&network)], &[]), "done:");
        let run = tier.args(&["run", path_str(&network), "--ticks", "100000000"]);
        let mut running = start_spikke(&run, &[]);
        let address = socket_of(&mut running, tier, 3);

        let stream = std::net::TcpStream::connect(&address).expect("connect");
        stream
            .set_read_timeout(Some(Duration::from_secs(60)))
            .expect("a timeout");
        let (mut socket, _) =
            tungstenite::client(format!("ws://{address}/"), stream).expect("a handshake");
        let hello = socket_message(&mut socket);
        assert_eq!(hello["type"], "hello", "{hello}");
        assert_eq!(hello["channels"], 1, "{hello}");
        assert_eq!(hello["inputs"], json!([[0, 4], [990, 991]]), "{hello}");
        assert_eq!(
            hello["outputs"],
            json!([[990, 991], [1, 2], [500, 501]]),
            "{hello}"
        );

        let refused = r#"{"signals": [[500, 0, 1]]}"#;
        socket.send(Message::text(refused)).expect("send");
        let signals = r#"{"signals": [[990, 0, 7], [1, 0, 5], [1, 0, 2]]}"#;
        socket.send(Message::text(signals)).expect("send");
        let deadline = Instant::now() + Duration::from_secs(60);
        let (mut last_tick, mut error, mut tallied) = (0u64, None, false);
        while !(tallied && error.is_some()) {
            assert!(
                Instant::now() < deadline,
                "{}: no tally, error {error:?}",
                tier.name
            );
            let message = socket_message(&mut socket);
            match message["type"].as_str() {
                Some("error") => error = Some(message["error"].to_string()),
                Some("outputs") => {
                    let tick = message["tick"].as_u64().expect("a tick count");
                    assert!(
                        tick > last_tick,
                        "{}: tick {tick} after {last_tick}",
                        tier.name
                    );
                    last_tick = tick;
                    // Before the signals are read every output is 0, after it their sums.
                    let outputs = &message["outputs"];
                    tallied = *outputs == json!([7, 7, 0]);
                    let before = *outputs == json!([0, 0, 0]);
                    assert!(tallied || before, "{}: outputs {outputs}", tier.name);
                }
                _ => panic!("{}: {message}", tier.name),
            }
        }
        let error = error.expect("an error");
        assert!(
            error.contains("node 500 is not one of the inputs"),
            "{error}"
        );
    }
}

/// `run NETWORK` of a network file that lists no replicas runs every shard in this process, from
/// the files beside it, as running the shard files together does; and a network of one shard
/// runs as its one file does.
#[test]
fn a_network_file_without_replicas_runs_every_shard_in_one_process() {
    let dir = tempfile::tempdir().expect("tempdir");
    let network = one_process_network(dir.path(), RING_MODEL, "");
    assert_success_with(&spikke(&["create", path_str(&network)], &[]), "done:");
    let files: Vec<String> = (0..3)
        .map(|shard| path_str(&dir.path().join(format!("net.{shard}of3.bin"))).to_string())
        .collect();
    let others = copies(&files, "together");
    let output = spikke(&["run", path_str(&network), "--ticks", "3"], &[]);
    assert_success_with(&output, "now at tick 3");
    assert!(
        !text(&output.stdout).contains("socket:"),
        "no socket without inputs or outputs"
    );
    let together_run = together(&others, &["--ticks", "3", "--model", RING_MODEL]);
    assert_success_with(&spikke(&together_run, &[]), "now at tick 3");
    for (file, other) in files.iter().zip(&others) {
        assert!(
            fs::read(file).expect("read") == fs::read(other).expect("read"),
            "{file}"
        );
    }

    let one = dir.path().join("one.yaml");
    let text = format!("space: {SPACE}\nedges: 3\nmodel: {RING_MODEL}\n");
    fs::write(&one, text).expect("write the network file");
    assert_success_with(&spikke(&["create", path_str(&one)], &[]), "done:");
    let file = path_str(&dir.path().join("one.bin")).to_string();
    let copy = copies(std::slice::from_ref(&file), "alone");
    assert_success_with(
        &spikke(&["run", path_str(&one), "--ticks", "3"], &[]),
        "now at tick 3",
    );
    let alone = [&copy[0][..], "--ticks", "3", "--model", RING_MODEL];
    assert_success_with(&spikke(&alone, &[]), "now at tick 3");
    assert!(fs::read(&file).expect("read") == fs::read(&copy[0]).expect("read"));
}

/// A network file without replicas refuses what only a replica takes, files that aren't there
/// and a socket whose port is taken, each before any tick runs.
#[test]
fn a_run_of_one_process_refuses_what_it_cannot_do() {
    let dir = tempfile::tempdir().expect("tempdir");
    let taken = std::net::TcpListener::bind("127.0.0.1:0").expect("a port");
    let port = taken.local_addr().expect("an address").port();
    let keys = format!("outputs: 0..10\nsocket: 127.0.0.1:{port}\n");
    let network = one_process_network(dir.path(), STILL_MODEL, &keys);
    let net = path_str(&network);
    assert_failure_with(
        &spikke(&["run", net, "--ticks", "1"], &[]),
        "is not there: it is the file of shard 0",
    );
    assert_success_with(&spikke(&["create", net], &[]), "done:");
    for flag in [
        &["--shard", "0"][..],
        &["--replica", "a"],
        &["--listen", "127.0.0.1:1"],
    ] {
        let run = [&["run", net, "--ticks", "1"][..], flag].concat();
        assert_failure_with(
            &spikke(&run, &[]),
            "lists no replicas, so it runs every shard",
        );
    }
    let output = spikke(&["run", net, "--ticks", "1"], &[]);
    assert_failure_with(&output, &format!("listening on ws://127.0.0.1:{port}"));
    assert!(!text(&output.stdout).contains("done:"), "no tick ran");
}

/// `--delay` makes a run wait before every tick, the first too, in every tier: three ticks with
/// a delay of 400 ms take at least 1200 ms, and leave the bytes three ticks without one leave.
#[test]
fn a_delay_waits_before_every_tick_and_changes_no_result() {
    let dir = tempfile::tempdir().expect("tempdir");
    for tier in &TIERS {
        let g = dir.path().join(format!("{}.bin", tier.name));
        create_graph(&g);
        let plain = dir.path().join(format!("{}.plain.bin", tier.name));
        fs::copy(&g, &plain).expect("copy");
        let started = std::time::Instant::now();
        let delayed = tier.args(&[path_str(&g), "--ticks", "3", "--delay", "400"]);
        let output = spikke(&delayed, &[]);
        let took = started.elapsed();
        tier.assert_in(&output);
        assert_success_with(&output, "now at tick 3,");
        assert!(
            took >= std::time::Duration::from_millis(1200),
            "{}: three waits of 400 ms in {took:?}",
            tier.name
        );
        let at_once = tier.args(&[path_str(&plain), "--ticks", "3"]);
        assert_success_with(&spikke(&at_once, &[]), "now at tick 3,");
        assert!(
            fs::read(&g).expect("read") == fs::read(&plain).expect("read"),
            "{}: the delay changed what the ticks left",
            tier.name
        );
    }
}

/// A network file's `delay` is the wait before every tick of its run, and `--delay` wins over
/// it: three ticks of a file that says 400 ms take at least 1200 ms, with `--delay 800` at least
/// 2400 ms, and both leave the shard files three ticks without a delay leave. A `delay` that is
/// no number of milliseconds is refused with its line.
#[test]
fn a_network_file_says_the_delay_and_the_flag_wins() {
    use std::time::{Duration, Instant};

    let dir = tempfile::tempdir().expect("tempdir");
    let network = one_process_network(dir.path(), RING_MODEL, "delay: 400\n");
    let net = path_str(&network);
    assert_success_with(&spikke(&["create", net], &[]), "done:");
    let files: Vec<String> = (0..3)
        .map(|shard| path_str(&dir.path().join(format!("net.{shard}of3.bin"))).to_string())
        .collect();
    let created = copies(&files, "created");
    let plain = copies(&files, "plain");
    let at_once = together(&plain, &["--ticks", "3", "--model", RING_MODEL]);
    assert_success_with(&spikke(&at_once, &[]), "now at tick 3");
    let same_as_plain = |label: &str| {
        for (file, plain) in files.iter().zip(&plain) {
            assert!(
                fs::read(file).expect("read") == fs::read(plain).expect("read"),
                "{label}: {file}"
            );
        }
    };

    let started = Instant::now();
    assert_success_with(&spikke(&["run", net, "--ticks", "3"], &[]), "now at tick 3");
    let took = started.elapsed();
    assert!(
        took >= Duration::from_millis(1200),
        "three waits of the file's 400 ms in {took:?}"
    );
    same_as_plain("the file's delay");

    for (file, created) in files.iter().zip(&created) {
        fs::copy(created, file).expect("copy");
    }
    let started = Instant::now();
    let flagged = ["run", net, "--ticks", "3", "--delay", "800"];
    assert_success_with(&spikke(&flagged, &[]), "now at tick 3");
    let took = started.elapsed();
    assert!(
        took >= Duration::from_millis(2400),
        "three waits of the flag's 800 ms in {took:?}"
    );
    same_as_plain("the flag's delay");

    let bad = dir.path().join("bad.yaml");
    fs::write(&bad, format!("space: {SPACE}\nedges: 3\ndelay: soon\n")).expect("write");
    let output = spikke(&["run", path_str(&bad), "--ticks", "1"], &[]);
    assert_failure_with(&output, "line 3");
    assert_failure_with(&output, "delay");
}

/// With a delay, a client of the socket has the wait before a tick to answer the tick before:
/// what it sends in a wait is read by the tick that follows it, the first too, in every tier. A
/// signal sent in the wait before the first tick is in the first outputs of [`TALLY_MODEL`],
/// whose nodes output all they received so far, and one sent on getting those is in the second.
#[test]
fn a_signal_sent_in_the_wait_is_read_by_the_tick_that_follows() {
    use serde_json::json;
    use std::time::Duration;
    use tungstenite::Message;

    for tier in &TIERS {
        let dir = tempfile::tempdir().expect("tempdir");
        let keys = "inputs: 0..4\noutputs: [1, 2]\nsocket: 127.0.0.1:0\ndelay: 2000\n";
        let network = one_process_network(dir.path(), TALLY_MODEL, keys);
        assert_success_with(&spikke(&["create", path_str(&network)], &[]), "done:");
        let run = tier.args(&["run", path_str(&network), "--ticks", "2"]);
        let mut running = start_spikke(&run, &[]);
        let address = socket_of(&mut running, tier, 3);
        let stream = std::net::TcpStream::connect(&address).expect("connect");
        stream
            .set_read_timeout(Some(Duration::from_secs(60)))
            .expect("a timeout");
        let (mut socket, _) =
            tungstenite::client(format!("ws://{address}/"), stream).expect("a handshake");
        let hello = socket_message(&mut socket);
        assert_eq!(hello["tick"], 0, "{}: before the first tick", tier.name);

        let send = |socket: &mut tungstenite::WebSocket<std::net::TcpStream>, signals: &str| {
            let message = format!(r#"{{"signals": {signals}}}"#);
            socket.send(Message::text(message)).expect("send");
        };
        send(&mut socket, "[[1, 0, 7]]");
        let first = socket_message(&mut socket);
        let expected = json!({"type": "outputs", "tick": 1, "outputs": [7, 0]});
        assert_eq!(first, expected, "{}: the first tick", tier.name);
        send(&mut socket, "[[2, 0, 5], [1, 0, 1]]");
        let second = socket_message(&mut socket);
        let expected = json!({"type": "outputs", "tick": 2, "outputs": [8, 5]});
        assert_eq!(second, expected, "{}: the second tick", tier.name);
        let output = finish(vec![running]).remove(0);
        assert!(
            output.status.success(),
            "{}: {}",
            tier.name,
            text(&output.stderr)
        );
    }
}

/// Waits until the monitor lists `running` runs that are computing, and returns its list.
fn wait_for_running(monitor: &RunningMonitor, running: usize) -> String {
    let token = Some(monitor.token.as_str());
    let started = std::time::Instant::now();
    loop {
        let list = text(&monitor.get("/api/replicas", token).1);
        let live = list.matches("\"state\":\"computing\"").count() == running;
        if live && list.matches("\"running\":true").count() == running {
            return list;
        }
        assert!(
            started.elapsed().as_secs() < 60,
            "never {running} running: {list}"
        );
        std::thread::sleep(std::time::Duration::from_millis(50));
    }
}

/// A run that waits before a tick shows the monitor its records as between two ticks: one that
/// waits a minute before every tick answers with them in its first wait.
#[test]
fn the_monitor_shows_the_records_of_a_run_that_waits() {
    let dir = tempfile::tempdir().expect("tempdir");
    let g = dir.path().join("g.bin");
    let before = create_graph(&g);
    let monitor = RunningMonitor::start(&[path_str(&g)]);
    let token = Some(monitor.token.as_str());
    let waiting = ["--model", STILL_MODEL, "--ticks", "2", "--delay", "60000"];
    let run = start_spikke(&[&[path_str(&g)][..], &waiting].concat(), &[]);
    let list = wait_for_running(&monitor, 1);
    assert!(list.contains("\"tick\":0"), "in the first wait: {list}");
    let nodes = "/api/replicas/g.bin/bytes?section=nodes&first=0&count=3";
    let (status, nodes) = monitor.get(nodes, token);
    assert_eq!(status, 200, "nodes: {}", text(&nodes));
    assert_eq!(nodes, before[HEADER..HEADER + 3 * NODE_BYTES]);
    drop(run);
}

/// A Ctrl-C in the wait before a tick ends the wait at once: the tick it was before runs, and
/// the run ends with it, as it does with the tick a Ctrl-C comes in. A run of five ticks that
/// waits a minute before each is stopped in its first wait, and has run one tick.
#[test]
fn ctrl_c_ends_the_wait_before_a_tick() {
    let dir = tempfile::tempdir().expect("tempdir");
    let g = dir.path().join("g.bin");
    create_graph(&g);
    let monitor = RunningMonitor::start(&[path_str(&g)]);
    let waiting = ["--model", STILL_MODEL, "--ticks", "5", "--delay", "60000"];
    let run = start_spikke(&[&[path_str(&g)][..], &waiting].concat(), &[]);
    wait_for_running(&monitor, 1);
    let stopped = std::time::Instant::now();
    let interrupt = Command::new("kill")
        .args(["-INT", &run.id().to_string()])
        .status()
        .expect("kill runs");
    assert!(interrupt.success());
    let output = finish(vec![run]).remove(0);
    let took = stopped.elapsed();
    assert!(
        took.as_secs() < 30,
        "the wait of a minute went on: {took:?}"
    );
    assert_success_with(&output, "stopped by Ctrl-C after 1 of 5 ticks");
    assert_success_with(&output, "now at tick 1,");
    assert_complete_after_runs(&fs::read(&g).expect("read"), 1);
}

/// A network file's `delay` is the pace of a run of replicas: each waits that long before every
/// tick it computes in step with the others. Three replicas, one per shard, of a file that says
/// 300 ms take at least 1200 ms for four ticks, and leave the whole network's files.
#[test]
fn a_network_files_delay_paces_its_replicas() {
    let dir = tempfile::tempdir().expect("tempdir");
    let run = TestRun::new(dir.path(), "built-in", "d1", [1, 1, 1], "delay: 300");
    let together = [("SPIKKE_TEST_START_GRACE_MS", "60000")];
    let started = std::time::Instant::now();
    let children: Vec<Spawned> = ["0a", "1a", "2a"]
        .iter()
        .map(|name| run.start(name, "4", &together))
        .collect();
    for output in finish(children) {
        assert_success_with(&output, "now at tick 4");
    }
    let took = started.elapsed();
    assert!(
        took >= std::time::Duration::from_millis(1200),
        "four waits of 300 ms in {took:?}"
    );
    run.run_whole(4);
    run.assert_equal_to_whole(4, 1);
}

/// A replica that waits before a tick shows the monitor its records, and a Ctrl-C ends the wait
/// of every replica. Three replicas, one per shard, of a network file whose delay is a minute
/// are in their first wait when `0a` answers the monitor with its node records and `1a` gets a
/// Ctrl-C: all three stop within seconds, at the same tick, with the whole network's files.
#[test]
fn replicas_that_wait_show_their_records_and_stop_at_a_ctrl_c() {
    let dir = tempfile::tempdir().expect("tempdir");
    let run = TestRun::new(dir.path(), STILL_MODEL, "d2", [1, 1, 1], "delay: 60000");
    let files = run.files_of("a");
    let before = fs::read(&files[0]).expect("read the shard");
    let monitored: Vec<&str> = files.iter().map(String::as_str).collect();
    let monitor = RunningMonitor::start(&monitored);
    let token = Some(monitor.token.as_str());
    let together = [("SPIKKE_TEST_START_GRACE_MS", "60000")];
    let children: Vec<Spawned> = ["0a", "1a", "2a"]
        .iter()
        .map(|name| run.start(name, "5", &together))
        .collect();
    wait_for_running(&monitor, 3);
    let nodes = "/api/replicas/d2.0a.bin/bytes?section=nodes&first=0&count=3";
    let (status, nodes) = monitor.get(nodes, token);
    assert_eq!(status, 200, "nodes: {}", text(&nodes));
    assert_eq!(nodes, before[HEADER..HEADER + 3 * NODE_BYTES]);

    let stopped = std::time::Instant::now();
    let interrupt = Command::new("kill")
        .args(["-INT", &children[1].id().to_string()])
        .status()
        .expect("kill runs");
    assert!(interrupt.success());
    let outputs = finish(children);
    let took = stopped.elapsed();
    assert!(
        took.as_secs() < 30,
        "the waits of a minute went on: {took:?}"
    );
    for output in &outputs {
        assert_success_with(output, "(stopped by Ctrl-C on a replica)");
    }
    let tick = tick_of(&files[0]);
    assert!((1..5).contains(&tick), "stopped at tick {tick}");
    run.run_whole(tick);
    run.assert_equal_to_whole(tick, 1);
}
