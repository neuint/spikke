import { Code, DataTable, H3, P, Pre, Section, Soft } from '../../../components';
import { FlowLab } from '../labs/FlowLab';
import { PlannerLab } from '../labs/PlannerLab';
import { title } from './nav';
import { Ref } from './Ref';

/** The sections under "A run" in the list on the left. */
export function Run() {
  return (
    <>
      <Section id="plan" title={title('plan')} tags={['built', 'run']}>
        <P>
          A graph may be larger than GPU memory, and larger than RAM. Before touching anything,
          spikke decides (<Code>plan.rs</Code>, pure arithmetic) where the data lives during the run
          and how many neurons go through the GPU at a time. A <b>chunk</b> is a run of consecutive
          neurons with all their synapses.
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
          The chunk size is the smallest of four bounds, then rounded down to a multiple of 4
          neurons (<Ref to="words" /> says why 4):
        </P>
        <PlannerLab />
        <H3>The rules, exactly</H3>
        <ul>
          <li>
            <b>Bytes per neuron</b>: <Code>17 + S · EDGES</Code>, where <Code>S = 6 + 2·D</Code> is
            the synapse record size for the space's <Code>D</Code> dimensions.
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
            buffer, and 4 GiB − 4 (the shader indexes bytes with 32-bit numbers). The neuron buffer
            and the synapse buffer must each fit under it.
          </li>
          <li>
            <b>Host copies per chunk</b>: 2 (the chunk and the read-back), plus 1 in the file tier
            (the chunk read from the file), plus 1 on shared memory (the GPU's copy is RAM too).
          </li>
          <li>
            <b>ram or gpu tier</b> if{' '}
            <Code>graph bytes + chunk · copies · bytes per neuron ≤ RAM budget</Code>; it is the{' '}
            <b>gpu</b> tier when the chunk is the whole graph. Otherwise the <b>file</b> tier.
          </li>
          <li>
            A budget too small for even one neuron is an error that says which budget and how much
            one neuron needs.
          </li>
          <li>
            <b>The inboxes come on top.</b> The budgets are for the chunks. The inboxes of the whole
            file (<Code>4 · CHANNELS</Code> bytes per neuron) stay on the GPU twice and in RAM once,
            whatever the tier (<Ref to="tick" />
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
          runs it and writes its neurons back. The budgets exist mainly to force the{' '}
          <Code>ram</Code> and <Code>file</Code> tiers in tests and to hold back on large machines.
        </P>
      </Section>
      <Section id="flow" title={title('flow')} tags={['built', 'run']}>
        <P>
          There are two commands that run a job (create a new file, or run ticks of an existing one
          in place) and two ways the data moves (through RAM as a whole, or streamed from the file).
          That makes four flows. They differ in <b>when the file is first written</b>, and that
          decides what an interruption costs.
        </P>
        <FlowLab />
        <P>
          Host reads and writes inside a chunk go in slices of 64 MiB, so progress bars move and
          Ctrl-C is noticed quickly even when a chunk is many gigabytes. Each chunk's neuron bytes
          and synapse bytes are two separate ranges of the file: the neuron range in the neuron
          section and the matching range in the synapse section.
        </P>
      </Section>
      <Section id="safety" title={title('safety')} tags={['built', 'run']}>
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
            free space is less than the file's size, unless you pass <Code>--allow-low-disk</Code>.
            The reason: on APFS, blocks shared with a snapshot (Time Machine takes local snapshots
            by itself) or with a cloned copy get new blocks when overwritten, so the disk could fill
            midway and leave the file corrupted, and spikke can't cheaply tell whether snapshots
            exist.
          </li>
          <li>
            <b>Never overwrite by accident.</b> Creating refuses a path that exists. Processing in
            place prints a warning that the file is being overwritten before it starts.
          </li>
          <li>
            <b>The GPU is checked.</b> After every chunk the host compares every version byte with
            what it was before plus one. A mismatch stops the run with the record's number.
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
      <Section id="feeds" title={title('feeds')} tags={['built', 'run']}>
        <P>
          Two options connect a run to the outside: <Code>--input</Code> feeds signals in, and{' '}
          <Code>--record</Code> writes down what the neurons hold after every tick. Both work when
          one process runs ticks (one file, or shards together), in every tier. A run of replicas
          takes neither yet.
        </P>
        <H3>
          <Code>--input FILE</Code>: signals from outside
        </H3>
        <P>The file is text, one signal per line:</P>
        <Pre>{`# TICK NODE CHANNEL AMOUNT
0 5 0 100       # node 5 reads 100 more on channel 0 in the first tick of a new file
2 700 0 -9`}</Pre>
        <DataTable
          head={[<>Field</>, <>Means</>]}
          rows={[
            [
              <Code>TICK</Code>,
              <>
                The tick count of the network at which the neuron reads the signal (
                <Ref to="tick" />
                ). A new file is at 0, so <Code>0</Code> is read in its first tick.
              </>,
            ],
            [
              <Code>NODE</Code>,
              <>The neuron's index in the whole network, not in a shard's file.</>,
            ],
            [<Code>CHANNEL</Code>, <>One of the model's inbox values, from 0.</>],
            [
              <Code>AMOUNT</Code>,
              <>
                A 32-bit integer, added to what the neuron's incoming synapses sent on that channel.
              </>,
            ],
          ]}
        />
        <ul>
          <li>
            Empty lines and what follows a <Code>#</Code> are skipped. Lines may be in any order,
            and several may name the same neuron, channel and tick: they add up.
          </li>
          <li>
            A line that isn't a signal of this network (a neuron or channel it doesn't have, a
            number that isn't one) stops the run before anything is touched, with the line's number.
          </li>
          <li>
            <b>An input is never kept in a file.</b> The run adds it to the inbox just before the
            tick that reads it, and not after the last tick of a run. So a network stopped at any
            tick and run on with the same input file reads every signal exactly once, and ends with
            the same bytes as one long run.
          </li>
          <li>
            A shard run alone takes the signals for its own neurons; shards run together each take
            theirs.
          </li>
        </ul>
        <H3>
          <Code>--record FILE</Code>: the neurons after every tick
        </H3>
        <P>
          Appends the neuron records after every tick to the new file <Code>FILE</Code>; a file that
          exists is never replaced. <Code>--record-nodes FIRST..END</Code> keeps it to the neurons{' '}
          <Code>FIRST</Code> up to, not including, <Code>END</Code> (indices in the whole network,
          which must all be in the run); without it every neuron of the run is recorded. A recording
          is a 48-byte header and then one <b>frame</b> per tick: 17 bytes for each neuron of the
          range, in neuron order. All numbers are little-endian.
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
            [<>12</>, <>4</>, <>Bytes of a neuron record: 17</>],
            [<>16</>, <>8</>, <>The network id</>],
            [<>24</>, <>8</>, <>The first neuron of the range</>],
            [<>32</>, <>8</>, <>Neurons in the range</>],
            [<>40</>, <>8</>, <>The tick count the first frame was taken at</>],
          ]}
        />
        <ul>
          <li>
            Frame <i>k</i> holds the records at tick count <i>first + k</i>; the number of frames is{' '}
            <Code>(file length − 48) ÷ (17 · neurons)</Code>.
          </li>
          <li>
            <b>A tick doesn't keep outputs.</b> What <Code>neuron</Code> returned as its output is
            used for sending and then gone, so a model that wants it recorded writes it into an info
            byte.
          </li>
          <li>
            In the <Code>gpu</Code> tier recording reads the neuron records back from the GPU after
            every tick, which a run without it does once at the end.
          </li>
          <li>
            A run that fails leaves the frames it had written; a run stopped by Ctrl-C ends the
            recording with the tick it stopped at.
          </li>
        </ul>
      </Section>
      <Section id="together" title={title('together')} tags={['built', 'run']}>
        <P>
          Naming <b>every part</b> of a network (<Ref to="shards" />) runs the parts together in one
          process. The result is byte for byte what the whole network in one file gives; a test
          holds that.
        </P>
        <Pre>{`spikke net.0of2.bin net.1of2.bin --ticks 100`}</Pre>
        <ol>
          <li>
            <b>Every part runs the tick.</b> A synapse that leads to a neuron of its own part adds
            to that part's next inbox, as always.
          </li>
          <li>
            <b>What leads elsewhere goes to the outbox.</b> A signal to a neuron of another part is
            written to the sending part's <b>outbox</b> on the GPU: the receiver's index in the
            whole network, the channel and the amount. The outbox has room for every synapse of a
            chunk, and the host empties it after every dispatch.
          </li>
          <li>
            <b>The barrier.</b> When all parts have run the tick, the host sums what each neuron was
            sent per channel, orders the sums by neuron and channel, and each part's{' '}
            <Code>deliver</Code> step adds them to its next inbox.
          </li>
          <li>
            <b>Only then does the tick end</b> in every part: the inboxes swap.
          </li>
        </ol>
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
                The parts are held in RAM; each gets an equal share of the budgets. A set that needs
                the <Code>file</Code> tier is refused.
              </>,
              <>Signals cross between parts in every tick, so all of them are needed at once.</>,
            ],
            [
              <>
                The files are only read until every tick has run, then overwritten one after the
                other.
              </>,
              <>
                A run killed between two of those writes leaves the parts at different ticks, which
                the next run refuses.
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
              <>What it sends to the other parts is lost, and it is sent nothing.</>,
            ],
          ]}
        />
        <P>
          To run each part in a process of its own, on this machine or others, and in several copies
          that check each other, see <Ref to="replicas" />.
        </P>
      </Section>
      <Section id="replicas" title={title('replicas')} tags={['built', 'run']}>
        <P>
          The shards of a network can each run in a process of their own, on one machine or on
          several, and a shard can run in several processes at once. One such process is a{' '}
          <b>replica</b>: it holds one whole shard file and computes every tick of it (
          <Code>replica.rs</Code>). Replicas talk only over the encrypted link (<Ref to="link" />
          ), one question and one answer per connection.
        </P>
        <Pre>{`spikke key new 0a.key          # once per replica; prints the public key for the manifest
spikke p0.bin --ticks 1000 --manifest run.manifest --identity 0a.key    # each in its own terminal,
spikke p1.bin --ticks 1000 --manifest run.manifest --identity 1a.key    # or on its own machine`}</Pre>
        <P>
          The <b>manifest</b> is the same file for every replica of a run; replicas compare its hash
          when they meet. A replica finds itself in it by its key and listens on its address there;{' '}
          <Code>--listen ADDRESS</Code> binds another one, for a machine behind a forwarded port.
          Copies of one shard file are the replicas of that shard.
        </P>
        <Pre>{`network 0000000000000abc      # the network id of the shard files
quorum 2                      # equal results that commit a tick; 1 if left out
checkpoint 1000               # ticks between writes of the files; only at the end if left out
replica 0a 0 fra.example.net:7000 ed25519:…    # NAME SHARD ADDRESS KEY
replica 0b 0 iad.example.net:7000 ed25519:…
replica 0c 0 partner.example.org:7000 ed25519:…
replica 1a 1 fra.example.net:7001 ed25519:…
shard 1 quorum 1              # a quorum of its own for one shard`}</Pre>
        <H3>One tick</H3>
        <ol>
          <li>
            <b>Compute.</b> Every replica of a shard runs the tick on the same state.
          </li>
          <li>
            <b>Vote.</b> A replica that finished signs a vote with its key: the digest of its
            result. The result is three things: the signals to each other shard (sorted and summed
            per neuron and channel, then SHA-256), the neuron records after the tick, and what the
            shard's own synapses sent. The last two are sums the GPU computes during the tick (
            <Ref to="shader" />
            ), so no record has to come back to the host for a vote.
          </li>
          <li>
            <b>Commit.</b> A tick of a shard is committed when as many of its replicas as the
            shard's <b>quorum</b> voted for the same digest. Every replica counts the votes itself:
            there is no coordinator.
          </li>
          <li>
            <b>Barrier.</b> A replica waits until the tick of every other shard is committed, takes
            the signals each of them sent its shard from any replica that holds them, checks them
            against the committed vote, and only then ends the tick.
          </li>
        </ol>
        <P>
          So the shards in their processes give byte for byte what the whole network in one file
          gives; tests hold that for one replica per shard, for a slow replica, and for one that
          lies.
        </P>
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
              <>It is told so, and takes the committed result the same way.</>,
            ],
            [
              <>Every replica of a shard voted and no quorum agrees</>,
              <>
                The tick can never be committed: every replica stops with the votes it holds, and no
                file is written. While replicas are only missing, the others wait.
              </>,
            ],
            [
              <>One replica signs two results for a tick, or two results have a quorum each</>,
              <>The run stops and prints the signed votes as evidence.</>,
            ],
          ]}
        />
        <H3>Start, stop and the files</H3>
        <P>
          A run starts when every shard has its quorum of replicas at the same tick; it waits up to
          10 seconds for replicas that aren't up yet. A replica started later joins: it takes the
          result of the latest committed tick from its group. Every replica writes its file in place
          when the run ends and every <Code>checkpoint</Code> ticks, always at a barrier and with
          the status flag set first (<Ref to="safety" />
          ).
        </P>
        <P>
          <b>Ctrl-C</b> on one replica stops all of them after the same tick: it asks every replica
          to hold, takes the furthest tick any of them is in, and makes that the last one. So the
          files of a network always end at one tick. A second Ctrl-C quits at once, as everywhere.
        </P>
        <P>
          <Code>spikke sync PATH --manifest … --identity …</Code> brings a shard file, also one left
          "being written", to the latest committed tick of a run under way without computing: neuron
          records and inboxes come from the replicas of its shard and are checked against their
          votes; the synapses, which no tick changes, stay.
        </P>
        <Soft>
          Limits of what is built: a replica holds its shard in RAM (no <Code>file</Code> tier);
          every question is a connection of its own, so a tick costs a few TLS handshakes per
          replica; a result is taken whole (every neuron record and inbox of the shard), and only
          while a replica of the group still holds it, so one that is always much slower than its
          group never catches up; a tick without a quorum is not computed again; a run killed while
          its files are written can leave shards at different ticks, and a shard with no file at the
          latest tick can't be restored from the others; replicas take no <Code>--input</Code> and
          make no <Code>--record</Code>.
        </Soft>
      </Section>
    </>
  );
}
