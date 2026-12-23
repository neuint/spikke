import { Code, DataTable, H3, Note, P, Pre, Section, Soft } from '../../../components';
import { Link } from '../../../ds';
import { Ladder } from '../labs/Ladder';
import { title } from './nav';
import { FIRED, PULSE } from './quick/pulse';
import { Ref } from './Ref';

/** The sections under "Start" in the list on the left. */
export function Start() {
  return (
    <>
      <Note tone="highlight" title="What spikke does">
        Everything in this guide is code in the repository, and tested. spikke creates networks and
        runs ticks of a node model on files larger than GPU memory and RAM, in one file or in
        shards, with the shards in one process or in processes of their own on several machines,
        where several replicas of a shard vote on every tick. It shows the files and the running
        replicas in a web page across machines.
      </Note>
      <Section id="quick" title={title('quick')} tags={[]}>
        <P>
          A network with a model of your own, from nothing to a result you can read, on{' '}
          <b>one machine and in one process</b>: no network file, no keys, no replicas. Five steps:
          build spikke, write a model, create a network, run it, look at what it did.
        </P>
        <H3>Step 1 · Build spikke</H3>
        <Pre lang="shell">{`git clone https://github.com/neuint/spikke
cd spikke/rust
cargo build --release
./target/release/spikke info      # the GPUs it can use`}</Pre>
        <P>
          It needs <Link href="https://rustup.rs">Rust</Link> and a GPU: spikke computes on WebGPU,
          which is Metal on macOS and Vulkan on Linux, the two systems it runs on. Every command
          below is typed in that <Code>rust</Code> folder.
        </P>
        <H3>Step 2 · Write a model</H3>
        <P>
          A model is one file that says what a node and an edge hold and what they do in a tick.
          This one is about the smallest that does something you can watch: the nodes stand in a
          ring, each leads to the next, and one pulse goes around. Save it as{' '}
          <Code>pulse.wesl</Code>:
        </P>
        <Pre lang="wesl">{PULSE}</Pre>
        <P>
          Every model has these four functions. The first two run once, when the network is created;
          the other two run in every tick.
        </P>
        <DataTable
          head={[<>Function</>, <>Runs</>, <>In this model</>]}
          rows={[
            [
              <Code>initNode</Code>,
              <>Once for every new node.</>,
              <>
                Gives the first node a charge of 1, kept in the node's own bytes (its <b>info</b>).
              </>,
            ],
            [
              <Code>initEdge</Code>,
              <>Once for every new edge.</>,
              <>Says where it leads: to the next node, and from the last back to the first.</>,
            ],
            [
              <Code>node</Code>,
              <>For every node, in every tick.</>,
              <>
                Reads its info and what it was sent (its <b>inbox</b>). With a charge it fires: it
                returns 1, counts that, and is empty again.
              </>,
            ],
            [
              <Code>edge</Code>,
              <>For every edge, in every tick, after its node.</>,
              <>Sends 1 to the node it leads to when its own node fired.</>,
            ],
          ]}
        />
        <Soft>
          What a node is sent in one tick it reads in the next (<Ref to="tick" />
          ), so the pulse moves one node a tick. Everything a model can do and call is in{' '}
          <Ref to="model" />, and <Ref to="example" /> writes a larger model line by line. The file
          is also in the repository, so <Code>--model tests/models/pulse.wesl</Code> works without
          saving anything.
        </Soft>
        <H3>Step 3 · Create a network</H3>
        <Pre lang="shell">{`./target/release/spikke 8 1 ring.bin --model pulse.wesl`}</Pre>
        <P>
          <Code>8</Code> is the space: a line of 8 nodes (<Code>64x64x16</Code> would be a grid of
          65 536). <Code>1</Code> is the number of edges of every node, and <Code>ring.bin</Code>{' '}
          the file to make. The command prints what it made:
        </P>
        <Pre>{`Using AMD Radeon Pro 555X (Metal, DiscreteGpu), timing: wall clock (no timestamp queries)
ring.bin: 8 nodes (8 space) × 1 edges per node = 200 B
network 6acdf41de0d31f3b
model: pulse.wesl (d07a35b212155a74), 1 inbox values per node (32 B of inboxes), at tick 0
tier: gpu (RAM budget 8.6 GB, GPU budget 3.2 GB), 200 B per chunk, 1 chunks
done: ring.bin written in 1.2s, all 8 nodes created (GPU time 0.0s)`}</Pre>
        <Soft>
          That is a real run on one machine; the adapter, the budgets, the times and the network id
          (random for every new network) will differ on yours. Two names for the same things: the
          code and the file say <b>node</b> and <b>edge</b>; the shader and the web page say{' '}
          <b>node</b> and <b>edge</b>. This guide uses node and edge, and the code's names where it
          quotes code.
        </Soft>
        <H3>Step 4 · Run it</H3>
        <Pre lang="shell">{`./target/release/spikke ring.bin --ticks 12 --model pulse.wesl --record-outputs fired.rec`}</Pre>
        <P>
          That is a whole run: this one process computes 12 ticks on the GPU and writes the result
          back into <Code>ring.bin</Code>. Nothing listens and nothing else has to be running.{' '}
          <Code>--record-outputs</Code> writes down what every node returned in every tick, so that
          there is something to look at. Among the lines it prints:
        </P>
        <Pre>{`recording the outputs of nodes 0..8 after every tick in fired.rec
WARNING: ring.bin is now being overwritten. Interrupting (Ctrl-C, crash, power loss) leaves it corrupted.
recorded the outputs of 12 tick(s)
done: ring.bin overwritten in 0.1s: 12 ticks, now at tick 12, all 8 nodes processed, 0 edge record(s) written (GPU time 0.0s)`}</Pre>
        <ul>
          <li>
            A file runs only with the model that created it, so every run names it again; without{' '}
            <Code>--model</Code>, or with another file, the run is refused before it touches
            anything.
          </li>
          <li>
            The warning says what a run does: it changes the file in place. One Ctrl-C while ticks
            run ends the run at the end of its tick, with the file whole; what an interruption can
            leave behind, and when, is in <Ref to="safety" />.
          </li>
        </ul>
        <H3>Step 5 · Look at what it did</H3>
        <P>
          The recording is a 48-byte header and then 4 bytes for every node in every tick (
          <Ref to="feeds" />
          ). Printed 8 numbers to a row, a row is a tick and a column a node:
        </P>
        <Pre lang="shell">{`hexdump -s 48 -v -e '8/4 "%u " "\\n"' fired.rec`}</Pre>
        <Pre>{FIRED}</Pre>
        <P>
          The pulse goes around the ring, one node a tick, and starts its second round in tick 9.
          The network itself is in <Code>ring.bin</Code>, at tick 12. The file is its whole state,
          so the next run goes on from there:
        </P>
        <Pre lang="shell">{`./target/release/spikke ring.bin --ticks 4 --model pulse.wesl   # 4 ticks more, from tick 12
./target/release/spikke digest ring.bin                         # the tick and a hash of the state
./target/release/spikke monitor ring.bin                        # the nodes and their bytes, in a browser`}</Pre>
        <Soft>
          The monitor's page is built into the binary from <Code>web/</Code>, which takes one more
          build (<Ref to="monitor" />
          ).
        </Soft>
        <H3>A larger network</H3>
        <P>
          The same two commands make and run a network of any size. Without <Code>--model</Code>{' '}
          spikke uses its built-in model, leaky integrate-and-fire nodes wired at random:
        </P>
        <Pre lang="shell">{`./target/release/spikke 64x64x16 3 g.bin     # 65 536 nodes in a 64 × 64 × 16 space, 3 edges each
./target/release/spikke g.bin --ticks 100    # 100 ticks, in place
./target/release/spikke monitor g.bin        # look at it in a browser (prints a link)`}</Pre>
        <P>
          A network that doesn't fit the GPU, or the RAM, runs the same way: spikke streams it
          through the GPU in chunks, and the <Code>tier:</Code> line says how (<Ref to="plan" />
          ). The other printed lines are explained below too: the space (<Ref to="space" />
          ), the bytes per node (<Ref to="records" />
          ), the network id (<Ref to="shards" />
          ), the model and its inbox values (<Ref to="model" />
          ), and the GPU time (<Ref to="host" />
          ). Sizes are printed in decimal units (1 MB = 1 000 000 bytes), while <Code>K</Code>,{' '}
          <Code>M</Code> and <Code>G</Code> in an option are binary (<Code>1G</Code> = 2
          <sup>30</sup> bytes); this guide's calculators do the same.
        </P>
        <H3>The same network from a network file</H3>
        <P>
          A <b>network file</b> says in one place what the options said (<Ref to="netfile" />
          ). Save these three lines as <Code>net.yaml</Code> beside the model:
        </P>
        <Pre lang="yaml">{`space: 8
edges: 1
model: pulse.wesl`}</Pre>
        <Pre lang="shell">{`./target/release/spikke create net.yaml           # makes net.bin beside it
./target/release/spikke run net.yaml --ticks 12   # runs it, in this one process`}</Pre>
        <P>
          A network file that lists no replicas is still a run of one process on this machine,
          whatever number of shards it cuts the network into. It is worth the three lines when the
          network gets a second shard (<Ref to="together" />
          ), or a program that talks to it while it runs (<Ref to="socket" />
          ).
        </P>
        <Note tone="highlight" title="Where to go next">
          A model that does more: <Ref to="model" named />, then <Ref to="example" named />. Signals
          in and recordings out: <Ref to="feeds" named />. A network larger than the GPU's memory or
          the RAM: <Ref to="plan" named />. Everything else, by what you want to do, is in{' '}
          <Ref to="map" named />.
        </Note>
      </Section>
      <Section id="levels" title={title('levels')} tags={[]}>
        <P>
          spikke is easiest to understand as a ladder. Each level only knows the one below it. Click
          a level to go there.
        </P>
        <Ladder />
        <Soft>
          Beside the ladder stands the <Link href="#monitor">monitor</Link>: a separate, read-only
          way to look at the files from a browser, on one machine or{' '}
          <Link href="#stitch">across many</Link>.
        </Soft>
      </Section>
      <Section id="map" title="Where to read what" tags={[]}>
        <DataTable
          head={[<>You want to</>, <>Read</>]}
          rows={[
            [<>Run a network with a model of your own, now</>, <Ref to="quick" named />],
            [
              <>Know what a network is made of, byte by byte</>,
              <>
                <Ref to="space" named />, <Ref to="records" named />, <Ref to="file" named />
              </>,
            ],
            [
              <>Understand what happens in one step, and write your own nodes</>,
              <>
                <Ref to="tick" named />, <Ref to="model" named />, <Ref to="example" named />,{' '}
                <Ref to="change" named />, <Ref to="targets" named />
              </>,
            ],
            [
              <>Run a network that is larger than your GPU or your RAM</>,
              <>
                <Ref to="plan" named />, <Ref to="flow" named />
              </>,
            ],
            [
              <>Know what can go wrong with your file, and what Ctrl-C does</>,
              <>
                <Ref to="safety" named />, <Ref to="errors" named />
              </>,
            ],
            [<>Feed signals in and record what happens</>, <Ref to="feeds" named />],
            [
              <>Talk to a running network: signals in, outputs out, live</>,
              <Ref to="socket" named />,
            ],
            [
              <>Slow a run down, to watch it or to give a program time to answer</>,
              <Ref to="delay" named />,
            ],
            [
              <>Split a network over files, processes and machines</>,
              <>
                <Ref to="shards" named />, <Ref to="netfile" named />, <Ref to="together" named />,{' '}
                <Ref to="replicas" named />
              </>,
            ],
            [<>Find out whether the shards fit their machines</>, <Ref to="balance" named />],
            [
              <>See how the GPU is used, down to the words</>,
              <>
                <Ref to="host" named />, <Ref to="words" named />, <Ref to="dispatch" named />,{' '}
                <Ref to="shader" named />
              </>,
            ],
            [
              <>Look at a network in a browser, on one machine or many</>,
              <>
                <Ref to="monitor" named />, <Ref to="link" named />, <Ref to="stitch" named />,{' '}
                <Ref to="page" named />
              </>,
            ],
            [
              <>Look something up</>,
              <>
                <Ref to="cli" named />, <Ref to="modules" named />, <Ref to="glossary" named />
              </>,
            ],
          ]}
        />
      </Section>
    </>
  );
}
