import { Code, DataTable, H3, P, Pre, Section, Soft } from '../../../components';
import { FlowLab } from '../labs/FlowLab';
import { NetworkLab } from '../labs/NetworkLab';
import { PlannerLab } from '../labs/PlannerLab';
import { QuorumLab } from '../labs/QuorumLab';
import { ReplicaLab } from '../labs/ReplicaLab';
import { title } from './nav';
import { Ref } from './Ref';

/** The sections under "A run" in the list on the left. */
export function Run() {
  return (
    <>
      <Section id="plan" title={title('plan')} tags={['run']}>
        <P>
          A graph may be larger than GPU memory, and larger than RAM. Before touching anything,
          spikke decides (<Code>domain/plan/</Code>, pure arithmetic) where the data lives during
          the run and how many nodes go through the GPU at a time. A <b>chunk</b> is a run of
          consecutive nodes with all their edges.
        </P>
        <DataTable
          head={[<>Tier</>, <>Where the data lives</>, <>Chosen when</>]}
          rows={[
            [
              <b>gpu</b>,
              <>All of it in RAM and in one GPU chunk.</>,
              <>The whole graph fits one chunk.</>,
            ],
            [
              <b>ram</b>,
              <>All of it in RAM; chunks go to the GPU and back.</>,
              <>It fits the RAM budget, but not one chunk.</>,
            ],
            [
              <b>file</b>,
              <>In the file; one chunk at a time passes through RAM and the GPU.</>,
              <>It doesn't fit the RAM budget.</>,
            ],
          ]}
        />
        <P>
          The chunk size is the smallest of four bounds, then rounded down to a multiple of 4 nodes
          (<Ref to="words" /> says why 4). The lab assumes the edges lead evenly, so every node's
          list holds <Code>EDGES</Code> entries of <Code>2·D + 12</Code> bytes, unless "The edges
          lead" says all to node 0; a run plans from the file's own lists.
        </P>
        <PlannerLab />
        <H3>The rules, exactly</H3>
        <ul>
          <li>
            <b>Bytes per node</b>: <Code>17 + S · EDGES</Code>, where <Code>S = 6 + 2·D</Code> is
            the edge record size for the space's <Code>D</Code> dimensions.
          </li>
          <li>
            <b>GPU bytes per chunk</b>: for each node, the bytes per node, 4 more per edge (the list
            of the edges a tick changed) and, for a model with <Code>change</Code>,{' '}
            <Code>CHANGES · (2·D + 6) · 4</Code> for its edits in the edit outbox, and for a model
            with <Code>connect</Code> <Code>(D + 1) · 4</Code> for its edge to add in the connect
            outbox (<Ref to="targets" />
            ); and once per chunk a staging buffer that the changed records are copied to, a batch
            at a time, so that only those come back (<Ref to="change" />
            ): the chunk's edge bytes in records of whole words (<Code>4 · ⌈S / 4⌉</Code>), at most
            16 MiB; and the view of the chunk's lists, doubled (<Ref to="targets" />
            ). The chunk is the largest whose bytes fit the GPU budget, found by bisection. A
            shard's outbox adds room for every edge of the chunk (<Ref to="together" />
            ); the lab leaves it out.
          </li>
          <li>
            <b>RAM budget</b>: <Code>--ram-budget</Code>, else half of the installed RAM.
          </li>
          <li>
            <b>GPU budget</b>: <Code>--gpu-budget</Code>, else the GPU's largest buffer; on a GPU
            that shares memory with the CPU (Apple Silicon, integrated graphics) at most a quarter
            of the RAM budget, because GPU buffers are RAM there.
          </li>
          <li>
            <b>Binding cap</b>: the smaller of the GPU's largest storage binding, its largest
            buffer, and 4 GiB − 4 (the shader indexes bytes with 32-bit numbers). The node buffer,
            the edge buffer, the larger of the edit outbox and the connect outbox, and the view
            buffer of the lists must each fit under it.
          </li>
          <li>
            <b>Host copies per chunk</b>: 2 (the chunk and the read-back), plus 1 in the file tier
            (the chunk read from the file). On shared memory the GPU's buffers are RAM too: each
            node's GPU bytes (without the staging buffer) count against the RAM budget as well.
          </li>
          <li>
            <b>A tick's edits</b>, for a model with <Code>change</Code>: the host holds them all
            until the barrier, 48 bytes each, so <Code>CHANGES · nodes · 48</Code> bytes, in every
            tier (the <Code>file</Code> tier too). They come off the RAM budget before the chunks
            are sized; a budget too small for them and one node is an error that names{' '}
            <Code>CHANGES</Code> (<Ref to="change" />
            ).
          </li>
          <li>
            <b>A tick's connects</b>, for a model with <Code>connect</Code>: the host holds them all
            until the barrier too, 56 bytes each, so <Code>nodes · 56</Code> bytes, in every tier.
            They come off the RAM budget with the edits; a budget too small for them and one node is
            an error that names "a tick's edges to add (connect)" (<Ref to="targets" />
            ).
          </li>
          <li>
            <b>The lists</b>: what a run keeps for them comes off the RAM budget before the chunks
            are sized, and the GPU budget holds twice the largest view of a chunk with it;{' '}
            <Code>create</Code> keeps none (<Ref to="targets" />
            ). It is, for a file of <Code>N</Code> nodes of <Code>EDGES</Code> edges whose section
            is <Code>L</Code> bytes:
            <ul>
              <li>
                the section as it may grow, <Code>2·L + B·(N·EDGES + C)·(2·D + 12)</Code>: itself,
                room for it to double, and an entry for every edge that moves or is added (
                <Code>C</Code> is <Code>N</Code> for a model with <Code>connect</Code>, else 0) at
                each of the <Code>B</Code> barriers that may pass the room before the run stops (1;
                2 for a replica, whose common stop may come a tick later). Twice that on shared
                memory, where the GPU's views are RAM too;
              </li>
              <li>
                where each edge is: 4 bytes an edge of a whole network, else 88 bytes an entry that
                much section holds (a part's hash map);
              </li>
              <li>
                what a barrier holds for each edge that may move, 208 bytes (its 16-byte move, its
                join, the two links written and four byte ranges, the vectors filled by pushing
                counted twice), for each edit's destination 96, and for each edge to add 144;
              </li>
              <li>
                for a replica, which takes the network's changes, all of these for the network's
                edges and nodes, and the changes of destination of the batches it keeps, 33 bytes
                each, for <Code>log</Code> ticks and the one it computes: its own to every shard and
                the others' to it. Past the RAM budget, the run is refused naming the network file's{' '}
                <Code>log</Code>.
              </li>
            </ul>
            The heap is compacted in place, so a compaction needs nothing more.
          </li>
          <li>
            <b>ram or gpu tier</b> if{' '}
            <Code>
              graph bytes + lists + edits + connects + chunk · host bytes per node ≤ RAM budget
            </Code>
            , where the host bytes are the copies times the bytes per node (plus the GPU bytes per
            node on shared memory); it is the <b>gpu</b> tier when the chunk is the whole graph.
            Otherwise the <b>file</b> tier.
          </li>
          <li>
            A budget too small for even one node is an error that says which budget and how much one
            node needs.
          </li>
          <li>
            <b>The inboxes come on top.</b> The budgets are for the chunks and the lists. The
            inboxes of the whole file (<Code>4 · CHANNELS</Code> bytes per node) stay on the GPU
            twice and in RAM once, whatever the tier (<Ref to="tick" />
            ).
          </li>
          <li>
            <b>Another GPU, another plan.</b> The adapter's limits set the chunk size, so{' '}
            <Code>--adapter</Code> can change the tier.
          </li>
        </ul>
        <P>
          In the <Code>gpu</Code> tier the graph is uploaded once and stays on the GPU for all the
          ticks of a run; in the <Code>ram</Code> tier every tick streams every chunk from RAM
          through the GPU; in the <Code>file</Code> tier every tick reads every chunk from the file,
          runs it and writes back its nodes and the edges that changed. The budgets exist mainly to
          force the <Code>ram</Code> and <Code>file</Code> tiers in tests and to hold back on large
          machines.
        </P>
      </Section>
      <Section id="flow" title={title('flow')} tags={['run']}>
        <P>
          There are two commands that run a job (create a new file, or run ticks of an existing one
          in place) and two ways the data moves (through RAM as a whole, or streamed from the file).
          That makes four flows. They differ in <b>when the file is first written</b>, and that
          decides what an interruption costs.
        </P>
        <FlowLab />
        <P>
          Host reads and writes inside a chunk go in slices of 64 MiB, so progress bars move and
          Ctrl-C is noticed quickly even when a chunk is many gigabytes. Each chunk's node bytes and
          edge bytes are two separate ranges of the file: the node range in the node section and the
          matching range in the edge section.
        </P>
      </Section>
      <Section id="safety" title={title('safety')} tags={['run']}>
        <P>
          Overwriting a user's file is the dangerous path, so the file itself says when it can't be
          trusted.
        </P>
        <ol>
          <li>
            <b>The status flag.</b> Before the first data byte is written, the header's status is
            set to "being written" and synced to the disk. It is cleared only after the last data
            byte is synced. If anything stops the run in between (Ctrl-C, a crash, a power cut), the
            next open says:{' '}
            <i>
              an earlier run was interrupted while writing this file; its contents are corrupted
            </i>
            .
          </li>
          <li>
            <b>The lock.</b> A run holds an exclusive advisory lock (<Code>flock</Code>) on its
            file. A second run on the same file is refused: <i>is in use by another spikke run</i>.
            The monitor takes a shared lock per request, so it can read beside other readers but
            never beside a run.
          </li>
          <li>
            <b>Disk space.</b> A new file needs its whole size free. In place, a run is refused when
            free space is less than the file's size and what its incoming lists may grow by in the
            run (the room and what a barrier may append past it, <Ref to="targets" />
            ), alone, run together with the other parts or as a replica, unless you pass{' '}
            <Code>--allow-low-disk</Code>. The reason: on APFS, blocks shared with a snapshot (Time
            Machine takes local snapshots by itself) or with a cloned copy get new blocks when
            overwritten, so the disk could fill midway and leave the file corrupted, and spikke
            can't cheaply tell whether snapshots exist.
          </li>
          <li>
            <b>Never overwrite by accident.</b> Creating refuses a path that exists. Processing in
            place prints a warning that the file is being overwritten before it starts.
          </li>
          <li>
            <b>The GPU is checked.</b> The shader counts the nodes it ran the tick for, and after
            every chunk the host compares that count with the chunk's. A mismatch stops the run.
          </li>
        </ol>
        <H3>Ctrl-C</H3>
        <DataTable
          head={[
            <>When</>,
            <>First Ctrl-C (stop after the current step)</>,
            <>Second Ctrl-C (quit now)</>,
          ]}
          rows={[
            [<>New file, before it exists</>, <>Nothing was written.</>, <>The same.</>],
            [
              <>New file, while writing</>,
              <>The unfinished file is removed.</>,
              <>The unfinished file is removed.</>,
            ],
            [<>In place, while loading</>, <>The file is untouched.</>, <>The same.</>],
            [
              <>
                In place, in the wait before a tick (<Code>--delay</Code>, <Ref to="delay" />)
              </>,
              <>The wait ends at once and the tick runs: the next two rows.</>,
              <>As in that tick.</>,
            ],
            [
              <>
                In place, while ticks run (<Code>gpu</Code> and <Code>ram</Code> tiers)
              </>,
              <>
                The tick is finished, and the run ends there: it writes the file at that tick and
                says <i>stopped by Ctrl-C after k of n ticks</i>.
              </>,
              <>The file is untouched.</>,
            ],
            [
              <>
                In place, while ticks run (<Code>file</Code> tier)
              </>,
              <>
                The tick is finished, since the file is whole only between two ticks. The run ends
                there and marks the file complete.
              </>,
              <>The file stays marked "being written", and the run says so.</>,
            ],
            [
              <>In place, while the file is written after the ticks</>,
              <>The file stays marked "being written", and the run says so.</>,
              <>The same, said at once.</>,
            ],
            [
              <>After the last chunk was written</>,
              <>The run finishes: sync, mark complete.</>,
              <>—</>,
            ],
          ]}
        />
        <P>
          Use the <b>Ctrl-C now</b> button in the animation above at different moments to see each
          row. A run stopped at a tick is a valid network at that tick: running it again goes on
          from there, and shards run together stop at the same tick.
        </P>
      </Section>
      <Section id="feeds" title={title('feeds')} tags={['run']}>
        <P>
          Three options connect a run to the outside: <Code>--input</Code> feeds signals in,{' '}
          <Code>--record</Code> writes down what the nodes hold after every tick, and{' '}
          <Code>--record-outputs</Code> what they returned in it. They work wherever ticks run: one
          file, shards together, in every tier, and for a replica (the last part of this section).
          To send signals while a network runs, and get its outputs as they come, see{' '}
          <Ref to="socket" />.
        </P>
        <H3>
          <Code>--input FILE</Code>: signals from outside
        </H3>
        <P>The file is text, one signal per line:</P>
        <Pre lang="data">{`# TICK NODE CHANNEL AMOUNT
0 5 0 100       # node 5 reads 100 more on channel 0 in the first tick of a new file
2 700 0 -9`}</Pre>
        <DataTable
          head={[<>Field</>, <>Means</>]}
          rows={[
            [
              <Code>TICK</Code>,
              <>
                The tick count of the network at which the node reads the signal (
                <Ref to="tick" />
                ). A new file is at 0, so <Code>0</Code> is read in its first tick.
              </>,
            ],
            [<Code>NODE</Code>, <>The node's index in the whole network, not in a shard's file.</>],
            [<Code>CHANNEL</Code>, <>One of the model's inbox values, from 0.</>],
            [
              <Code>AMOUNT</Code>,
              <>A 32-bit integer, added to what the node's incoming edges sent on that channel.</>,
            ],
          ]}
        />
        <ul>
          <li>
            Empty lines and what follows a <Code>#</Code> are skipped. Lines may be in any order,
            and several may name the same node, channel and tick: they add up.
          </li>
          <li>
            A line that isn't a signal of this network (a node or channel it doesn't have, a number
            that isn't one) stops the run before anything is touched, with the line's number.
          </li>
          <li>
            <b>An input is never kept in a file.</b> The run adds it to the inbox just before the
            tick that reads it, and not after the last tick of a run. So a network stopped at any
            tick and run on with the same input file reads every signal exactly once, and ends with
            the same bytes as one long run.
          </li>
          <li>
            A shard run alone takes the signals for its own nodes; shards run together each take
            theirs.
          </li>
        </ul>
        <H3>
          <Code>--record FILE</Code> and <Code>--record-outputs FILE</Code>: every tick, written
          down
        </H3>
        <DataTable
          head={[<>Option</>, <>Keeps, per node and tick</>, <>Bytes</>]}
          numeric={[2]}
          rows={[
            [
              <Code>--record FILE</Code>,
              <>The node's record as the tick left it: version byte and 16 info bytes.</>,
              <>17</>,
            ],
            [
              <Code>--record-outputs FILE</Code>,
              <>
                The node's <b>output</b> in the tick: the <Code>u32</Code> its <Code>node</Code>{' '}
                function returned, 0 for "sent nothing".
              </>,
              <>4</>,
            ],
          ]}
        />
        <P>
          Each appends to the new file <Code>FILE</Code>; a file that exists is never replaced, and
          both can be given in one run. <Code>--record-nodes FIRST..END</Code> keeps them to the
          nodes <Code>FIRST</Code> up to, not including, <Code>END</Code> (indices in the whole
          network, which must all be in the run); without it every node of the run is recorded. A
          recording is a 48-byte header and then one <b>frame</b> per tick: the bytes of each node
          of the range, in node order. All numbers are little-endian.
        </P>
        <DataTable
          head={[<>Offset</>, <>Size</>, <>Field</>]}
          numeric={[0, 1]}
          rows={[
            [
              <>0</>,
              <>8</>,
              <>
                ASCII <Code>spikkrec</Code>
              </>,
            ],
            [<>8</>, <>4</>, <>Version of this layout: 1</>],
            [<>12</>, <>4</>, <>Bytes per node: 17 (records) or 4 (outputs)</>],
            [<>16</>, <>8</>, <>The network id</>],
            [<>24</>, <>8</>, <>The first node of the range</>],
            [<>32</>, <>8</>, <>Nodes in the range</>],
            [<>40</>, <>8</>, <>The tick count the first frame was taken at</>],
          ]}
        />
        <ul>
          <li>
            Frame <i>k</i> holds the records at tick count <i>first + k</i>; the number of frames is{' '}
            <Code>(file length − 48) ÷ (bytes per node · nodes)</Code>.
          </li>
          <li>
            <b>An output lives for one tick.</b> The GPU keeps what <Code>node</Code> returned in a
            buffer of its own (<Ref to="host" />
            ), a word per node of the chunk, until the chunk's next tick. It is never part of a
            graph file and nothing in a tick reads it, so recording it changes no result.
          </li>
          <li>
            In the <Code>gpu</Code> tier recording reads the node records back from the GPU after
            every tick, which a run without it does once at the end.
          </li>
          <li>
            A run that fails leaves the frames it had written; a run stopped by Ctrl-C ends the
            recording with the tick it stopped at.
          </li>
        </ul>
        <H3>With replicas</H3>
        <P>
          A replica (<Ref to="replicas" />) takes the same three options, for its own shard.
        </P>
        <DataTable
          head={[<>Rule</>, <>Why</>]}
          rows={[
            [
              <>
                <b>
                  Every replica of the run gets the same <Code>--input</Code>, or none does.
                </b>{' '}
                Each prints a SHA-256 of its signals (the same for the same signals, whatever the
                order of the lines and the comments), and replicas compare it when they meet: one
                with other signals stops the run for everyone, with the reason.
              </>,
              <>
                A signal from outside changes what a node does, so replicas with different inputs
                would vote for different results.
              </>,
            ],
            [
              <>
                A replica adds the signals of the next tick at the barrier, after its vote and after
                it kept the result for the others, and takes them out again of what it writes to its
                file.
              </>,
              <>
                A vote covers what the shard's own edges sent, and a result taken from another
                replica is the same with or without inputs. A file never holds an input, at a
                checkpoint either, so a run in pieces reads every signal once.
              </>,
            ],
            [
              <>
                A recording starts with the first tick the replica completes in the run, and has a
                frame for every tick after it. If the replica goes on with a later tick's result of
                its group (it fell behind), the recording ends there, with a warning.
              </>,
              <>
                Frame <i>k</i> is always tick <i>first + k</i>: a recording has no gaps.
              </>,
            ],
            [
              <>
                The recording of outputs also ends with the first tick whose result the replica took
                from its group in place of computing it.
              </>,
              <>
                A result is the node records and what was sent, not the outputs. In a group larger
                than its quorum the first results win and the others are taken, so record outputs on
                a replica of a group that needs all its votes, or of a group of one.
              </>,
            ],
            [
              <>
                <Code>--record-nodes</Code> must lie inside the replica's shard; without it the
                whole shard is recorded.
              </>,
              <>A replica holds only its shard.</>,
            ],
          ]}
        />
      </Section>
      <Section id="together" title={title('together')} tags={['run']}>
        <P>
          Naming <b>every part</b> of a network (<Ref to="shards" />) runs the parts together in one
          process. The result is byte for byte what the whole network in one file gives; a test
          holds that.
        </P>
        <Pre lang="shell">{`spikke net.0of2.bin net.1of2.bin --ticks 100`}</Pre>
        <ol>
          <li>
            <b>Every part runs the tick.</b> An edge that leads to a node of its own part adds to
            that part's next inbox, as always.
          </li>
          <li>
            <b>What leads elsewhere goes to the outbox.</b> A signal to a node of another part is
            written to the sending part's <b>outbox</b> on the GPU: the receiver's position (a
            coordinate for each dimension), the channel and the amount. The outbox has room for
            every edge of a chunk, and the host empties it after every dispatch.
          </li>
          <li>
            <b>The barrier.</b> When all parts have run the tick, the host sums what each node was
            sent per channel, orders the sums by node and channel, and each part's{' '}
            <Code>deliver</Code> step adds them to its next inbox. Then the edits the nodes of every
            part asked for go to the part that holds each edge and are applied there, in the order
            of <Ref to="change" />. Then every part changes its lists: every change of destination
            of the tick goes to every part, each edge to add to the part that holds its destination
            (<Ref to="targets" />
            ).
          </li>
          <li>
            <b>Only then does the tick end</b> in every part: the inboxes swap.
          </li>
        </ol>
        <NetworkLab />
        <DataTable
          head={[<>Rule</>, <>Why</>]}
          rows={[
            [
              <>
                Every part must be named, of one network, at the same tick, created with the same
                model.
              </>,
              <>Otherwise the run is refused before it starts, with what is missing or differs.</>,
            ],
            [
              <>
                Each part keeps its own edgeTarget section with room for it to double and what a
                barrier holds of it, and gets an equal share of what those leave of the budgets; it
                is planned on its own (
                <Ref to="plan" />
                ), so the parts of one run can be in different tiers.
              </>,
              <>
                Signals cross between parts in every tick, so all of them are on the GPU's side of
                the run at once: their inboxes, and one chunk each.
              </>,
            ],
            [
              <>
                A part in the <Code>gpu</Code> or <Code>ram</Code> tier is only read until every
                tick has run. Then these files are overwritten, one after the other.
              </>,
              <>
                A run killed between two of those writes leaves the parts at different ticks, which
                the next run refuses.
              </>,
            ],
            [
              <>
                A part in the <Code>file</Code> tier is changed by every tick, a chunk at a time. It
                is marked "being written" before the first tick, with a warning, and made whole
                (inboxes, tick count, status) first of all when the ticks are done.
              </>,
              <>
                Its file is whole only between two ticks. A crash or a second Ctrl-C inside the run
                leaves every such part corrupted, and the message names them.
              </>,
            ],
            [
              <>Ctrl-C ends the run at a barrier.</>,
              <>
                All parts stop at the same tick (<Ref to="safety" />
                ).
              </>,
            ],
            [
              <>A part run alone still runs, with a warning.</>,
              <>
                What it sends to the other parts is lost, and it is sent nothing. When its edges
                move, the other parts' incoming lists stop matching them (<Ref to="targets" />
                ).
              </>,
            ],
          ]}
        />
        <P>
          To run each part in a process of its own, on this machine or others, and in several copies
          that check each other, see <Ref to="replicas" />.
        </P>
      </Section>
      <Section id="socket" title={title('socket')} tags={['run']}>
        <P>
          A network can talk to a program while it runs: the program sends signals into the{' '}
          <b>input nodes</b> and gets the outputs of the <b>output nodes</b> after every tick, over
          a WebSocket. The network file names them, and <Code>spikke run NETWORK</Code> of a file
          that lists no replicas runs every shard in one process, as{' '}
          <Code>spikke p0.bin p1.bin …</Code> does (<Ref to="together" />
          ), with the socket open.
        </P>
        <Pre lang="yaml">{`space: 64x64x16
edges: 3
shards: 2
inputs: [0..64, 100]          # a run FIRST..END (END not included), an index, or a list
outputs: [65000..65536, 7]    # in this order in every frame
socket: 127.0.0.1:9100        # this default if left out; port 0 takes any free one`}</Pre>
        <Pre lang="shell">{`spikke create net.yaml                 # net.0of2.bin and net.1of2.bin beside it
spikke run net.yaml --ticks 1000000    # prints: socket: ws://127.0.0.1:9100 (65 input …)`}</Pre>
        <H3>Nothing waits for the socket</H3>
        <ul>
          <li>
            Ticks run as fast as they do without it. A signal that arrives is added at the next tick
            that starts, like a line of <Code>--input</Code> (<Ref to="feeds" />) for that tick; one
            that arrives after the last tick began is lost. A program that has to answer every tick
            gets the time for it from a delay (<Ref to="delay" />
            ).
          </li>
          <li>
            After every tick the run reads the outputs back from the GPU (as{' '}
            <Code>--record-outputs</Code> does, in every tier) and makes their frame the newest. A
            client gets the newest frame each time it is ready for one: a slow client misses frames,
            never gets an old one, and holds up nothing, nor does one that stops reading.
          </li>
          <li>
            So a run with a socket can't be repeated: which tick a signal lands in depends on when
            it came. <b>A signal is never written to a file</b>, as with <Code>--input</Code>; what
            the nodes made of it is.
          </li>
          <li>
            Several clients may connect, up to 64: each gets every frame it keeps up with, and their
            signals add up.
          </li>
        </ul>
        <H3>The messages</H3>
        <P>Every message is JSON text, one a WebSocket message.</P>
        <DataTable
          head={[<>Who</>, <>Message</>, <>When</>]}
          rows={[
            [
              <>run</>,
              <Code>{`{"type":"hello","network":"…","tick":T,"channels":C,"inputs":[[0,64],[100,101]],"outputs":[[65000,65536],[7,8]]}`}</Code>,
              <>
                As a client connects: the network id, its tick count, the model's inbox values per
                node, and the nodes as <Code>[first, end]</Code> runs.
              </>,
            ],
            [
              <>run</>,
              <Code>{`{"type":"outputs","tick":T,"outputs":[0,1,…]}`}</Code>,
              <>
                After a tick: the output of each output node in the order the file names them (
                <Code>u32</Code>, what <Code>node</Code> returned, 0 for nothing), and{' '}
                <Code>T</Code> the network's tick count after that tick.
              </>,
            ],
            [
              <>client</>,
              <Code>{`{"signals":[[node, channel, amount], …]}`}</Code>,
              <>
                Any time: each amount (a 32-bit integer) is added to what the node reads on that
                channel in the next tick that starts.
              </>,
            ],
            [
              <>run</>,
              <Code>{`{"type":"error","error":"…"}`}</Code>,
              <>
                A message it can't take: not JSON, a node that isn't an input, a channel the model
                doesn't have, an amount past 32 bits. The whole message is dropped; the run goes on.
              </>,
            ],
          ]}
        />
        <Pre lang="python">{`# Python, with the websockets package
import json
from websockets.sync.client import connect

with connect("ws://127.0.0.1:9100") as socket:
    hello = json.loads(socket.recv())
    socket.send(json.dumps({"signals": [[0, 0, 100], [5, 0, -20]]}))
    while True:
        frame = json.loads(socket.recv())
        if frame["type"] == "outputs":
            print(frame["tick"], frame["outputs"])`}</Pre>
        <H3>Only this machine</H3>
        <ul>
          <li>
            A client can change what a network does, so the socket listens only on{' '}
            <Code>127.0.0.1</Code> or <Code>[::1]</Code>: another address in <Code>socket</Code> is
            refused. Machines reach each other only over the encrypted link (<Ref to="link" />
            ).
          </li>
          <li>
            A browser lets any page open a WebSocket to this machine, and says which page in{' '}
            <Code>Origin</Code>. The socket takes pages of <Code>localhost</Code>,{' '}
            <Code>127.0.0.1</Code> and <Code>[::1]</Code> (any port), and programs that send no{' '}
            <Code>Origin</Code>; a page of another site is refused, so a site you visit can't drive
            your network.
          </li>
          <li>
            Replicas (<Ref to="replicas" />) must all add a signal at the same tick to vote for the
            same result, which a live socket can't promise: a network file that lists replicas and
            has <Code>inputs</Code>, <Code>outputs</Code> or <Code>socket</Code> is refused. Give
            replicas their signals with <Code>--input</Code>.
          </li>
        </ul>
      </Section>
      <Section id="delay" title={title('delay')} tags={['run']}>
        <P>
          Ticks run as fast as the machine computes them. <Code>--delay MILLISECONDS</Code> makes a
          run wait that long before every tick, the first too: to watch a network tick by tick in
          the monitor (<Ref to="monitor" />
          ), or to give a program on the socket (<Ref to="socket" />) time to answer a tick before
          the next one starts. A network file says it with its <Code>delay</Code> key (
          <Ref to="netfile" />
          ). The flag wins over the file, and <Code>--delay 0</Code> runs a file that has a delay
          without it.
        </P>
        <Pre lang="shell">{`spikke g.bin --ticks 100 --delay 250     # at most four ticks a second
spikke run net.yaml --ticks 1000000      # net.yaml says: delay: 250`}</Pre>
        <ul>
          <li>
            <b>The results are the same.</b> The wait changes when a tick runs, never what it
            computes: a run with a delay leaves the bytes, and the digest, that the same run without
            one leaves.
          </li>
          <li>
            <b>The monitor is answered in the wait</b>, with the records as they are between two
            ticks, so every tick can be looked at for as long as the delay.
          </li>
          <li>
            <b>A client of the socket answers in the wait.</b> The outputs of a tick go out before
            the wait of the next tick begins, and what a client sends in that wait is read by the
            tick that follows it. So a client that answers within the delay answers every tick, in
            step. The first tick waits too: a client that connects in its wait can send signals for
            it.
          </li>
          <li>
            <b>A Ctrl-C ends the wait at once.</b> The tick it was before still runs, and the run
            ends with it, as it does with the tick a Ctrl-C comes in (<Ref to="safety" />
            ).
          </li>
          <li>
            <b>Replicas</b> (<Ref to="replicas" />) wait before every tick they compute in step with
            the run. A tick computed again, or computed from the log by a replica that is behind,
            doesn't wait, so that replica catches up. Give every replica the same delay with the
            network file: one that waits alone is a slow replica, which its group goes on without
            when the quorum allows. The delay is not part of what replicas must agree on, and a
            replica keeps the one it started with: a <Code>.next</Code> file doesn't change it.
          </li>
        </ul>
      </Section>
      <Section id="replicas" title={title('replicas')} tags={['run']}>
        <P>
          The shards of a network can each run in a process of their own, on one machine or on
          several, and a shard can run in several processes at once. One such process is a{' '}
          <b>replica</b>: it holds one whole shard file and computes every tick of it (
          <Code>commands/replica/</Code>). Replicas talk only over the encrypted link (
          <Ref to="link" />
          ), question by question, over connections that are kept between questions.
        </P>
        <Pre lang="shell">{`spikke key new 0a.key                         # once per replica; prints the public key for the network file
spikke create net.yaml --shard 0              # this machine's shard file, once
spikke run net.yaml --shard 0 --ticks 1000    # each replica in its own terminal,
spikke run net.yaml --shard 1 --ticks 1000    # or on its own machine`}</Pre>
        <P>
          The run is described by the <b>network file</b> (<Ref to="netfile" />
          ), the same file for every replica of a run; replicas compare its hash when they meet. A
          replica is found in it by the key of <Code>--identity</Code>, by{' '}
          <Code>--replica NAME</Code>, or as the only replica of <Code>--shard K</Code>, and takes
          its key pair, its shard file, its adapter and its budgets from its entry there unless the
          command line gives them. It listens on its address, or on its <Code>listen</Code> (or{' '}
          <Code>--listen ADDRESS</Code>) for a machine behind a forwarded port.
        </P>
        <P>
          Copies of one shard file are the replicas of that shard, and they needn't be on one
          machine: a shard with three replicas on three machines goes on when one of them is down or
          wrong. The shards needn't be of one size either: the file gives each its nodes, so a fast
          machine can hold more of the network than a slow one.
        </P>
        <Pre lang="yaml">{`network: 0000000000000abc     # the network id of the shard files; follows from the file if left out
space: 64x64x16
edges: 3
shards:
  - nodes: 40000            # shard 0, on the faster machines
  - quorum: 1                 # shard 1 takes the rest, with a quorum of its own
quorum: 2                     # equal results that commit a tick; 1 if left out
checkpoint: 1000              # ticks between writes of the files; only at the end if left out
log: 200                      # ticks whose votes and signals are kept for a replica that rejoins; 4 if left out
retries: 1                    # times a tick without a quorum is computed again; 0 if left out
replicas:
  - name: 0a
    shard: 0
    address: fra.example.net:7000
    key: ed25519:…
  - name: 0b
    shard: 0
    address: iad.example.net:7000
    key: ed25519:…
  - name: 0c
    shard: 0
    address: partner.example.org:7000
    key: ed25519:…
  - name: 1a
    shard: 1
    address: fra.example.net:7001
    key: ed25519:…`}</Pre>
        <H3>One tick</H3>
        <ol>
          <li>
            <b>Compute.</b> Every replica of a shard runs the tick on the same state.
          </li>
          <li>
            <b>Vote.</b> A replica that finished signs a vote with its key: the digest of its
            result. The result is five things: the batch to every shard, its own included (below, by
            SHA-256), the node records after the tick, what the shard's own edges sent, the edge
            records as their own results left them, for every model, and the shard's lists of
            incoming edges as the tick began. Three are sums the GPU computes during the tick (
            <Ref to="shader" />
            ), so no record has to come back to the host for a vote; the host computes the lists'
            words (<Ref to="targets" />
            ).
          </li>
          <li>
            <b>Commit.</b> A tick of a shard is committed when as many of its replicas as the
            shard's <b>quorum</b> voted for the same digest. Every replica counts the votes itself:
            there is no coordinator.
          </li>
          <li>
            <b>Barrier.</b> A replica waits until the tick of every other shard is committed, takes
            the batch each of them sent its shard from any replica that holds it, checks it against
            the committed vote, delivers the signals, applies the edits (those of its own batch
            too), changes its lists by the batches' changes of destination and edges to add, and
            only then ends the tick.
          </li>
        </ol>
        <P>
          A <b>batch</b> is what one shard's tick sends another, in four sections, each a{' '}
          <Code>u32</Code> LE count and its records of a fixed size:
        </P>
        <DataTable
          head={[<>Section</>, <>A record</>, <>Which, in what order</>]}
          rows={[
            [
              <>signals</>,
              <>12 bytes: the receiver's index in its file, the channel and the sum.</>,
              <>Those to the receiving shard, by node and channel.</>,
            ],
            [
              <>edits</>,
              <>
                38 bytes: the source and the requester as <Code>u64</Code>, the index and{' '}
                <Code>k</Code> as <Code>u32</Code>, the flags, the 5 info bytes and the destination
                as a <Code>u64</Code>; what an edit doesn't set is zeros.
              </>,
              <>
                Those of the receiving shard's edges, in the order they are applied (
                <Ref to="change" />
                ).
              </>,
            ],
            [
              <>changes of destination</>,
              <>
                33 bytes: the source as a <Code>u64</Code>, the index as a <Code>u32</Code>, a flag
                (an edit made it), the requester as a <Code>u64</Code> and <Code>k</Code> as a{' '}
                <Code>u32</Code> (zeros for an edge's own result), and the destination as a{' '}
                <Code>u64</Code>.
              </>,
              <>
                Every one the sending shard's tick made, its own edges' results and the destinations
                its nodes' edits set, sorted: the same to every shard (
                <Ref to="targets" />
                ).
              </>,
            ],
            [
              <>edges to add</>,
              <>
                16 bytes: the source and the destination as <Code>u64</Code>.
              </>,
              <>
                Those its nodes asked for with <Code>connect</Code> that lead into the receiving
                shard, sorted.
              </>,
            ],
          ]}
        />
        <P>
          Indices are in the space, but for a signal's receiver. A shard's batch to itself holds the
          edits of its own edges. So every edit, move and edge to add is voted on, by the shard
          whose tick made it, and the same tick gives the same bytes whatever order the GPU produced
          them in. A batch whose sections aren't whole records is refused, and so is a change or an
          edge to add that its shard can't have made.
        </P>
        <P>
          Edits are applied, and the lists changed, at <i>every</i> barrier: live, after taking a
          result, when computing a tick from the log, and in <Code>spikke sync</Code>, always after
          the signals, edits first, and before the tick ends. A vote, and a result a replica serves
          or takes, is the state from <i>before</i> the barrier: the replica that takes it applies
          the committed batches itself.
        </P>
        <P>
          So the shards in their processes give byte for byte what the whole network in one file
          gives; tests hold that for one replica per shard, for a slow replica, and for one that
          lies.
        </P>
        <ReplicaLab />
        <DataTable
          head={[<>Case</>, <>What happens</>]}
          rows={[
            [
              <>Quorum 1</>,
              <>
                The first result wins: the first replica to finish commits the tick. For your own
                machines and partners who never change a result.
              </>,
            ],
            [
              <>Quorum 2 or more</>,
              <>
                A result counts only when that many replicas got the same one. A wrong or forged
                result needs that many replicas lying in the same way.
              </>,
            ],
            [
              <>A replica finds the tick committed before it computed it</>,
              <>
                It stops computing it, takes the result from a replica of its group, checks it
                against the committed digest and goes on from there.
              </>,
            ],
            [
              <>A replica voted something else than what was committed</>,
              <>
                It is told so, and takes the committed result: only the blocks that differ from its
                own (below).
              </>,
            ],
            [
              <>Every replica of a shard voted and no quorum agrees</>,
              <>
                With <Code>retries</Code> in the network file, every replica of the shard computes
                the tick again from the records before it (below). Without, or when the last attempt
                gives no quorum either, the tick can never be committed: every replica stops with
                the votes it holds, and no file is written. While replicas are only missing, the
                others wait.
              </>,
            ],
            [
              <>A replica joins a run whose other replicas are ticks ahead</>,
              <>
                It computes the ticks it missed itself, from the log of the others (below). When the
                log doesn't reach back to its tick, it takes the group's latest result.
              </>,
            ],
            [
              <>One replica signs two results for a tick, or two results have a quorum each</>,
              <>The run stops and prints the signed votes as evidence.</>,
            ],
          ]}
        />
        <QuorumLab />
        <H3>Taking a result: only the blocks that differ</H3>
        <P>
          The digest of a tick is made of sums per block of 1024 nodes (<Ref to="shader" />
          ), so two results can be compared block by block without their records. A replica that
          takes a result while it holds one of its own (it computed the tick, and its vote lost)
          asks for the other replica's digest words first, checks that they are the ones the
          committed vote names, and then asks only for the bytes of the blocks whose words differ
          from its own: node records, inboxes and edges, each on its own. The lists come whole, as
          the edgeTarget section (one block's lists are spread over the heap), and only when the
          ones it holds aren't the committed ones; they are checked as a section and against the
          vote's words. Their length comes first, the section's free pointer, and lists longer than
          the run has room for (its section, the room and what its barriers may append past it; for{' '}
          <Code>spikke sync</Code> the default RAM budget) are never downloaded: when no replica
          gives the committed lists within that, the run ends as lists that outgrow their room end
          it (<Ref to="targets" />
          ). What it ends up with is checked whole against the committed vote, as any result taken;
          if that fails, it takes the whole result.
        </P>
        <ul>
          <li>
            A replica keeps the result of a tick for the others when one of its group voted for
            another result, so the one that lost finds a result of the <i>same</i> tick to compare
            with. Against a later tick far more blocks differ: every node that changed since.
          </li>
          <li>
            A replica that joins with only its file, or runs <Code>spikke sync</Code>, holds no
            result to compare and takes the whole one.
          </li>
          <li>
            The line a replica prints when it ends says how much came:{' '}
            <Code>
              1 result(s) taken from other replicas (5.7 KB of their 7.0 KB over the link)
            </Code>
            .
          </li>
        </ul>
        <H3>Computing a tick again</H3>
        <P>
          <Code>retries: N</Code> in the network file (0 to 8, 0 if left out) lets a shard get past
          a one-off fault: a result that came out wrong once on one machine. Every vote carries the{' '}
          <b>attempt</b> it is of, signed with the rest. Attempt 0 counts first. It is <i>dead</i>{' '}
          when its votes can't give a quorum any more: the largest group of equal votes, plus every
          replica that hasn't voted, is smaller than the quorum. Then every replica of the shard
          puts back the records the tick started from, computes it again and votes as attempt 1, and
          so on up to <Code>N</Code>.
        </P>
        <ul>
          <li>
            A dead attempt stays dead and a committed one stays committed whatever votes come later,
            so every replica that holds the same votes counts the same attempt. A vote for a later
            attempt doesn't count while an earlier one can still commit.
          </li>
          <li>
            One vote per replica and attempt: two different ones for the same attempt are evidence
            and stop the run, as before.
          </li>
          <li>
            The cost: with <Code>retries</Code> set, a replica copies its node records and edges
            before every tick, which also means reading the node records back from the GPU every
            tick when the shard is one chunk.
          </li>
          <li>
            It clears faults, not differences that come back: replicas whose GPUs disagree on the
            model's arithmetic disagree again, and the run stops after the last attempt.
          </li>
        </ul>
        <H3>The log, and rejoining from it</H3>
        <P>
          Every replica keeps the votes of every shard, and the batches between shards (and to its
          own shard) it sent or took, for the last <Code>log</Code> ticks it completed (4 if the
          network file says nothing). That is all a replica of the same shard needs to compute those
          ticks itself. A replica that joins a run under way, with a file that is some ticks behind,
          does so: for each tick it missed it asks for the committed votes, computes the tick,
          compares its result with the committed one, and takes the signals of the other shards as
          at any barrier, checked against their votes. It waits for nobody, so it catches up as fast
          as it computes.
        </P>
        <ul>
          <li>
            When the log doesn't reach back to the replica's tick, or its result of a missed tick
            isn't the committed one, it takes the group's latest result instead, as before.
          </li>
          <li>
            It stays in this mode until it reaches a tick the others haven't committed yet. After
            that it is a replica like the others; one that is merely slower than its group still
            takes the group's result of a tick committed before it got there, when a replica of the
            group holds it. A replica keeps a result only when one asked for it before its next tick
            was committed, so none may: then the slower one computes the tick from the log too. Its
            group may be waiting for its vote on a later tick, which the others disagree on (a
            fault, a lie): taking nothing and waiting would stop the run.
          </li>
          <li>
            The cost of a long log is memory: the batches of that many ticks, in every replica. A
            log as long as the checkpoint interval lets a replica restart from its last written file
            without taking any state.
          </li>
          <li>
            A replica says when it starts (
            <Code>behind the others: computing the ticks from 4 from the log</Code>, on stderr and
            among the events), and the closing line counts them:{' '}
            <Code>6 tick(s) computed from the log</Code>.
          </li>
        </ul>
        <H3>A replica whose shard doesn't fit in RAM</H3>
        <P>
          A replica plans like any run (<Ref to="plan" />
          ). In the <Code>gpu</Code> and <Code>ram</Code> tiers it holds its shard in memory and
          writes its file only at barriers. When the shard doesn't fit the RAM budget it runs in the{' '}
          <Code>file</Code> tier, and three things are different:
        </P>
        <DataTable
          head={[<>What</>, <>In the file tier</>]}
          rows={[
            [
              <>The file</>,
              <>
                Every tick reads it and writes it back, chunk by chunk, so it is marked "being
                written" from the first tick on. A write at a barrier (a checkpoint, the end of the
                run, the tick a Ctrl-C stopped at) adds the inboxes and the tick count and marks it
                complete; the next tick marks it again. A replica that stops in between leaves its
                file "being written", and <Code>spikke sync</Code> repairs it.
              </>,
            ],
            [
              <>A result another replica asks for</>,
              <>
                Is a copy of the node records, edges and lists in a file beside the shard, made at
                the barrier when somebody asked or disagreed. The copy has no name, so it is gone
                with the run, and it needs that much free disk space; if it can't be made, the
                replica says so and keeps none.
              </>,
            ],
            [
              <>A result it takes</>,
              <>
                Goes straight into its file, the blocks that differ or all of them, and is then read
                back and compared with the digest words the committed votes name. Until that check
                passes, the file holds nothing the replica goes on from.
              </>,
            ],
            [
              <>The monitor</>,
              <>Shows its state and its traffic, not its records, as for any run in this tier.</>,
            ],
            [
              <>
                <Code>retries</Code>
              </>,
              <>
                Refused: computing a tick again needs the records before it, which this tier has no
                room for.
              </>,
            ],
          ]}
        />
        <H3>Changing the replicas while the run goes on</H3>
        <P>
          A run can go on with another network file from a tick on: more replicas, fewer, other
          quorums, another checkpoint interval. The new file is an ordinary network file with one
          more key, <Code>from: TICK</Code>, the tick count it holds from. It reaches a running
          replica as the file <Code>NETWORK.next</Code> beside the network file the replica was
          started with (<Code>net.yaml.next</Code> beside <Code>net.yaml</Code>), and in no other
          way: nothing that comes over the link, and no request of the monitor, can change who takes
          part in a run. Whoever can write that file on a machine is whoever started the replica
          there.
        </P>
        <Pre lang="yaml">{`# net.yaml.next, on every machine of the run
network: 0000000000000abc
space: 64x64x16
edges: 3
shards:
  - nodes: 40000
    quorum: 2
  - {}
log: 200
from: 5000                    # holds from tick count 5000
replicas:
  - name: 0a
    shard: 0
    address: fra.example.net:7000
    key: ed25519:…
  - name: 0b                  # new
    shard: 0
    address: iad.example.net:7000
    key: ed25519:…
  - name: 1a
    shard: 1
    address: fra.example.net:7001
    key: ed25519:…`}</Pre>
        <ol>
          <li>
            Between two ticks a replica looks for the file. One it can follow it shows in its
            status; one it can't it refuses on stderr, once, with the reason (another network,
            space, edge count or split into shards, no <Code>from</Code> key, a tick it is past
            already, another name, shard or address for itself, <Code>retries</Code> for a replica
            in the file tier).
          </li>
          <li>
            When its tick count reaches <Code>from</Code>, it starts no tick until every replica
            that is in both files shows the same next file. So no tick is ever computed under two
            network files. A replica that wasn't given the file holds the others up, and they say
            which one every ten seconds.
          </li>
          <li>
            Then it replaces the network file and the link in one step: from that tick on it accepts
            the keys of the new file and counts its quorums.
          </li>
          <li>
            A replica the new file doesn't list writes its file and ends:{' '}
            <Code>it leaves the run</Code>.
          </li>
          <li>
            A new replica is started with the new file (
            <Code>spikke run net.yaml.next --replica 0b</Code>
            ). A network file with a <Code>from</Code> key starts no run of its own: the replica
            waits until the others have changed over, and joins like any late replica. Its shard
            file has the same default name as under <Code>net.yaml</Code>.
          </li>
        </ol>
        <ul>
          <li>
            Ticks from before <Code>from</Code> are still judged by the network file that held then:
            its replicas, its quorums. A running replica remembers it. A new replica finds it as the
            file beside its own without <Code>.next</Code>, so give it both, as every other machine
            has them; with only the new one it can't check a result from before the change.
          </li>
          <li>
            Every replica keeps the result of the last tick under the old file for the ones that
            join, so a new replica whose vote the new quorum needs (2 of 2, say) can take that
            result, compute tick <Code>from</Code> and vote. The run waits for it at that tick.
          </li>
          <li>
            The network can't change: its id, its space, its edges per node and the nodes of every
            shard stay as they are. Those are other files.
          </li>
          <li>
            For the next start of the run, use the new file as the network file; the{' '}
            <Code>from</Code> key may stay.
          </li>
        </ul>
        <H3>Replicas that can't reach each other</H3>
        <P>
          Two replicas of a run needn't have a connection between them, as long as other replicas
          lead from one to the other. A replica whose question to another gets no answer (the peer
          counts as down for a second, as always) asks each of the others to pass it on:
        </P>
        <div className="parts">
          <div className="t0">
            <code>GET</code>
          </div>
          <div className="t2">
            <code>/replica/relay/1a</code>
            <small>asked of 2a</small>
          </div>
          <div className="t1">
            <code>/replica/batch?tick=7&amp;from=1&amp;to=0&amp;offset=0&amp;length=4096</code>
            <small>the question for 1a, as it would be asked directly</small>
          </div>
        </div>
        <ul>
          <li>
            <b>One hop, if it can.</b> The replica that is asked sends the question to the one it is
            for over its own connection and gives back the answer as it came. Only a question of a
            replica (<Code>/replica/…</Code>) is passed on.
          </li>
          <li>
            <b>More hops, if it must.</b> A relay that can't reach the replica either passes the
            question on to a replica it hasn't been to, with where it has been in the question:
            <div className="parts">
              <div className="t0">
                <code>GET</code>
              </div>
              <div className="t2">
                <code>/replica/relay/2a</code>
                <small>for 2a</small>
              </div>
              <div className="t3">
                <code>/via/0a,0b</code>
                <small>asked by 0a, passed on by 0b: not to them again</small>
              </div>
              <div className="t1">
                <code>/replica/batch?tick=7&amp;…</code>
                <small>the question</small>
              </div>
            </div>
            A relay never sends a question to a replica on that list, so it can't go in circles, and
            at most <b>three</b> replicas pass one question on (<Code>MAX_RELAYS</Code>): the list
            is only what the senders say, and the count bounds the way whatever it says. A way that
            needs more hops is not looked for.
          </li>
          <li>
            <b>Nothing more is believed.</b> A relay is a replica of the run, so it could ask and
            answer all of this itself. What counts is checked as always: votes are signed by the
            replica that cast them, and batches and results are compared with the committed votes. A
            relay can say about another replica (its tick, a stop) only what it could say about
            itself.
          </li>
          <li>
            <b>Which relay.</b> The one that reached the replica last is asked first, then the
            others in the network file's order. When none reaches it, no relay is tried for a
            second: the replica is down, not cut off. A relay tries the replica itself first, then
            the others in the network file's order; one that found no way to a replica answers 502
            for it for a second without trying. A direct question is tried again every second, and
            the relay is dropped when it gets through.
          </li>
          <li>
            <b>Votes</b> are pushed only directly; a replica that is cut off from the voter gets
            them when it asks for the votes of a tick, four times a second while it waits, through a
            relay like any question.
          </li>
          <li>
            <b>What it costs.</b> Every question to that replica takes a connection's worth of time
            and bandwidth for each hop, results included. The run's summary counts both sides: "N
            question(s) asked through other replicas and M passed on for them, K of those to a
            replica that passed them on", and the monitor's events name the relay when it changes.
          </li>
        </ul>
        <H3>Start, stop and the files</H3>
        <P>
          A run starts when every shard has its quorum of replicas at the same tick; it waits up to
          10 seconds for replicas that aren't up yet. A replica started later joins: it takes the
          result of the latest committed tick from its group, or computes the ticks it missed from
          the log (above). Every replica writes its file in place when the run ends and every{' '}
          <Code>checkpoint</Code> ticks, always at a barrier and with the status flag set first (
          <Ref to="safety" />
          ).
        </P>
        <P>
          <b>Ctrl-C</b> on one replica stops all of them after the same tick: it asks every replica
          to hold, takes the furthest tick any of them is in, and makes that the last one. So the
          files of a network always end at one tick. A second Ctrl-C quits at once, as everywhere.
          Lists that outgrow the room a replica's run planned for them stop every replica the same
          way (<Ref to="targets" />
          ).
        </P>
        <P>
          <Code>spikke sync NETWORK</Code> (with <Code>--shard</Code>, <Code>--replica</Code> or{' '}
          <Code>--identity</Code>, as <Code>run</Code>) brings a shard file, also one left "being
          written", to the latest committed tick of a run under way without computing: node records,
          edges, inboxes and lists come from the replicas of its shard and are checked against their
          votes, and the edits and list changes of the committed batches are applied to the file as
          at any barrier.
        </P>
        <P>
          The shard needn't fit in RAM: the records go from the link into the file a piece (4 MiB)
          at a time, and the file is then read back and its digest words compared with those the
          committed votes name. Only the inboxes and the digest words are held in memory. So the
          file is as it was until a replica is found that holds a committed result ("unchanged" in
          every message before that), and "being written" from then until it holds one whole: a sync
          that is interrupted, or that loses its replicas half-way, says so, and running it again
          finishes the job. If the result is in the file but another shard's batch for that tick
          can't be had any more, the next try takes a newer result, and of it only the blocks that
          differ.
        </P>
        <Soft>
          Limits of what is built: a replica that falls more than <Code>log</Code> ticks behind a
          group that holds no result for it can't go on, and stops after waiting; a run killed while
          its files are written can leave shards at different ticks, and a shard with no file at the
          latest tick can't be restored from the others.
        </Soft>
      </Section>
      <Section id="balance" title={title('balance')} tags={['run']}>
        <P>
          Shards are of any size (<Ref to="shards" />) because machines differ, and a run of
          replicas says when the sizes don't fit the machines. Every replica judges itself, from its
          own clock, and says what it finds as a warning: on its standard error and in its events,
          which the monitor's page lists (<Ref to="monitor" />
          ). It is advice only. Measuring only reads the clock: it changes no tick, no vote and
          nothing a replica waits for, and the shards of a network keep their sizes while it runs.
        </P>
        <H3>What a replica measures</H3>
        <P>
          For each tick it computes <b>in step</b> with the run, counted from the moment the tick
          could begin, which is when the tick before was committed for every shard as this replica
          saw it:
        </P>
        <ul>
          <li>when it cast its own vote;</li>
          <li>
            when the vote of each other replica for the committed result first reached it, for the
            replicas of every shard;
          </li>
          <li>
            when the tick of each shard was first committed here (a quorum of equal votes held), its
            own shard included;
          </li>
          <li>
            how long it then waited: from its own vote until every shard's tick was committed, and
            which shard was committed last.
          </li>
        </ul>
        <P>
          A tick is in step when the replica computed it as its first attempt right after the
          barrier of the tick before, which it had computed the same way. The first tick of a run, a
          tick computed from the log or computed again, and a tick whose result was taken from the
          group are not in step: they say how the replica caught up, not how fast it is. A replica's
          barrier is part of its tick, as it is of everyone's. The moments are those of its own
          clock, so the time of another replica's vote includes the link's delay.
        </P>
        <P>
          It keeps the last 100 such ticks and says nothing before it has 100. The typical value of
          a measure is its median over them, so a checkpoint or one slow tick doesn't count.
        </P>
        <H3>What it finds</H3>
        <DataTable
          head={[<>Finding</>, <>When</>, <>What it says</>]}
          rows={[
            [
              <b>Its shard holds the network back</b>,
              <>
                There are two shards or more, and its shard's typical time to be committed is more
                than a quarter above the average of the other shards' typical times.
              </>,
              <>
                The shard should hold fewer nodes, with a size for every shard. On a shard of
                several replicas also this replica's own time to vote: the reader sees whether the
                shard is too large or one machine slow.
              </>,
            ],
            [
              <b>Its shard waits for the others</b>,
              <>
                Its typical wait is more than a third of the typical time until every shard is
                committed, and in more than half of the ticks the shard committed last was another
                one.
              </>,
              <>The shard could hold more nodes, with a size for every shard.</>,
            ],
            [
              <b>It is slower than the other replicas of its shard</b>,
              <>
                Its shard has two replicas or more, and its typical time to vote is more than a
                quarter above the average of the others' typical times as it saw their votes arrive.
                Also when more than half of the last 100 ticks of the run were committed for its
                shard before its own vote or without it: here every tick counts, in step or not, and
                so does each tick that a result taken from the group skipped. The ticks a replica
                catches up on after it was away don't count.
              </>,
              <>This machine is slow for the shard: the shard's size is not the cause.</>,
            ],
          ]}
        />
        <Pre>{`WARNING: shard 1 holds the network back: its ticks take 212 ms, the other shards'
95 ms on average (last 100 ticks). It should hold fewer nodes. Sizes that would
even the ticks: shard 0 31400, shard 1 9300, shard 2 24836 (now 20000, 20000, 25536).

WARNING: shard 2 waited for the other shards 61% of the time (last 100 ticks): it
could hold more nodes. Sizes that would even the ticks: shard 0 31400, shard 1 9300,
shard 2 24836 (now 20000, 20000, 25536).

WARNING: replica 1b is slower than the other replicas of shard 1: its ticks take
212 ms, theirs 90 ms on average (last 100 ticks), and 64 of them were committed
without it. This machine is slow for the shard: the shard's size is not the cause.`}</Pre>
        <P>Each is one line on the replica's standard error, broken here to fit the page.</P>
        <H3>The suggested sizes</H3>
        <P>
          A shard's speed is its node count divided by its typical time to be committed. The
          suggested sizes share out the nodes of the space in proportion to the speeds, in whole
          nodes that add up to the space, at least one for each shard. A warning lists them for up
          to 16 shards, and past that only the size of the replica's own shard.
        </P>
        <P>They are an estimate, for three reasons:</P>
        <ul>
          <li>
            Each replica's times are from its own clock and include the link's delay, so two
            replicas of one run suggest somewhat different sizes.
          </li>
          <li>
            A tick's time is not in proportion to its nodes: a dispatch and a barrier cost the same
            for few nodes as for many, and a shard that moves to another tier (
            <Ref to="plan" />) changes speed at once.
          </li>
          <li>
            A replica that waits may wait for the link and not for a shard. In a balanced network
            whose ticks are shorter than about twice the link's delay, every replica says that its
            shard waits. It does, and no sizes change that.
          </li>
        </ul>
        <H3>When it says so, and what to do</H3>
        <P>
          A finding is told when it first holds, and again when the number it leads with differs by
          more than a tenth from what was last told: the suggested size of the replica's own shard,
          or for a slower replica the ratio of the two times. A slower replica that has only the
          count of ticks committed without it says so once. What holds when the run ends is said
          again after the closing summary. A finding that stops holding is not announced. When the
          run goes on with another network file (<Ref to="replicas" />
          ), what was measured and told is forgotten, since the replicas or the quorums changed.
        </P>
        <P>
          Nothing is rebalanced: a run keeps the nodes of every shard, and a <Code>.next</Code> file
          can't change them. To act on the sizes, write them into <Code>shards</Code> of the network
          file (<Ref to="netfile" />) and create the network again with{' '}
          <Code>spikke create NETWORK</Code>. That is a new network, from tick 0: a network that
          exists isn't split again. A slower replica needs a faster machine, or leaves the run with
          a <Code>.next</Code> file that doesn't list it.
        </P>
        <Soft>
          Only a run of replicas measures itself: one file, or shards run together in one process (
          <Ref to="together" />
          ), has one clock and nothing to compare. In the code the rules are pure (
          <Code>rust/src/domain/balance/</Code>: the window, the three findings, the sizes, the
          texts), and a replica records the moments where votes enter its tally (
          <Code>Shared::count</Code>, <Code>shared/seen.rs</Code>) and takes a tick's sample at the
          end of its barrier (<Code>main_thread/balance.rs</Code>).
        </Soft>
      </Section>
    </>
  );
}
