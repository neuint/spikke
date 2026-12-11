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
          Ctrl-C is noticed quickly even when a chunk is many gigabytes. Each chunk's neuron bytes
          and synapse bytes are two separate ranges of the file: the neuron range in the neuron
          section and the matching range in the synapse section.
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
      <Section id="feeds" title={title('feeds')} tags={['run']}>
        <P>
          Three options connect a run to the outside: <Code>--input</Code> feeds signals in,{' '}
          <Code>--record</Code> writes down what the neurons hold after every tick, and{' '}
          <Code>--record-outputs</Code> what they returned in it. They work wherever ticks run: one
          file, shards together, in every tier, and for a replica (the last part of this section).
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
          <Code>--record FILE</Code> and <Code>--record-outputs FILE</Code>: every tick, written
          down
        </H3>
        <DataTable
          head={[<>Option</>, <>Keeps, per neuron and tick</>, <>Bytes</>]}
          numeric={[2]}
          rows={[
            [
              <Code>--record FILE</Code>,
              <>The neuron's record as the tick left it: version byte and 16 info bytes.</>,
              <>17</>,
            ],
            [
              <Code>--record-outputs FILE</Code>,
              <>
                The neuron's <b>output</b> in the tick: the <Code>u32</Code> its <Code>neuron</Code>{' '}
                function returned, 0 for "sent nothing".
              </>,
              <>4</>,
            ],
          ]}
        />
        <P>
          Each appends to the new file <Code>FILE</Code>; a file that exists is never replaced, and
          both can be given in one run. <Code>--record-nodes FIRST..END</Code> keeps them to the
          neurons <Code>FIRST</Code> up to, not including, <Code>END</Code> (indices in the whole
          network, which must all be in the run); without it every neuron of the run is recorded. A
          recording is a 48-byte header and then one <b>frame</b> per tick: the bytes of each neuron
          of the range, in neuron order. All numbers are little-endian.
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
            [<>12</>, <>4</>, <>Bytes per neuron: 17 (records) or 4 (outputs)</>],
            [<>16</>, <>8</>, <>The network id</>],
            [<>24</>, <>8</>, <>The first neuron of the range</>],
            [<>32</>, <>8</>, <>Neurons in the range</>],
            [<>40</>, <>8</>, <>The tick count the first frame was taken at</>],
          ]}
        />
        <ul>
          <li>
            Frame <i>k</i> holds the records at tick count <i>first + k</i>; the number of frames is{' '}
            <Code>(file length − 48) ÷ (bytes per neuron · neurons)</Code>.
          </li>
          <li>
            <b>An output lives for one tick.</b> The GPU keeps what <Code>neuron</Code> returned in
            a buffer of its own (<Ref to="host" />
            ), a word per neuron of the chunk, until the chunk's next tick. It is never part of a
            graph file and nothing in a tick reads it, so recording it changes no result.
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
                A signal from outside changes what a neuron does, so replicas with different inputs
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
                A vote covers what the shard's own synapses sent, and a result taken from another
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
                A result is the neuron records and what was sent, not the outputs. In a group larger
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
        <Pre>{`spikke net.0of2.bin net.1of2.bin --ticks 100`}</Pre>
        <ol>
          <li>
            <b>Every part runs the tick.</b> A synapse that leads to a neuron of its own part adds
            to that part's next inbox, as always.
          </li>
          <li>
            <b>What leads elsewhere goes to the outbox.</b> A signal to a neuron of another part is
            written to the sending part's <b>outbox</b> on the GPU: the receiver's position (a
            coordinate for each dimension), the channel and the amount. The outbox has room for
            every synapse of a chunk, and the host empties it after every dispatch.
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
                Each part gets an equal share of the budgets and is planned on its own (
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
              <>What it sends to the other parts is lost, and it is sent nothing.</>,
            ],
          ]}
        />
        <P>
          To run each part in a process of its own, on this machine or others, and in several copies
          that check each other, see <Ref to="replicas" />.
        </P>
      </Section>
      <Section id="replicas" title={title('replicas')} tags={['run']}>
        <P>
          The shards of a network can each run in a process of their own, on one machine or on
          several, and a shard can run in several processes at once. One such process is a{' '}
          <b>replica</b>: it holds one whole shard file and computes every tick of it (
          <Code>replica.rs</Code>). Replicas talk only over the encrypted link (<Ref to="link" />
          ), question by question, over connections that are kept between questions.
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
log 200                       # ticks whose votes and signals are kept for a replica that rejoins; 4 if left out
retries 1                     # times a tick without a quorum is computed again; 0 if left out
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
            result. The result is four things: the signals to each other shard (sorted and summed
            per neuron and channel, then SHA-256), the neuron records after the tick, what the
            shard's own synapses sent, and the synapse records after the tick (of a model that
            doesn't learn: zeros, the same for everyone). The last three are sums the GPU computes
            during the tick (<Ref to="shader" />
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
                With <Code>retries</Code> in the manifest, every replica of the shard computes the
                tick again from the records before it (below). Without, or when the last attempt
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
          The digest of a tick is made of sums per block of 1024 neurons (<Ref to="shader" />
          ), so two results can be compared block by block without their records. A replica that
          takes a result while it holds one of its own (it computed the tick, and its vote lost)
          asks for the other replica's digest words first, checks that they are the ones the
          committed vote names, and then asks only for the bytes of the blocks whose words differ
          from its own: neuron records, inboxes and, in a model that learns, synapses, each on its
          own. What it ends up with is checked whole against the committed vote, as any result
          taken; if that fails, it takes the whole result.
        </P>
        <ul>
          <li>
            A replica keeps the result of a tick for the others when one of its group voted for
            another result, so the one that lost finds a result of the <i>same</i> tick to compare
            with. Against a later tick every block of neuron records differs, since every version
            byte went up.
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
          <Code>retries N</Code> in the manifest (0 to 8, 0 if left out) lets a shard get past a
          one-off fault: a result that came out wrong once on one machine. Every vote carries the{' '}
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
            The cost: with <Code>retries</Code> set, a replica copies its neuron records (and the
            synapses of a model that learns) before every tick, which also means reading them back
            from the GPU every tick when the shard is one chunk.
          </li>
          <li>
            It clears faults, not differences that come back: replicas whose GPUs disagree on the
            model's arithmetic disagree again, and the run stops after the last attempt.
          </li>
        </ul>
        <H3>The log, and rejoining from it</H3>
        <P>
          Every replica keeps the votes of every shard, and the signals between shards it sent or
          took, for the last <Code>log</Code> ticks it completed (4 if the manifest says nothing).
          That is all a replica of the same shard needs to compute those ticks itself. A replica
          that joins a run under way, with a file that is some ticks behind, does so: for each tick
          it missed it asks for the committed votes, computes the tick, compares its result with the
          committed one, and takes the signals of the other shards as at any barrier, checked
          against their votes. It waits for nobody, so it catches up as fast as it computes.
        </P>
        <ul>
          <li>
            When the log doesn't reach back to the replica's tick, or its result of a missed tick
            isn't the committed one, it takes the group's latest result instead, as before.
          </li>
          <li>
            It stays in this mode until it reaches a tick the others haven't committed yet. After
            that it is a replica like the others; one that is merely slower than its group still
            takes the group's result of a tick committed before it got there.
          </li>
          <li>
            The cost of a long log is memory: the signals between shards of that many ticks, in
            every replica. A log as long as the checkpoint interval lets a replica restart from its
            last written file without taking any state.
          </li>
          <li>
            The closing line counts them: <Code>6 tick(s) computed from the log</Code>.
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
                Is a copy of the neuron records (and of the synapses of a model that learns) in a
                file beside the shard, made at the barrier when somebody asked or disagreed. The
                copy has no name, so it is gone with the run, and it needs that much free disk
                space; if it can't be made, the replica says so and keeps none.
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
          A run can go on with another manifest from a tick on: more replicas, fewer, other quorums,
          another checkpoint interval. The new manifest is an ordinary one with one more line,{' '}
          <Code>from TICK</Code>, the tick count it holds from. It reaches a running replica as the
          file <Code>MANIFEST.next</Code> beside the manifest the replica was started with, and in
          no other way: nothing that comes over the link, and no request of the monitor, can change
          who takes part in a run. Whoever can write that file on a machine is whoever started the
          replica there.
        </P>
        <Pre>{`# run.manifest.next, on every machine of the run
network 0000000000000abc
replica 0a 0 fra.example.net:7000 ed25519:…
replica 0b 0 iad.example.net:7000 ed25519:…     # new
replica 1a 1 fra.example.net:7001 ed25519:…
shard 0 quorum 2
log 200
from 5000                                       # holds from tick count 5000`}</Pre>
        <ol>
          <li>
            Between two ticks a replica looks for the file. One it can follow it shows in its
            status; one it can't it refuses on stderr, once, with the reason (another network or
            shard count, no <Code>from</Code> line, a tick it is past already, another name, shard
            or address for itself, <Code>retries</Code> for a replica in the file tier).
          </li>
          <li>
            When its tick count reaches <Code>from</Code>, it starts no tick until every replica
            that is in both manifests shows the same next manifest. So no tick is ever computed
            under two manifests. A replica that wasn't given the file holds the others up, and they
            say which one every ten seconds.
          </li>
          <li>
            Then it replaces the manifest and the link in one step: from that tick on it accepts the
            keys of the new manifest and counts its quorums.
          </li>
          <li>
            A replica the new manifest doesn't list writes its file and ends:{' '}
            <Code>it leaves the run</Code>.
          </li>
          <li>
            A new replica is started with the new manifest (
            <Code>--manifest run.manifest.next</Code>
            ). A manifest with a <Code>from</Code> line starts no run of its own: the replica waits
            until the others have changed over, and joins like any late replica.
          </li>
        </ol>
        <ul>
          <li>
            Ticks from before <Code>from</Code> are still judged by the manifest that held then: its
            replicas, its quorums. A running replica remembers it. A new replica finds it as the
            file beside its own without <Code>.next</Code>, so give it both, as every other machine
            has them; with only the new one it can't check a result from before the change.
          </li>
          <li>
            Every replica keeps the result of the last tick under the old manifest for the ones that
            join, so a new replica whose vote the new quorum needs (2 of 2, say) can take that
            result, compute tick <Code>from</Code> and vote. The run waits for it at that tick.
          </li>
          <li>The space, the shard count and the network can't change: those are other files.</li>
          <li>
            For the next start of the run, use the new manifest as the manifest; the{' '}
            <Code>from</Code> line may stay.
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
            others in the manifest's order. When none reaches it, no relay is tried for a second:
            the replica is down, not cut off. A relay tries the replica itself first, then the
            others in the manifest's order; one that found no way to a replica answers 502 for it
            for a second without trying. A direct question is tried again every second, and the
            relay is dropped when it gets through.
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
        </P>
        <P>
          <Code>spikke sync PATH --manifest … --identity …</Code> brings a shard file, also one left
          "being written", to the latest committed tick of a run under way without computing: neuron
          records and inboxes come from the replicas of its shard and are checked against their
          votes. The synapses stay as they are, unless the votes say the model learns: then they
          come and are checked the same way.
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
          Limits of what is built: a result is taken only while a replica of the group still holds
          it, so one that is always much slower than its group never catches up; a run killed while
          its files are written can leave shards at different ticks, and a shard with no file at the
          latest tick can't be restored from the others.
        </Soft>
      </Section>
    </>
  );
}
