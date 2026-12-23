//! The text of `spikke --help`.

use crate::domain::format::NODE_BYTES;

pub(super) fn print_usage() {
    println!(
        "\
usage: spikke SPACE EDGES [OUT] [--model FILE] [--setup FILE]… [--shard K/N]
                                [--network ID]
                                [--ram-budget SIZE] [--gpu-budget SIZE] [--adapter NAME]
       spikke create NETWORK [OUT] [--shard K] [--replica NAME]
                             [--ram-budget SIZE] [--gpu-budget SIZE] [--adapter NAME]
       spikke PATH… [--ticks NUMBER] [--delay MILLISECONDS] [--model FILE]
                    [--ram-budget SIZE] [--gpu-budget SIZE] [--adapter NAME]
                    [--allow-low-disk]
                    [--input FILE] [--record FILE] [--record-outputs FILE]
                    [--record-nodes FIRST..END]
       spikke run NETWORK [FILE] [--shard K] [--replica NAME] [--identity FILE]
                          [--listen ADDRESS] [--ticks NUMBER]
                          [--delay MILLISECONDS] [budgets, --adapter]
                          [--allow-low-disk] [--input FILE] [--record FILE]
                          [--record-outputs FILE] [--record-nodes FIRST..END]
       spikke sync NETWORK [FILE] [--shard K] [--replica NAME] [--identity FILE]
       spikke digest PATH…
       spikke info
       spikke key new FILE | spikke key show FILE
       spikke monitor [PATH…] [--port NUMBER] [--dev-origin URL]
                      [--identity FILE [--listen ADDRESS] [--peers FILE] [--name NAME]]

  SPACE EDGES [OUT]  create the graph file OUT (default graph.bin) with a node at
                     every point of SPACE and EDGES edges per node, as the model
                     makes them; refuses an OUT that already exists
  create NETWORK [OUT]
                     create the shard files of the network that the YAML file
                     NETWORK describes: its space, its edges, the nodes of every
                     shard (shards of any sizes that add up to the space), its
                     model and set-up files; every shard beside NETWORK
                     (net.0of3.bin … for net.yaml), or only the shard --shard K
                     or --replica NAME names, where that replica's file key says
                     and with its adapter and budgets, or in OUT; creates
                     nothing when one of the files exists
  PATH…              run ticks of an existing graph file, in place: in a tick every
                     node reads what it was sent in the tick before, and those
                     with something to say send along their edges; name every
                     part of a network made with --shard to run them together,
                     so that what a part sends reaches the others (a part run
                     alone loses what it sends them); Ctrl-C ends the run with
                     the tick it came in, and what was reached is written
  run NETWORK [FILE] run this machine's shard as one replica of the run that the
                     network file describes, on one machine or many: every
                     replica of a shard computes every tick and signs a vote for
                     its result, and a tick counts when the file's quorum of them
                     agree. Which replica this machine is: the one of --identity's
                     key, else --replica NAME, else the only replica of --shard K.
                     Its key pair, its shard file, where it listens, its adapter
                     and budgets are those of its entry in the file (identity,
                     file, listen, adapter, ram-budget, gpu-budget) unless given
                     here; NETWORK.next, when it appears, is the network file the
                     run goes on with from the tick of its from key. A replica
                     whose shard holds the others back or waits for them, or
                     that is slower than its shard's other replicas, warns so,
                     with the shard sizes that would even the ticks. A network
                     file that lists no replicas runs every shard in this
                     process, from the files beside it (net.0of3.bin …), and
                     with its inputs and outputs keys opens a WebSocket on its
                     socket key (this machine only; 127.0.0.1:9100 by default):
                     a client sends {{\"signals\": [[node, channel, amount]]}},
                     added at the next tick that starts, and gets the outputs
                     of the output nodes after every tick it keeps up with;
                     nothing waits for a client, and a signal is never written
                     to a file
  sync NETWORK [FILE]
                     bring this machine's shard file to where the running
                     replicas of its shard are, without computing
  digest PATH…       print the tick and a SHA-256 of the state of a network, given as
                     one file or as all its parts: the same for both, and the same
                     after the same ticks on any machine; it only reads
  info               list the WebGPU adapters
  key new FILE       make this machine's key pair in the new file FILE and print its
                     public key, for the peers files of the other machines
  key show FILE      print the public key of FILE again
  monitor [PATH…]    serve a web page on 127.0.0.1 that shows the graph files PATH…:
                     their space, and any range of nodes and edges as bytes; it
                     only reads, and prints the link to open; with --identity it
                     also shows the files of the monitors in --peers, so the parts
                     of a network on different machines appear as one

  --ticks NUMBER     how many ticks to run (default 1)
  --delay MILLISECONDS
                     wait that long before every tick, the first too (default:
                     the delay key of the network file, else no wait); the
                     results don't depend on it. In the wait the monitor is
                     shown the records, and what a client of the socket sends
                     is read by the tick that follows; a Ctrl-C ends the wait,
                     and the run with that tick
  --model FILE       the model, a WESL file: what a new node and edge hold, what a
                     node does in a tick, and what an edge sends and becomes (its
                     info and where it leads) (default: the built-in one, leaky
                     integrate-and-fire nodes wired at random); a file runs
                     with the model that created it
  --setup FILE       when creating: a set-up file, WESL with setupNode,
                     setupEdge or both: each takes a record the model made
                     (its version byte, 0, and its info) and returns the one
                     the file gets; several are applied in the order given; a
                     tick never changes a version byte, and the model reads it
                     (context.version); the parts of a network need the same
                     set-up files
  --input FILE       signals from outside, one per line as TICK NODE CHANNEL
                     AMOUNT: added to what NODE (its index in the whole network)
                     reads on CHANNEL at tick count TICK; never kept in a file;
                     every replica of a run needs the same signals
  --record FILE      append the records of the nodes after every tick to the new
                     file FILE (a 48-byte header, then 17 bytes a node a tick)
  --record-outputs FILE
                     append the output of the nodes in every tick (what the model's
                     node returned, 0 for nothing) to the new file FILE: the same
                     header, then 4 bytes a node a tick
  --record-nodes FIRST..END
                     record only nodes FIRST up to END (default: all of the run)
  --shard K/N        create only part K of N of the network (numbered from 0): the
                     file holds that run of nodes; default 0/1, all of it; beside
                     a network file only K, since the file says the shards
  --replica NAME     beside a network file: the replica of that name in it
  --network ID       the network the new file is a part of: the id printed when
                     its first part was created; default: a new network

  --ram-budget SIZE  host memory to use (default: half of the RAM)
  --gpu-budget SIZE  GPU memory per chunk (default: the GPU's largest buffer; on
                     shared memory at most a quarter of the RAM budget)
  --adapter NAME     use the adapter whose `spikke info` line contains NAME (any
                     case); default: the high-performance one
  --allow-low-disk   overwrite PATH even when the free disk space is less than its
                     size (macOS snapshots can keep the old blocks)
  --port NUMBER      monitor: the port to listen on (default: any free port)
  --dev-origin URL   monitor: also let pages of URL read the answers, for the web
                     application's development server (http://localhost:3000)
  --identity FILE    monitor, replica: this machine's key pair (see key new),
                     which it proves to the others over TLS; a replica signs its
                     votes with it, and is found in the network file by it
  --listen ADDRESS   monitor: accept the other machines on HOST:PORT, such as
                     0.0.0.0:7701; they must prove a key listed in --peers.
                     replica: listen there in place of what the network file says
  --peers FILE       monitor: the other machines, one per line as NAME ADDRESS KEY
  --name NAME        monitor: what this machine's own files are listed under
                     (default: local)

SPACE is the size of each dimension joined by 'x', as many dimensions as you
want, each at most 65536: 1000 is a line of 1000 nodes, 64x64x16 a 64 × 64 × 16
grid, 4x4x4x4x4x4x4 a space of 7 dimensions. A network has fewer than 2^64 nodes.
SIZE is bytes or a number with a K, M or G suffix (powers of 1024). A node takes
{NODE_BYTES} bytes and an edge 6 bytes plus 2 for each dimension of SPACE (8 in a line, 26 in
10 dimensions), after a 360-byte header; then come the inboxes, 4 bytes for each
of the model's channels per node, and the list of the edges that lead to each
node, 8 bytes a node and 12 plus 2 for each dimension an edge. Graphs that
don't fit the budgets are streamed through the GPU in chunks, from RAM or from the
file; the inboxes of the whole file stay on the GPU (twice) and come on top of the
budgets."
    );
}
