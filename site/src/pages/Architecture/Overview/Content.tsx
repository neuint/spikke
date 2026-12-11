import { Code, DataTable, Figure, H3, P, Pre, Section, Summary, Tag } from '../../../components';
import { Link } from '../../../ds';
import { ArraysSim } from './sims/ArraysSim';
import { WalkSim } from './sims/WalkSim';

/** The text of the page; the interactive parts are in `sims/`. */
export function Content() {
  return (
    <>
      <Summary title="What is real and what is planned">
        <P>Every part below carries one of four marks.</P>
        <ul>
          <li>
            <Tag>today</Tag> In the repository and tested: a model's <Code>create</Code> and{' '}
            <Code>tick</Code> steps with the inboxes kept on the GPU, chunks streamed through one
            GPU, the shards of a network run by one process or by one process each, and replicas
            that vote on every tick over the encrypted link (steps 1 to 6 of the build order below,
            each with what is left of it).
          </li>
          <li>
            <Tag>framework</Tag> Proposed in "spikke as a framework": models, ticks, signals,
            inboxes, several instances over TCP.
          </li>
          <li>
            <Tag>replicas</Tag> Proposed in "replicas, first result wins, and quorum": replica
            groups, votes, commit, stop, checkpoints.
          </li>
          <li>
            <Tag>monitor</Tag> Proposed in "spikke monitor": the local web application.
          </li>
        </ul>
      </Summary>
      <Section id="map" title="Map: eight levels and one signal through all of them">
        <P>
          Step through to follow one signal: neuron 5 on shard 0 fires, and its synapse leads to a
          neuron on shard 1, on another continent. Click a level to jump to its section.
        </P>
        <WalkSim />
      </Section>
      <Section id="l1" title="1. Architecture: the run">
        <Figure>
          <svg
            viewBox="0 0 920 360"
            role="img"
            aria-label="A run: two shards, each with three replicas on three continents">
            <rect className="box" x="300" y="8" width="320" height="50" rx="6" />
            <text className="t-mid t-title" x="460" y="30">
              run manifest (run.toml)
            </text>
            <text className="t-mid t-soft" x="460" y="48">
              graph ID · model hash · shards · replicas + keys · Q
            </text>
            <rect className="lane" x="10" y="78" width="290" height="270" rx="10" />
            <text className="t-title" x="24" y="100">
              Frankfurt · your machine
            </text>
            <rect className="lane" x="315" y="78" width="290" height="270" rx="10" />
            <text className="t-title" x="329" y="100">
              Virginia · yours
            </text>
            <rect className="lane" x="620" y="78" width="290" height="270" rx="10" />
            <text className="t-title" x="634" y="100">
              Singapore · partner
            </text>
            <rect className="acc" x="30" y="116" width="250" height="56" rx="6" />
            <text className="t-title" x="44" y="139">
              replica 0a
            </text>
            <text className="t-soft" x="44" y="158">
              shard 0 · net.0of2.bin · GPU
            </text>
            <rect className="acc" x="335" y="116" width="250" height="56" rx="6" />
            <text className="t-title" x="349" y="139">
              replica 0b
            </text>
            <text className="t-soft" x="349" y="158">
              shard 0 · the same bytes
            </text>
            <rect className="acc" x="640" y="116" width="250" height="56" rx="6" />
            <text className="t-title" x="654" y="139">
              replica 0c
            </text>
            <text className="t-soft" x="654" y="158">
              shard 0 · the same bytes
            </text>
            <rect className="vio" x="30" y="196" width="250" height="56" rx="6" />
            <text className="t-title" x="44" y="219">
              replica 1a
            </text>
            <text className="t-soft" x="44" y="238">
              shard 1 · net.1of2.bin · GPU
            </text>
            <rect className="vio" x="335" y="196" width="250" height="56" rx="6" />
            <text className="t-title" x="349" y="219">
              replica 1b
            </text>
            <text className="t-soft" x="349" y="238">
              shard 1
            </text>
            <rect className="vio" x="640" y="196" width="250" height="56" rx="6" />
            <text className="t-title" x="654" y="219">
              replica 1c
            </text>
            <text className="t-soft" x="654" y="238">
              shard 1
            </text>
            <path className="wire" markerStart="url(#ah)" markerEnd="url(#ah)" d="M280 144H335" />
            <path className="wire" markerStart="url(#ah)" markerEnd="url(#ah)" d="M585 144H640" />
            <path className="wire" markerStart="url(#ah)" markerEnd="url(#ah)" d="M280 224H335" />
            <path className="wire" markerStart="url(#ah)" markerEnd="url(#ah)" d="M585 224H640" />
            <path
              className="wire dash"
              markerStart="url(#ah)"
              markerEnd="url(#ah)"
              d="M155 172V196"
            />
            <path
              className="wire dash"
              markerStart="url(#ah)"
              markerEnd="url(#ah)"
              d="M460 172V196"
            />
            <path
              className="wire dash"
              markerStart="url(#ah)"
              markerEnd="url(#ah)"
              d="M765 172V196"
            />
            <rect className="box" x="30" y="280" width="250" height="52" rx="6" />
            <text className="t-title" x="44" y="302">
              spikke monitor
            </text>
            <text className="t-soft" x="44" y="320">
              127.0.0.1 · sees 0a and 1a
            </text>
            <path className="wire dash" d="M155 252V280" />
            <text className="t-soft" x="335" y="300">
              solid: links inside a replica group (votes, deltas)
            </text>
            <text className="t-soft" x="335" y="320">
              dashed: links between shards (votes, signal batches); every replica connects to every
              other
            </text>
          </svg>
        </Figure>
        <DataTable
          head={[<>Thing</>, '', <>What it is</>]}
          rows={[
            [
              <b>Space</b>,
              <Tag>today</Tag>,
              <>
                Any number of dimensions, each 1 to 65 536 long, while the network has fewer than
                2^64 neurons. One neuron per point. A neuron's index is its position in mixed radix,
                dimension 0 least significant.
              </>,
            ],
            [
              <b>Network</b>,
              <Tag>today</Tag>,
              <>
                N neurons (17 bytes each) and <Code>EDGES</Code> outgoing synapses per neuron (6
                bytes plus 2 for each dimension of the space: 12 in a block). Positions and a
                synapse's "from" are not stored: they follow from the index.
              </>,
            ],
            [
              <b>Model</b>,
              <Tag>framework</Tag>,
              <>
                One WESL file with <Code>neuron()</Code>, <Code>synapse()</Code>,{' '}
                <Code>initNeuron()</Code>, <Code>initSynapse()</Code>. It gives the info bytes their
                meaning. The framework does everything else.
              </>,
            ],
            [
              <b>Tick</b>,
              <Tag>framework</Tag>,
              <>
                One step of the whole network: every neuron reads its inbox and may produce an
                output; synapses of neurons with an output send signals, which arrive in the next
                tick.
              </>,
            ],
            [
              <b>Shard</b>,
              <Tag>framework</Tag>,
              <>
                A contiguous range of neuron indices: "instance <Code>k</Code> of <Code>K</Code>".
              </>,
            ],
            [
              <b>Replica</b>,
              <Tag>replicas</Tag>,
              <>One running copy of a whole shard: one process, one GPU, one file.</>,
            ],
            [
              <b>Manifest</b>,
              <Tag>replicas</Tag>,
              <>
                The same file on every replica: who takes part, with which key, and the quorum Q.
              </>,
            ],
            [
              <b>Monitor</b>,
              <Tag>monitor</Tag>,
              <>A local web page that looks at the replicas and files of one machine.</>,
            ],
          ]}
        />
        <P>
          <b>The one rule everything rests on:</b> a tick is deterministic. Signals are integers and
          are <i>added</i> into inboxes, and addition gives the same sum in any order. That is why
          chunks, GPUs, shards and replicas can all compute in parallel and still end with identical
          bytes.
        </P>
      </Section>
      <Section id="l2" title="2. Instances: shards and their files">
        <ul>
          <li>
            <b>Split</b> <Tag>framework</Tag>: the index range 0 … N is cut into K contiguous parts,
            slabs along the highest dimension. Shard k owns its neurons, their <i>outgoing</i>{' '}
            synapses and their inboxes.
          </li>
          <li>
            <b>A synapse may lead anywhere.</b> If its target is in the same shard the signal is
            added locally; otherwise it goes to the outbox and travels (level 4).
          </li>
          <li>
            <b>Nothing is shared.</b> No shard reads another shard's records. Only signals cross.
          </li>
        </ul>
        <DataTable
          head={[<>File part</>, '', <>Content</>]}
          rows={[
            [
              <>Header, 360 bytes</>,
              <Tag>today</Tag>,
              <>
                Magic <Code>SPIKKEGR</Code>, format version 6, status flag, node count, edges per
                node, record sizes, the number of dimensions and their sizes, which shard of the
                network the file is, the network id, the tick count, the model's channels and the
                hash of its source.
              </>,
            ],
            [<>Node section</>, <Tag>today</Tag>, <>N × 17 bytes: version byte, 16 info bytes.</>],
            [
              <>Edge section</>,
              <Tag>today</Tag>,
              <>
                N × <Code>EDGES</Code> × (6 + 2·D) bytes, D the number of dimensions of the space:
                version byte, "to" as D × u16, 5 info bytes.
              </>,
            ],
            [
              <>Inbox section</>,
              <Tag>framework</Tag>,
              <>
                N × <Code>CHANNELS</Code> × 4 bytes. Between ticks the state is neurons + synapses +
                inboxes.
              </>,
            ],
            [
              <>More header fields</>,
              <>
                <Tag>framework</Tag> <Tag>replicas</Tag>
              </>,
              <>
                Tick counter, <Code>CHANNELS</Code>, model hash, shard range; hash of the edge
                section, last committed checkpoint.
              </>,
            ],
          ]}
        />
        <P>
          <b>Overwriting is the dangerous path</b> <Tag>today</Tag>: the status flag is set to
          "being written" and synced before the first data write, and cleared only after the final
          sync. An advisory lock keeps two runs off one file.
        </P>
      </Section>
      <Section id="l3" title="3. Replication replicas">
        <Figure>
          <svg
            viewBox="0 0 920 230"
            role="img"
            aria-label="One tick in a group of three replicas with quorum two">
            <text x="20" y="62">
              0a · Frankfurt
            </text>
            <text x="20" y="112">
              0b · Virginia
            </text>
            <text x="20" y="162">
              0c · Singapore
            </text>
            <rect className="acc" x="140" y="44" width="300" height="28" rx="4" />
            <text className="t-mid" x="290" y="63">
              compute
            </text>
            <rect className="acc" x="140" y="94" width="420" height="28" rx="4" />
            <text className="t-mid" x="350" y="113">
              compute
            </text>
            <rect className="acc" x="140" y="144" width="420" height="28" rx="4" />
            <text className="t-mid" x="350" y="163">
              compute …
            </text>
            <rect className="warm" x="440" y="44" width="120" height="28" rx="4" />
            <text className="t-mid" x="500" y="63">
              voted 3fa1
            </text>
            <path className="commit" d="M562 30L562 186" />
            <text className="t-mid t-title" x="562" y="20">
              commit: 2 votes for 3fa1
            </text>
            <rect className="vio" x="566" y="144" width="150" height="28" rx="4" />
            <text className="t-mid" x="641" y="163">
              stop · take delta
            </text>
            <rect className="wait" x="566" y="44" width="234" height="28" rx="4" />
            <rect className="wait" x="566" y="94" width="234" height="28" rx="4" />
            <rect className="wait" x="716" y="144" width="84" height="28" rx="4" />
            <path className="barrier" d="M804 30L804 186" />
            <text className="t-mid t-vio" x="804" y="20">
              barrier
            </text>
            <text className="t-soft" x="20" y="214">
              R = 3, Q = 2. With Q = 1 the first vote alone commits: "first result wins".
            </text>
          </svg>
        </Figure>
        <DataTable
          head={[<>Step</>, <>What happens</>]}
          rows={[
            [
              <b>Compute</b>,
              <>
                All R replicas of a shard run the same tick on the same state. They are not
                splitting work: each does all of it.
              </>,
            ],
            [
              <b>Digest</b>,
              <>
                D = a hash over the hashes of the signal batches, the neuron digest and the local
                inbox digest (the last two summed on the GPU, level 8). As built the hash is
                SHA-256, which the binary already had.
              </>,
            ],
            [
              <b>Vote</b>,
              <>
                (shard, replica, tick, D), signed with the replica's Ed25519 key, sent to everyone.
              </>,
            ],
            [
              <b>Commit</b>,
              <>Q votes with the same D. No coordinator: every replica counts votes itself.</>,
            ],
            [
              <b>Stop</b>,
              <>
                A replica still computing stops at its next chunk boundary, keeps the neuron blocks
                whose digest already matches, and fetches the rest from its group. As built: it
                finishes the tick it is in, and one that starts a tick already committed takes the
                whole result.
              </>,
            ],
            [
              <b>Checkpoint and rejoin</b>,
              <>
                Every C ticks the file is written and its full hash voted on. A replica that was
                away takes the last checkpoint, replays the logged batches and joins at the next
                barrier. As built: the file is written every C ticks, and a replica that was away
                takes the group's latest result whole (<Code>spikke sync</Code>, or on its own when
                it starts).
              </>,
            ],
          ]}
        />
        <DataTable
          head={[<>R, Q</>, <>Survives</>, <>Use</>]}
          rows={[
            [
              <>3, 1</>,
              <>2 outages, 0 wrong results</>,
              <>
                Your own machines, or partners you fully trust. A wrong result that arrives first is
                accepted.
              </>,
            ],
            [
              <>3, 2</>,
              <>1 outage or 1 wrong result</>,
              <>Partners you don't fully trust; broken hardware.</>,
            ],
            [<>5, 3</>, <>2 outages or 2 wrong results</>, <>Stricter.</>],
          ]}
        />
      </Section>
      <Section id="l4" title="4. Communications">
        <P>Three separate paths, each with its own protocol.</P>
        <DataTable
          head={[<>Path</>, '', <>Transport</>, <>Carries</>]}
          rows={[
            [
              <b>Replica ⇄ replica</b>,
              <>
                <Tag>framework</Tag> <Tag>replicas</Tag>
              </>,
              <>TCP with TLS 1.3, both sides prove the keys in the manifest. Full mesh.</>,
              <>Votes, signal batches, deltas, sync.</>,
            ],
            [
              <b>Replica ⇄ monitor</b>,
              <Tag>monitor</Tag>,
              <>A Unix socket per replica, on one machine.</>,
              <>
                <Code>STATUS</Code>, <Code>TRAFFIC</Code>, <Code>VIEW</Code>, <Code>READ</Code>.
                Answered at the barrier.
              </>,
            ],
            [
              <b>Monitor ⇄ browser</b>,
              <Tag>monitor</Tag>,
              <>
                HTTP on <Code>127.0.0.1</Code> with a token; an event stream for live updates.
              </>,
              <>JSON, raw byte ranges, view cells.</>,
            ],
          ]}
        />
        <H3>Messages between replicas</H3>
        <DataTable
          head={[<>Message</>, <>Carries</>, <>Purpose</>]}
          rows={[
            [
              <Code>HELLO</Code>,
              <>manifest hash, replica name, last committed tick, signature</>,
              <>Same run, same model, known key.</>,
            ],
            [
              <Code>VOTE</Code>,
              <>shard, replica, tick, D, component hashes, signature</>,
              <>The agreement. A relayed vote is as good as a direct one.</>,
            ],
            [
              <Code>BATCH</Code>,
              <>from shard, to shard, tick; signals sorted by (target, channel) and merged</>,
              <>
                The signals of one tick for one shard. Used only after its hash matches a committed
                vote.
              </>,
            ],
            [<Code>HAVE</Code>, <>batch hash</>, <>Stops duplicate transfers.</>],
            [
              <>
                <Code>DELTA_REQUEST</Code>, <Code>DELTA</Code>
              </>,
              <>tick, block numbers; neuron blocks, sparse inboxes</>,
              <>Catch-up of a stopped replica.</>,
            ],
            [
              <>
                <Code>SYNC_REQUEST</Code>, <Code>SYNC</Code>
              </>,
              <>checkpoint and logged batches</>,
              <>Rejoin.</>,
            ],
            [
              <>
                <Code>STOP</Code>, <Code>ABORT</Code>
              </>,
              <>reason; conflicting signed votes as evidence</>,
              <>End of the run.</>,
            ],
          ]}
        />
        <H3>One tick on the wire</H3>
        <Pre>{`            shard 0 (0a, 0b, 0c)                         shard 1 (1a, 1b, 1c)
tick t      compute ───────────────┐                     compute ───────────────┐
            VOTE(0, t, D0) ────────┼──── to everyone ────┼─────── VOTE(1, t, D1)
            Q equal votes: commit  │                     │  Q equal votes: commit
            BATCH(0→1, t) ─────────┼────────────────────►│  check hash against D0, add to inboxes
            add to inboxes, check ◄┼─────────────────────┼─────── BATCH(1→0, t)
barrier     ═══════ tick t of every shard committed and delivered ═══════
tick t+1    compute …                                    compute …`}</Pre>
        <ul>
          <li>
            <b>The barrier waits for commits, not for machines.</b> A slow or lost replica delays
            nobody while Q others agree.
          </li>
          <li>
            <b>Every message is named</b> by (shard, replica, tick) or by content hash, so resending
            after a reconnect is harmless and any replica can pass on what it holds.
          </li>
          <li>
            <b>Traffic is counted</b> per peer and message type where messages are written and read;
            the monitor shows it.
          </li>
        </ul>
      </Section>
      <Section id="l5" title="5. Web application monitor">
        <DataTable
          head={[<>Screen</>, <>Shows</>, <>Reads from</>]}
          rows={[
            [
              <b>Machine and traffic</b>,
              <>
                Every local replica: shard, file, tier, adapter, tick, state; bytes in and out per
                second, per peer, per message type.
              </>,
              <>The registry directory and each replica's counters.</>,
            ],
            [
              <b>Network</b>,
              <>
                The neurons in their space. 1 to 3 dimensions directly. 4 and more through{' '}
                <Code>screen = P · (position − centre)</Code>, P a matrix of 3 rows and a column for
                each dimension: slice the hidden dimensions, or turn them into view.
              </>,
              <>
                View cells summed on the replica's GPU during the neuron phase; outputs and synapses
                of what you zoom into.
              </>,
            ],
            [
              <b>Bytes</b>,
              <>
                Any range of neurons, synapses, inboxes, outputs and signal batches as hex, fields
                coloured and decoded.
              </>,
              <>
                GPU buffer, host memory or file, depending on the tier; the file itself when no
                replica runs.
              </>,
            ],
          ]}
        />
        <ul>
          <li>
            <b>One process per machine</b>, started with <Code>spikke monitor</Code>; the page is
            embedded in the binary.
          </li>
          <li>
            <b>Read-only, and local to the browser.</b> The page's server binds{' '}
            <Code>127.0.0.1</Code>, needs the token from its link, and no request changes a file or
            a run.
          </li>
          <li>
            <b>The whole network, without a centre.</b> Monitors on different machines are linked as
            equals over TLS 1.3, each proving an Ed25519 key the others list. Any of them shows
            every shard it can reach as one network and reads a record from whichever machine holds
            it.
          </li>
          <li>
            <b>One tick per picture.</b> A replica serves monitor requests between two ticks, so
            nothing shown mixes two ticks.
          </li>
          <li>
            <b>Drawing</b> happens in the browser with WebGPU; the projection is applied there, so
            turning needs no new data.
          </li>
        </ul>
      </Section>
      <Section id="l6" title="6. Rust application">
        <Figure
          caption={
            <>
              The bottom row and the tick loop's modules exist today. The network and monitor
              threads are proposed.
            </>
          }>
          <svg
            viewBox="0 0 920 330"
            role="img"
            aria-label="Threads and modules inside one replica process">
            <rect className="lane" x="10" y="10" width="900" height="310" rx="10" />
            <text className="t-soft" x="24" y="32">
              one replica = one spikke process
            </text>
            <rect className="acc" x="30" y="48" width="270" height="150" rx="8" />
            <text className="t-title" x="46" y="72">
              tick loop (main thread)
            </text>
            <text className="t-soft" x="46" y="94">
              plan.rs · run.rs · chunk_processor.rs
            </text>
            <text className="t-soft" x="46" y="114">
              for each tick: neuron phase,
            </text>
            <text className="t-soft" x="46" y="131">
              synapse phase, seal, read back
            </text>
            <text className="t-soft" x="46" y="151">
              reads two flags between chunks:
            </text>
            <text className="t-soft" x="46" y="168">
              Ctrl-C and "committed elsewhere"
            </text>
            <text className="t-soft" x="46" y="188">
              serves monitor requests at the barrier
            </text>
            <rect className="vio" x="325" y="48" width="270" height="150" rx="8" />
            <text className="t-title" x="341" y="72">
              network thread
            </text>
            <text className="t-soft" x="341" y="94">
              replica.rs · vote.rs · manifest.rs
            </text>
            <text className="t-soft" x="341" y="114">
              TLS links to every other replica
            </text>
            <text className="t-soft" x="341" y="131">
              counts votes, applies the commit rule
            </text>
            <text className="t-soft" x="341" y="151">
              sets the cancel flag
            </text>
            <text className="t-soft" x="341" y="168">
              traffic.rs: counters per peer
            </text>
            <rect className="box" x="620" y="48" width="270" height="150" rx="8" />
            <text className="t-title" x="636" y="72">
              monitor socket thread
            </text>
            <text className="t-soft" x="636" y="94">
              monitor_socket.rs · registry.rs
            </text>
            <text className="t-soft" x="636" y="114">
              only queues requests;
            </text>
            <text className="t-soft" x="636" y="131">
              answers STATUS and TRAFFIC itself
            </text>
            <path className="wire" markerStart="url(#ah)" markerEnd="url(#ah)" d="M300 123H325" />
            <path className="wire" markerStart="url(#ah)" markerEnd="url(#ah)" d="M595 123H620" />
            <rect className="box" x="30" y="226" width="270" height="76" rx="8" />
            <text className="t-title" x="46" y="250">
              graph_file.rs · format.rs
            </text>
            <text className="t-soft" x="46" y="270">
              positioned reads and writes, 64 MiB
            </text>
            <text className="t-soft" x="46" y="287">
              slices, status flag, fsync, lock
            </text>
            <rect className="warm" x="325" y="226" width="270" height="76" rx="8" />
            <text className="t-title" x="341" y="250">
              gpu.rs
            </text>
            <text className="t-soft" x="341" y="270">
              adapter and device, pipelines, buffers
            </text>
            <text className="t-soft" x="341" y="287">
              in error scopes, timed dispatch
            </text>
            <rect className="box" x="620" y="226" width="270" height="76" rx="8" />
            <text className="t-title" x="636" y="250">
              interrupt.rs · progress.rs · system.rs
            </text>
            <text className="t-soft" x="636" y="270">
              stop flags and file state, progress
            </text>
            <text className="t-soft" x="636" y="287">
              bars, RAM and free disk
            </text>
            <path className="wire" markerEnd="url(#ah)" d="M120 198V226" />
            <path className="wire" markerEnd="url(#ah)" d="M240 198L400 226" />
          </svg>
        </Figure>
        <DataTable
          head={[<>Module</>, '', <>Job</>]}
          rows={[
            [
              <>
                <Code>main.rs</Code>, <Code>cli.rs</Code>
              </>,
              <Tag>today</Tag>,
              <>
                Parse the command line into a <Code>Command</Code>, run it, print errors.
              </>,
            ],
            [
              <Code>run.rs</Code>,
              <Tag>today</Tag>,
              <>
                Safety checks, the plan printout, the chunk loops of each tier, new files and
                in-place overwrites.
              </>,
            ],
            [
              <Code>plan.rs</Code>,
              <Tag>today</Tag>,
              <>
                Pure planning: tier and chunk size from the GPU limits and the RAM and GPU budgets.
              </>,
            ],
            [
              <>
                <Code>format.rs</Code>, <Code>graph_file.rs</Code>
              </>,
              <Tag>today</Tag>,
              <>
                Header, sections, <Code>Dimensions</Code>, positions; positioned I/O, status flag,
                fsync, lock.
              </>,
            ],
            [
              <>
                <Code>chunk_processor.rs</Code>, <Code>gpu.rs</Code>
              </>,
              <Tag>today</Tag>,
              <>
                The GPU step for one chunk: upload, dispatch, read back, check. Shared wgpu host
                code.
              </>,
            ],
            [
              <Code>interrupt.rs</Code>,
              <Tag>today</Tag>,
              <>
                Ctrl-C: a flag checked between steps; a second Ctrl-C cleans up or reports the
                file's real state.
              </>,
            ],
            [
              <>
                <Code>shader_tests.rs</Code>, <Code>tests/cli.rs</Code>
              </>,
              <Tag>today</Tag>,
              <>
                GPU tests of the shader helpers against the host's computation; end-to-end tests of
                the binary.
              </>,
            ],
            [
              <>tick loop, model loading</>,
              <Tag>framework</Tag>,
              <>
                The loop over ticks inside each tier; the model compiled with the <Code>wesl</Code>{' '}
                crate at start-up.
              </>,
            ],
            [
              <>
                <Code>manifest.rs</Code>, <Code>vote.rs</Code>, <Code>replica.rs</Code>
              </>,
              <Tag>replicas</Tag>,
              <>
                Manifest and keys; digest, signature, commit rule (pure); the group protocol, stop,
                delta, sync.
              </>,
            ],
            [
              <>
                <Code>monitor.rs</Code>, <Code>registry.rs</Code>, <Code>monitor_socket.rs</Code>,{' '}
                <Code>traffic.rs</Code>
              </>,
              <Tag>monitor</Tag>,
              <>
                The local web server; the list of running replicas; the replica's side of the
                monitor; counters.
              </>,
            ],
          ]}
        />
        <H3>
          Tiers: where a shard's records are while it runs <Tag>today</Tag>
        </H3>
        <DataTable
          head={[<>Tier</>, <>Chosen when</>, <>Per pass</>]}
          rows={[
            [
              <Code>gpu</Code>,
              <>Everything fits in GPU memory.</>,
              <>One upload, dispatches, one read back.</>,
            ],
            [
              <Code>ram</Code>,
              <>Fits in RAM, not on the GPU.</>,
              <>Chunks of consecutive neurons go RAM → GPU → RAM.</>,
            ],
            [
              <Code>file</Code>,
              <>Larger than RAM.</>,
              <>Chunks go file → GPU → file, in 64 MiB slices.</>,
            ],
          ]}
        />
        <P>
          With ticks <Tag>framework</Tag>, inboxes and outputs stay on the GPU for the whole run and
          are taken out of the GPU budget first; the neuron phase and the synapse phase get their
          own chunk sizes.
        </P>
      </Section>
      <Section id="l7" title="7. Parallel computation">
        <P>
          There are five kinds of "at the same time" in the design. They nest, and each is safe for
          a different reason.
        </P>
        <DataTable
          head={[
            <>Level</>,
            '',
            <>What runs in parallel</>,
            <>Why the result is still one result</>,
          ]}
          rows={[
            [
              <b>Replicas</b>,
              <Tag>replicas</Tag>,
              <>
                R processes compute the <i>same</i> tick of the same shard. Redundant on purpose.
              </>,
              <>Deterministic ticks give equal digests; Q equal votes pick the result.</>,
            ],
            [
              <b>Shards</b>,
              <Tag>framework</Tag>,
              <>
                K shards compute <i>different</i> parts of the same tick.
              </>,
              <>
                No shard reads another's records. Signals sent in tick t arrive in t + 1, after the
                barrier.
              </>,
            ],
            [
              <b>Threads in a process</b>,
              <>
                <Tag>replicas</Tag> <Tag>monitor</Tag>
              </>,
              <>Tick loop, network thread, monitor thread.</>,
              <>
                The other threads only set flags and queue requests. The tick loop alone touches the
                file and the GPU.
              </>,
            ],
            [
              <b>Chunks</b>,
              <Tag>today</Tag>,
              <>
                Not parallel: chunks go through the GPU one after another. This is what lets a shard
                be larger than GPU memory and RAM.
              </>,
              <>A chunk is a multiple of 4 neurons, so no word is split between chunks.</>,
            ],
            [
              <b>Invocations</b>,
              <Tag>today</Tag>,
              <>
                Inside a dispatch: workgroups of 256 invocations, each owning 4 neurons. One
                workgroup covers 1 024 neurons.
              </>,
              <>Below.</>,
            ],
          ]}
        />
        <H3>Why invocations don't race</H3>
        <DataTable
          head={[<>Array</>, '', <>Written by</>, <>Why it is safe</>]}
          rows={[
            [
              <>Neuron records</>,
              <Tag>today</Tag>,
              <>The invocation that owns the neuron.</>,
              <>
                17-byte records aren't word-aligned, so neighbours share a word. 4 neurons = 68
                bytes = 17 whole words: an invocation owns whole words only.
              </>,
            ],
            [
              <>Synapse records</>,
              <Tag>today</Tag>,
              <>Today: the owner of the neuron. With ticks: nobody after creation.</>,
              <>
                6 + 2·D bytes per synapse; those of an even number of dimensions share words, but
                the synapses of 4 neurons are always whole words.
              </>,
            ],
            [
              <>Inboxes</>,
              <Tag>framework</Tag>,
              <>Neuron phase: the owner. Synapse phase: anyone.</>,
              <>Atomic words. The two phases never overlap in time.</>,
            ],
            [<>Outputs</>, <Tag>framework</Tag>, <>The owner.</>, <>One whole word per neuron.</>],
            [
              <>Outbox</>,
              <Tag>framework</Tag>,
              <>Any synapse invocation.</>,
              <>
                A slot is reserved with <Code>atomicAdd</Code> on a counter. The host sizes it to
                (neurons with an output) × <Code>EDGES</Code>, so it can't overflow.
              </>,
            ],
            [
              <>Digest words, view cells</>,
              <>
                <Tag>replicas</Tag> <Tag>monitor</Tag>
              </>,
              <>Any neuron invocation.</>,
              <>Wrapping atomic sums: the same in any order.</>,
            ],
          ]}
        />
        <ul>
          <li>
            <b>Dispatch size</b> <Tag>today</Tag>: <Code>group_count(n, WORKGROUP_SIZE)</Code>{' '}
            workgroups; past 65 535 they are spread over a 2-D grid and the shader rebuilds the flat
            index <Code>gid.x + gid.y * num_workgroups.x * WORKGROUP_SIZE</Code>, guarded by{' '}
            <Code>if (i &lt; n)</Code>.
          </li>
          <li>
            <b>A dispatch can't be interrupted.</b> Ctrl-C, "committed elsewhere" and monitor
            requests all take effect between chunks.
          </li>
        </ul>
      </Section>
      <Section id="l8" title="8. GPU level: neurons, inboxes, outputs, arrays">
        <P>
          On the GPU there are no neurons, only arrays of 32-bit words. Everything above is
          arithmetic on indices.
        </P>
        <DataTable
          head={[<>Array</>, '', <>Type</>, <>Layout</>]}
          rows={[
            [
              <Code>nodes</Code>,
              <Tag>today</Tag>,
              <>
                <Code>array&lt;u32&gt;</Code>, read-write
              </>,
              <>
                Neuron n of the chunk starts at byte 17·n: word 17·n / 4, byte 17·n mod 4 inside it.
              </>,
            ],
            [
              <Code>edges</Code>,
              <Tag>today</Tag>,
              <Code>array&lt;u32&gt;</Code>,
              <>
                Synapse s = n · <Code>EDGES</Code> + i starts at byte (6 + 2·D)·s, D the number of
                dimensions. "To" is a u16 for each dimension, from byte 1.
              </>,
            ],
            [
              <Code>params</Code>,
              <Tag>today</Tag>,
              <>uniform struct</>,
              <>Node count of the chunk, edges per node.</>,
            ],
            [
              <>
                <Code>dimensions</Code>, <Code>firstPosition</Code>
              </>,
              <Tag>today</Tag>,
              <>
                <Code>array&lt;u32, 5&gt;</Code>, read
              </>,
              <>
                The space, and the position of the chunk's first neuron. Every other position is
                "first + n" in mixed radix.
              </>,
            ],
            [
              <Code>inboxes</Code>,
              <Tag>framework</Tag>,
              <Code>array&lt;atomic&lt;i32&gt;&gt;</Code>,
              <>
                Word n · <Code>CHANNELS</Code> + c, for the whole shard, on the GPU for the whole
                run.
              </>,
            ],
            [
              <Code>outputs</Code>,
              <Tag>framework</Tag>,
              <Code>array&lt;u32&gt;</Code>,
              <>Word n. 0 means nothing to send.</>,
            ],
            [
              <Code>outbox</Code>,
              <Tag>framework</Tag>,
              <>
                atomic counter + <Code>array&lt;u32&gt;</Code>
              </>,
              <>One entry per signal for another shard: target, channel, amount.</>,
            ],
            [
              <Code>batch</Code>,
              <Tag>framework</Tag>,
              <>
                <Code>array&lt;u32&gt;</Code>, read
              </>,
              <>
                Committed signals from other shards, uploaded for <Code>deliver</Code>.
              </>,
            ],
            [
              <>
                <Code>digest</Code>, <Code>inboxDigest</Code>
              </>,
              <Tag>replicas</Tag>,
              <Code>array&lt;atomic&lt;u32&gt;&gt;</Code>,
              <>4 words per block of neurons.</>,
            ],
            [
              <Code>viewCells</Code>,
              <Tag>monitor</Tag>,
              <Code>array&lt;atomic&lt;u32&gt;&gt;</Code>,
              <>2 words per cell of the picture; bound only while a page is watching.</>,
            ],
          ]}
        />
        <DataTable
          head={[<>Entry point</>, '', <>One invocation handles</>, <>What it does</>]}
          rows={[
            [
              <Code>process</Code>,
              <Tag>today</Tag>,
              <>4 neurons and their synapses</>,
              <>Placeholder: adds 1 to every version byte. The host checks each went up by 1.</>,
            ],
            [
              <Code>create</Code>,
              <Tag>framework</Tag>,
              <>4 neurons and their synapses</>,
              <>
                Calls <Code>initNeuron()</Code> and <Code>initSynapse()</Code>, writes the first
                records.
              </>,
            ],
            [
              <Code>neurons</Code>,
              <Tag>framework</Tag>,
              <>4 neurons</>,
              <>
                Takes each inbox (leaves 0), calls <Code>neuron()</Code>, writes record and output;
                adds to the digest and view cells.
              </>,
            ],
            [
              <Code>synapses</Code>,
              <Tag>framework</Tag>,
              <>the synapses of one neuron with an output</>,
              <>
                Calls <Code>synapse()</Code>; local target: <Code>atomicAdd</Code> into its inbox;
                other shard: an outbox entry.
              </>,
            ],
            [
              <Code>seal</Code>,
              <Tag>replicas</Tag>,
              <>one neuron's inbox</>,
              <>Digest of the inboxes as this shard's own synapses left them.</>,
            ],
            [
              <Code>deliver</Code>,
              <Tag>framework</Tag>,
              <>one signal of a batch</>,
              <>
                <Code>atomicAdd</Code> into the target's inbox.
              </>,
            ],
          ]}
        />
        <H3>See it run: one neuron in the arrays</H3>
        <P>
          A 4 × 4 space, 2 synapses per neuron, 1 channel. This shard owns neurons 0 to 7 as one
          chunk. Follow neuron 5, at position (1, 1). The info bytes use example model A: potential
          in bytes 0 to 3, threshold in bytes 4 to 7.
        </P>
        <ArraysSim />
        <Pre>{`// The arithmetic behind the picture (navigate.wesl today, extended for ticks)
byte b of nodes      = (nodes[b / 4] >> (8 * (b % 4))) & 0xFF          // little-endian inside a word
neuron n, info byte k = byte 17 * n + 1 + k
synapse (n, i)       : s = n * EDGES + i,  words 4 * s … 4 * s + 3,  from = s / EDGES
position of neuron n = positionAfter(firstPosition, n)                 // mixed radix, dimension 0 first
target of a synapse  : to → global index → index in this shard, or NOT_IN_CHUNK → outbox`}</Pre>
      </Section>
      <Section id="build" title="Build order across all three proposals">
        <ol className="steps">
          <li>
            <b>Monitor on files</b>
            <span>
              <Tag>monitor</Tag> Bytes screen, network screen and projection for a format-2 file.
              Needs nothing else; useful for every later step.
            </span>
          </li>
          <li>
            <b>The tick on one GPU</b>
            <span>
              <Tag>today</Tag> Built, as one <Code>tick</Code> entry point with two inbox buffers
              swapped after every tick in place of separate <Code>neurons</Code> and{' '}
              <Code>synapses</Code> passes: the model API, <Code>--model</Code> and{' '}
              <Code>--ticks</Code>, inboxes in the file (format 5), the tick loop in each tier. Also
              built: inputs from a file, a recording of the node records after every tick, and a
              Ctrl-C that ends a run at the end of a tick. Left of this step: outputs kept by a
              tick, synapses that change.
            </span>
          </li>
          <li>
            <b>Several shards</b>
            <span>
              <Tag>today</Tag> Built for shards run together by one process: the outbox, the batches
              summed in a fixed order, the barrier, and the test that K shards give the same bytes
              as one. Built for shards in processes of their own too: every shard is a replica (step
              5), the batches are fetched over the link and checked against the vote that names
              their hash. Left: the <Code>file</Code> tier for shards run together.
            </span>
          </li>
          <li>
            <b>Deterministic results</b>
            <span>
              <Tag>today</Tag> Built: batches between shards summed in a fixed order, the same bytes
              on every tier and chunk size, and <Code>spikke digest</Code>, a SHA-256 of a network's
              state computed by the host. The digest of every tick is computed on the GPU: four
              words for every block of 1024 neurons, summed by <Code>tick</Code> for the records and
              by the <Code>seal</Code> entry point for the inboxes, and the same words computed by
              the host (<Code>digest.rs</Code>) for a test to compare.
            </span>
          </li>
          <li>
            <b>Votes, first wins, stop</b>
            <span>
              <Tag>today</Tag> Built: the manifest, signed votes, the commit rule, and a replica
              that finds its tick committed by others takes their result in place of computing it.
              Ctrl-C on one replica stops all of them at the same tick. <Tag>replicas</Tag> Left:
              the cancel flag inside a tick (a replica finishes the chunk loop it is in) and{' '}
              <Code>DELTA</Code> (a result is taken whole, not only the blocks that differ).
            </span>
          </li>
          <li>
            <b>Quorum, checkpoints, rejoin</b>
            <span>
              <Tag>today</Tag> Built: a quorum for the run or for each shard, evidence of two votes
              and of two quorums, a run that stops when a tick can't be committed, files written
              every <Code>checkpoint</Code> ticks, <Code>spikke sync</Code>, and a replica that
              joins a run under way. <Tag>replicas</Tag> Left: the log of batches to replay from a
              checkpoint, a vote on the hash of the whole file, relays.
            </span>
          </li>
          <li>
            <b>Live monitor</b>
            <span>
              <Tag>today</Tag> Built: a socket per running replica that the monitor finds by the
              file's path, the replica's state, traffic per second and per peer, and records read
              between two ticks. <Tag>monitor</Tag> Left: view cells summed on the GPU, outputs, an
              event stream, a run of one process.
            </span>
          </li>
        </ol>
        <P>
          The open questions of each part are in its own document:{' '}
          <Link href="spike-propagation-proposal.html">framework</Link>,{' '}
          <Link href="replication-and-quorum-proposal.html">replicas and quorum</Link>,{' '}
          <Link href="web-monitor-proposal.html">monitor</Link>.
        </P>
      </Section>
    </>
  );
}
