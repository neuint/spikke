import { Code, DataTable, Note, P, Pre, Section, Soft } from '../../../components';
import { Link } from '../../../ds';
import { Ladder } from '../labs/Ladder';
import { title } from './nav';
import { Ref } from './Ref';

/** The sections under "Start" in the list on the left. */
export function Start() {
  return (
    <>
      <Note tone="highlight" title="What spikke does">
        Everything in this guide is code in the repository, and tested. spikke creates networks and
        runs ticks of a neuron model on files larger than GPU memory and RAM, in one file or in
        shards, with the shards in one process or in processes of their own on several machines,
        where several replicas of a shard vote on every tick. It shows the files and the running
        replicas in a web page across machines.
      </Note>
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
            [
              <>Know what a network is made of, byte by byte</>,
              <>
                <Ref to="space" named />, <Ref to="records" named />, <Ref to="file" named />
              </>,
            ],
            [
              <>Understand what happens in one step, and write your own neurons</>,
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
      <Section id="quick" title={title('quick')} tags={[]}>
        <Pre>{`cd rust
cargo build --release
./target/release/spikke info                 # which GPUs can be used
./target/release/spikke 64x64x16 3 g.bin     # create: a 64 × 64 × 16 space, 3 synapses per neuron
./target/release/spikke g.bin --ticks 100    # run 100 ticks of the model, in place
./target/release/spikke monitor g.bin        # look at it in a browser (prints a link)`}</Pre>
        <P>
          The first command prints the adapters. The second prints the plan it chose and writes the
          file:
        </P>
        <Pre>{`Using AMD Radeon Pro 555X (Metal, DiscreteGpu), timing: wall clock (no timestamp queries)
g.bin: 65536 nodes (64x64x16 space) × 3 edges per node = 3.5 MB
network 325a920525febd6c
model: built-in (2328e6759d139205), 1 inbox values per node (262.1 KB of inboxes), at tick 0
tier: gpu (RAM budget 8.6 GB, GPU budget 3.2 GB), 3.5 MB per chunk, 1 chunks
done: g.bin written in 0.1s, all 65536 nodes created (GPU time 0.0s)`}</Pre>
        <Soft>
          That is a real run on one machine; the adapter, the budgets, the times and the network id
          (random for every new network) will differ on yours. Sizes are printed in decimal units (1
          MB = 1 000 000 bytes), while <Code>K</Code>, <Code>M</Code> and <Code>G</Code> in an
          option are binary (<Code>1G</Code> = 2<sup>30</sup> bytes); this guide's calculators do
          the same.
        </Soft>
        <P>
          Everything in those lines is explained below: the space (<Ref to="space" />
          ), the bytes per neuron (<Ref to="records" />
          ), the network id (<Ref to="shards" />
          ), the model and its inbox values (<Ref to="model" />
          ), the tier and chunks (<Ref to="plan" />
          ), and the GPU time (<Ref to="host" />
          ).
        </P>
        <P>
          A network that runs on several machines is described once, in a YAML <b>network file</b> (
          <Ref to="netfile" />
          ): its space, the neurons of every shard (of any sizes), and the replicas that compute
          them. Every machine has the same file and says only which shard is its own:
        </P>
        <Pre>{`./target/release/spikke create net.yaml --shard 1             # this machine's shard file
./target/release/spikke run net.yaml --shard 1 --ticks 100    # its replica of the run`}</Pre>
        <P>
          Such a run measures itself: a replica whose shard holds the others back, or waits for
          them, says so with the shard sizes that would even the ticks (<Ref to="balance" />
          ).
        </P>
        <Soft>
          Two names for the same things: the code and the file say <b>node</b> and <b>edge</b>; the
          shader and the web page say <b>neuron</b> and <b>synapse</b>. This guide uses neuron and
          synapse, and the code's names where it quotes code.
        </Soft>
      </Section>
    </>
  );
}
