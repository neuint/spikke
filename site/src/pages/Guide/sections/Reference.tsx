import { Code, DataTable, More, Note, Section } from '../../../components';
import { Link } from '../../../ds';
import { title } from './nav';
import { Ref } from './Ref';

/** The sections under "Reference" in the list on the left. */
export function Reference() {
  return (
    <>
      <Section id="planned" title={title('planned')} tags={['planned']}>
        <Note tone="warning">
          Nothing in the "planned" half of each line is code yet. Each line names the document in{' '}
          <Code>docs/architecture/</Code> that describes it; those documents are proposals, and
          where the code went another way, this guide says what was built.
        </Note>
        <DataTable
          head={[<>Part</>, <>In short</>, <>Document</>]}
          rows={[
            [
              <>More of the replica protocol</>,
              <>
                Built (<Ref to="replicas" />
                ): replicas, votes, quorum, stop, sync (which needn't hold the shard in RAM), taking
                only the blocks that differ, computing a tick again, the log, the <Code>file</Code>{' '}
                tier, changing the replicas of a run, connections kept for many questions, and
                replicas that pass questions on between two that can't reach each other, over up to
                three of them. Planned: nothing more of it.
              </>,
              <Link href="architecture/replication-and-quorum-proposal.html">
                replication-and-quorum-proposal
              </Link>,
            ],
            [
              <>More of the live monitor</>,
              <>
                Built (<Ref to="monitor" />
                ): files, running replicas and runs of one process with their state, traffic by the
                second and by the minute, events as they happen, records and outputs; the history
                and the events of a file's last run when nothing runs it, which outlive a reboot and
                follow a file that is moved. Planned: nothing more of it.
              </>,
              <Link href="architecture/web-monitor-proposal.html">web-monitor-proposal</Link>,
            ],
            [
              <>All of it on one page</>,
              <>How the planned parts fit the built ones.</>,
              <Link href="architecture/architecture-overview.html">architecture-overview</Link>,
            ],
          ]}
        />
      </Section>
      <Section id="cli" title={title('cli')} tags={['built']}>
        <DataTable
          head={[<>Command</>, <>Does</>]}
          rows={[
            [
              <Code>spikke SPACE EDGES [OUT]</Code>,
              <>
                Creates <Code>OUT</Code> (default <Code>graph.bin</Code>, or{' '}
                <Code>graph.KofN.bin</Code> for a shard) with every neuron and synapse as the model
                makes them. Refuses an <Code>OUT</Code> that exists.
              </>,
            ],
            [
              <Code>spikke PATH…</Code>,
              <>
                Runs ticks of an existing file in place (one, or <Code>--ticks N</Code>). Name every
                part of a network to run them together.
              </>,
            ],
            [
              <Code>spikke PATH --manifest FILE --identity FILE</Code>,
              <>
                Runs one shard file as one replica of a run of several processes (
                <Ref to="replicas" />
                ).
              </>,
            ],
            [
              <Code>spikke sync PATH --manifest FILE --identity FILE</Code>,
              <>
                Brings a shard file to the latest committed tick of a run under way, without
                computing.
              </>,
            ],
            [
              <Code>spikke digest PATH…</Code>,
              <>
                Prints the tick and a SHA-256 of the state of a network, given as one file or as all
                its parts: the same for both, and the same after the same ticks in any tier and on
                any machine. Only reads.
              </>,
            ],
            [<Code>spikke info</Code>, <>Lists the GPUs (adapters) and their limits.</>],
            [
              <>
                <Code>spikke key new FILE</Code> · <Code>key show FILE</Code>
              </>,
              <>Makes a key pair, or prints the public key of one.</>,
            ],
            [<Code>spikke monitor [PATH…]</Code>, <>Serves the web page over those files.</>],
            [<Code>spikke --help</Code>, <>Prints all of this.</>],
          ]}
        />
        <DataTable
          head={[<>Option</>, <>Applies to</>, <>Meaning</>]}
          rows={[
            [
              <Code>--shard K/N</Code>,
              <>create</>,
              <>
                Make only part K of N, numbered from 0. Default <Code>0/1</Code>.
              </>,
            ],
            [
              <Code>--network ID</Code>,
              <>create</>,
              <>
                The network this part belongs to (up to 16 hex digits). Default: a new random id.
              </>,
            ],
            [<Code>--ticks NUMBER</Code>, <>run</>, <>How many ticks to run. Default 1.</>],
            [
              <Code>--input FILE</Code>,
              <>run, replica</>,
              <>
                Signals from outside, one per line as <Code>TICK NODE CHANNEL AMOUNT</Code> (
                <Ref to="feeds" />
                ).
              </>,
            ],
            [
              <Code>--record FILE</Code>,
              <>run, replica</>,
              <>
                Appends the node records after every tick to the new file <Code>FILE</Code>.{' '}
                <Code>--record-nodes FIRST..END</Code> records only that range.
              </>,
            ],
            [
              <Code>--record-outputs FILE</Code>,
              <>run, replica</>,
              <>
                Appends what every neuron returned as its output in every tick, 4 bytes each, to the
                new file <Code>FILE</Code> (<Ref to="feeds" />
                ). Takes the range of <Code>--record-nodes</Code> too.
              </>,
            ],
            [
              <Code>--model FILE</Code>,
              <>create, run</>,
              <>
                The model, a WESL file (<Ref to="model" />
                ). Default: the built-in one. A file runs only with the model that created it.
              </>,
            ],
            [
              <Code>--ram-budget SIZE</Code>,
              <>create, run</>,
              <>
                Host memory to use. Default: half of the RAM. Sizes take <Code>K</Code>,{' '}
                <Code>M</Code>, <Code>G</Code>.
              </>,
            ],
            [
              <Code>--gpu-budget SIZE</Code>,
              <>create, run</>,
              <>
                GPU memory per chunk. Default: see <Ref to="plan" />. The inboxes of the whole file
                (4 bytes per channel per neuron, twice) stay on the GPU on top of it.
              </>,
            ],
            [
              <Code>--adapter NAME</Code>,
              <>create, run</>,
              <>
                Use the GPU whose <Code>info</Code> line contains NAME (any case):{' '}
                <Code>--adapter intel</Code>, <Code>--adapter "radeon pro"</Code>. An adapter whose
                name is exactly NAME wins; otherwise exactly one line must match, or the run is
                refused with the candidates. Default: the high-performance adapter.
              </>,
            ],
            [
              <Code>--allow-low-disk</Code>,
              <>run</>,
              <>Overwrite even when free disk space is below the file's size.</>,
            ],
            [
              <Code>--port NUMBER</Code>,
              <>monitor</>,
              <>The browser's port on 127.0.0.1. Default: any free port.</>,
            ],
            [
              <Code>--dev-origin URL</Code>,
              <>monitor</>,
              <>One more origin whose pages may read the answers.</>,
            ],
            [
              <Code>--manifest FILE</Code>,
              <>replica, sync</>,
              <>
                The run: its network, replicas, quorums and checkpoints. The same file for every
                replica.
              </>,
            ],
            [
              <Code>--identity FILE</Code>,
              <>monitor, replica, sync</>,
              <>
                This machine's key pair. For a monitor it turns the link on; a replica proves it and
                signs its votes with it.
              </>,
            ],
            [
              <Code>--listen HOST:PORT</Code>,
              <>monitor, replica</>,
              <>
                Accept the other machines there. A replica listens on its address in the manifest
                unless this names another.
              </>,
            ],
            [
              <Code>--peers FILE</Code>,
              <>monitor</>,
              <>
                The other machines: <Code>NAME ADDRESS KEY</Code> per line, <Code>#</Code> starts a
                comment.
              </>,
            ],
            [
              <Code>--name NAME</Code>,
              <>monitor</>,
              <>
                What this machine's files are listed under. Default <Code>local</Code>.
              </>,
            ],
          ]}
        />
        <ul>
          <li>Options may appear anywhere on the line, each at most once.</li>
          <li>An option that doesn't apply to the command is an error, not ignored.</li>
          <li>
            <Code>SIZE</Code> is bytes, or a number with <Code>K</Code>, <Code>M</Code> or{' '}
            <Code>G</Code> (powers of 1024). <Code>SPACE</Code> is sizes joined by <Code>x</Code>,
            one for each dimension and each from 1 to 65 536; the network they give has fewer than
            2^64 neurons.
          </li>
          <li>
            A run prints the GPU, the graph, the model with the tick, the plan and a last line
            starting with <Code>done:</Code> on stdout. Warnings, progress bars and errors go to
            stderr.
          </li>
          <li>
            The exit status is 0 on success (also for a run that a Ctrl-C ended at a tick), 1 on an
            error, 130 after a second Ctrl-C.
          </li>
          <li>
            <Code>WGPU_BACKEND=vulkan</Code> (an environment variable of wgpu) forces a backend.{' '}
            <Code>SPIKKE_RUN_DIR</Code> names the directory of the sockets runs answer the monitor
            on, and <Code>SPIKKE_STATE_DIR</Code> the directory of what runs keep for afterwards (
            <Ref to="monitor" />
            ); with only the first, both are there.
          </li>
          <li>macOS and Linux only.</li>
        </ul>
        <More title="Test-only environment hooks (never set them in real runs)">
          <ul>
            <li>
              <Code>SPIKKE_TEST_FREE_DISK_BYTES=n</Code> replaces the measured free disk space.
            </li>
            <li>
              <Code>SPIKKE_TEST_INTERRUPT_AFTER_CHUNKS=k</Code> acts as Ctrl-C right after chunk
              step <Code>k</Code>.
            </li>
            <li>
              <Code>SPIKKE_TEST_QUIT_AFTER_CHUNKS=k</Code> acts as two Ctrl-Cs after chunk step{' '}
              <Code>k</Code>.
            </li>
            <li>
              <Code>SPIKKE_TEST_REPLICA_DELAY_MS=n</Code> makes a replica wait before it computes
              each tick; <Code>SPIKKE_TEST_REPLICA_LIE_FROM_TICK=t</Code> makes it vote for a result
              it didn't compute; <Code>SPIKKE_TEST_REPLICA_FAULT_AT_TICK=t</Code> flips one bit of
              what it computed in that tick, once;{' '}
              <Code>SPIKKE_TEST_REPLICA_UNREACHABLE=names</Code> makes its own connections to those
              replicas fail; <Code>SPIKKE_TEST_START_GRACE_MS</Code> and{' '}
              <Code>SPIKKE_TEST_GIVE_UP_MS</Code> shorten a replica's waits.
            </li>
            <li>
              The file tier counts one step per chunk of every tick; the gpu and ram tiers count
              each chunk once when it runs a tick and once when written.
            </li>
          </ul>
        </More>
      </Section>
      <Section id="errors" title={title('errors')} tags={['built']}>
        <DataTable
          head={[<>Message contains</>, <>Cause</>, <>What to do</>]}
          rows={[
            [
              <>not a spikke graph file</>,
              <>
                The first 8 bytes aren't <Code>SPIKKEGR</Code>.
              </>,
              <>Wrong file.</>,
            ],
            [
              <>unsupported graph file version</>,
              <>
                Made by another format version (2: before shards; 3: when every synapse was 16
                bytes).
              </>,
              <>Create the file again.</>,
            ],
            [
              <>an earlier run was interrupted while writing this file</>,
              <>The status flag still says "being written".</>,
              <>The contents can't be trusted. Restore or create again.</>,
            ],
            [
              <>truncated or damaged</>,
              <>Status, shard, dimensions or length don't fit together.</>,
              <>The file was cut or changed outside spikke.</>,
            ],
            [
              <>unexpected record sizes</>,
              <>
                The neuron record size isn't 17, or the synapse record size isn't what the file's
                dimensions need.
              </>,
              <>Use the build that made it.</>,
            ],
            [
              <>is in use by another spikke run</>,
              <>Another run holds the lock.</>,
              <>Wait for it.</>,
            ],
            [
              <>exists; pass it alone to process it in place</>,
              <>Creating would overwrite.</>,
              <>Choose another name, or run it.</>,
            ],
            [
              <>needs … free; … free on its disk</>,
              <>Not enough disk space.</>,
              <>
                Free space; in place, <Code>--allow-low-disk</Code>.
              </>,
            ],
            [
              <>more than the GPU budget / the RAM budget / per-buffer limit</>,
              <>One neuron with its synapses doesn't fit a bound.</>,
              <>Raise the budget or use fewer synapses per neuron.</>,
            ],
            [<>would be empty</>, <>More shards than neurons.</>, <>Use fewer shards.</>],
            [
              <>workgroups exceed the device limit</>,
              <>A chunk needs more than 65 535² workgroups.</>,
              <>
                Lower <Code>--gpu-budget</Code>.
              </>,
            ],
            [
              <>can be read by other users, so its key is not secret</>,
              <>The key file's permissions are too open.</>,
              <>
                <Code>chmod 600</Code>, or make a new key.
              </>,
            ],
            [
              <>the peers file lists this machine's own key</>,
              <>A machine listed itself.</>,
              <>List only the others.</>,
            ],
            [
              <>did not prove the key listed for it</>,
              <>Something else answers at that address, or the key in the peers file is wrong.</>,
              <>
                Compare with <Code>key show</Code> on that machine.
              </>,
            ],
            [
              <>does not list this machine's key</>,
              <>The other machine's peers file lacks your key.</>,
              <>Add your public key there and restart its monitor.</>,
            ],
            [
              <>lists no replica with the key of</>,
              <>The manifest has no line with this identity's public key.</>,
              <>
                Add the replica with <Code>key show</Code>'s output, in every copy of the manifest.
              </>,
            ],
            [
              <>runs with another manifest</>,
              <>Two replicas were started with manifests that differ.</>,
              <>Give every replica the same file.</>,
            ],
            [
              <>run with other signals from outside</>,
              <>
                Two replicas were started with different <Code>--input</Code> files, or only one
                with one. The run is stopped for every replica.
              </>,
              <>Give every replica the same input file, or none.</>,
            ],
            [
              <>the manifest makes '…' a replica of shard</>,
              <>The file is another shard, or another network, than the manifest says.</>,
              <>Run each replica on a copy of its own shard's file.</>,
            ],
            [
              <>can't be committed</>,
              <>Every replica of a shard voted and no quorum of them agrees.</>,
              <>
                A replica computes something else: another GPU that rounds floats differently, a
                damaged file, or a lie. The votes in the message say who differs.
              </>,
            ],
            [
              <>is not the committed one</>,
              <>This replica's result of a tick lost the vote.</>,
              <>
                It took the committed result and went on. If it keeps happening, its hardware or its
                file is at fault.
              </>,
            ],
            [
              <>holds a part of a result and is marked "being written": run spikke sync again</>,
              <>
                <Code>sync</Code> was interrupted, or lost the replicas it was taking a result from,
                after it began to write.
              </>,
              <>Run it again while the shard's replicas are up.</>,
            ],
            [
              <>A sync needs a run of the shard's replicas under way</>,
              <>
                <Code>sync</Code> found no replica of the shard with a committed result.
              </>,
              <>Start the run, then sync.</>,
            ],
            [
              <>missing or wrong token (401)</>,
              <>The page was opened without the printed link.</>,
              <>Open the link the monitor printed.</>,
            ],
            [
              <>a graph file has no outputs (404)</>,
              <>
                No file holds outputs: only a replica that is running has those of its latest tick.
              </>,
              <>
                Look while the replica runs, or record them with <Code>--record-outputs</Code>.
              </>,
            ],
          ]}
        />
      </Section>
      <Section id="modules" title={title('modules')} tags={['built']}>
        <DataTable
          head={[<>File</>, <>Level</>, <>Holds</>]}
          rows={[
            [
              <>
                <Code>rust/src/main.rs</Code>, <Code>cli.rs</Code>
              </>,
              <>command line</>,
              <>Parse the arguments into a command, without touching the disk.</>,
            ],
            [
              <Code>rust/src/run.rs</Code>,
              <>run</>,
              <>Safety checks, the plan print-out, the chunk loops of each tier.</>,
            ],
            [<Code>rust/src/plan.rs</Code>, <>plan</>, <>Tier and chunk size. Pure arithmetic.</>],
            [
              <>
                <Code>rust/src/model.rs</Code>, <Code>rust/shaders/api.wesl</Code>,{' '}
                <Code>model.wesl</Code>
              </>,
              <>model</>,
              <>
                Compiling a model with the shaders, its channels and hash; what a model is written
                with; the built-in one.
              </>,
            ],
            [
              <>
                <Code>rust/src/inputs.rs</Code>, <Code>recorder.rs</Code>
              </>,
              <>run</>,
              <>
                <Code>--input</Code> and <Code>--record</Code>.
              </>,
            ],
            [
              <Code>rust/src/format.rs</Code>,
              <>file</>,
              <>Header, dimensions, positions, shards.</>,
            ],
            [
              <Code>rust/src/graph_file.rs</Code>,
              <>file</>,
              <>Positioned reads and writes, status flag, sync, lock.</>,
            ],
            [
              <>
                <Code>rust/src/interrupt.rs</Code>, <Code>progress.rs</Code>, <Code>system.rs</Code>
              </>,
              <>run</>,
              <>Ctrl-C, progress bars, RAM, disk space, random bytes.</>,
            ],
            [
              <>
                <Code>rust/src/chunk_processor.rs</Code>, <Code>gpu.rs</Code>
              </>,
              <>GPU step</>,
              <>One chunk on the GPU; adapter, pipeline, buffers, timed dispatch.</>,
            ],
            [
              <>
                <Code>rust/shaders/*.wesl</Code>, <Code>build.rs</Code>
              </>,
              <>shader</>,
              <>The compute shader and its compilation.</>,
            ],
            [
              <>
                <Code>rust/src/monitor.rs</Code>, <Code>monitor_server.rs</Code>,{' '}
                <Code>web_assets.rs</Code>
              </>,
              <>monitor</>,
              <>
                What is answered, the sockets, the embedded page; <Code>rust/src/live.rs</Code>, the
                socket a run answers the monitor on, and <Code>watch.rs</Code>, what a run of one
                process answers there.
              </>,
            ],
            [
              <>
                <Code>rust/src/identity.rs</Code>, <Code>link.rs</Code>
              </>,
              <>link</>,
              <>Key pairs and signatures; TLS with listed keys.</>,
            ],
            [
              <>
                <Code>rust/src/manifest.rs</Code>, <Code>vote.rs</Code>, <Code>digest.rs</Code>
              </>,
              <>replicas</>,
              <>
                Who computes what and the quorums; signed votes and the commit rule; the digest of a
                tick on the host. All pure.
              </>,
            ],
            [
              <>
                <Code>rust/src/replica.rs</Code>, <Code>traffic.rs</Code>, <Code>events.rs</Code>
              </>,
              <>replicas</>,
              <>
                One replica of a run: the tick with its barrier, taking results, stop, sync; what it
                exchanged, by the second and by the minute; what happened in the run.
              </>,
            ],
            [
              <Code>web/src/domain/</Code>,
              <>page</>,
              <>
                <Code>space</Code>, <Code>record</Code>, <Code>replica</Code>, <Code>network</Code>,{' '}
                <Code>traffic</Code>, <Code>event</Code>: pure logic.
              </>,
            ],
            [
              <>
                <Code>web/src/features/</Code>, <Code>pages/</Code>
              </>,
              <>page</>,
              <>One capability each; the three screens.</>,
            ],
            [
              <>
                <Code>rust/tests/cli.rs</Code>, <Code>rust/src/shader_tests.rs</Code>
              </>,
              <>tests</>,
              <>End-to-end runs of the binary; the shader helpers against the host.</>,
            ],
          ]}
        />
      </Section>
      <Section id="glossary" title={title('glossary')} tags={[]}>
        <DataTable
          head={[<>Word</>, <>Meaning</>]}
          rows={[
            [<b>Adapter</b>, <>A GPU as WebGPU sees it.</>],
            [
              <b>Barrier</b>,
              <>
                The end of a tick: every shard's result is committed and its signals are delivered.
                The only moment a file is written or a run stops.
              </>,
            ],
            [<b>Binding</b>, <>A buffer as the shader sees it, by number.</>],
            [
              <b>Channel</b>,
              <>One of the 1 to 16 inbox values of a neuron; the model says how many.</>,
            ],
            [<b>Checkpoint</b>, <>A tick at which every replica of a run writes its file.</>],
            [
              <b>Chunk</b>,
              <>
                A run of consecutive neurons with their synapses that goes through the GPU in one
                dispatch.
              </>,
            ],
            [<b>Commit</b>, <>A quorum of equal votes for one tick of one shard.</>],
            [
              <b>Digest</b>,
              <>
                A fingerprint of state: of a whole network (<Code>spikke digest</Code>), or of one
                tick's result, which replicas vote on.
              </>,
            ],
            [<b>Dispatch</b>, <>One run of the compute shader over a chunk.</>],
            [<b>Frame</b>, <>The records of one tick in a recording.</>],
            [
              <b>Inbox</b>,
              <>
                What a neuron was sent in the last tick and reads in the next: an i32 per channel.
              </>,
            ],
            [
              <b>Info bytes</b>,
              <>The bytes of a record that belong to the model: 16 of a neuron, 5 of a synapse.</>,
            ],
            [
              <b>Input</b>,
              <>A signal from outside the network, added to an inbox at a given tick.</>,
            ],
            [<b>Invocation</b>, <>One GPU thread of a dispatch; it owns 4 neurons.</>],
            [
              <b>Manifest</b>,
              <>The file that lists a run's replicas, their keys and the quorums.</>,
            ],
            [
              <b>Learning</b>,
              <>
                Synapses that change: a model with a <Code>learn</Code> function gives every synapse
                new info bytes in every tick.
              </>,
            ],
            [<b>Model</b>, <>The WESL file that says what a neuron and a synapse hold and do.</>],
            [<b>Network</b>, <>All shards with the same network id.</>],
            [
              <b>Outbox</b>,
              <>Where a shard's signals to neurons of other shards wait for the barrier.</>,
            ],
            [
              <b>Output</b>,
              <>
                What a neuron's function returns besides its info: 0, or what it sends. Kept for the
                tick it was returned in, for recordings and the monitor; never in a graph file.
              </>,
            ],
            [<b>Neuron / node</b>, <>A 17-byte record at one point of the space.</>],
            [<b>Peer</b>, <>Another machine's monitor, listed with its key.</>],
            [<b>Quorum</b>, <>How many replicas of a shard must vote the same for a tick.</>],
            [<b>Replica</b>, <>One process that computes one whole shard.</>],
            [<b>Shard</b>, <>One of N equal parts of a network, in a file of its own.</>],
            [
              <b>Signal</b>,
              <>A channel and an amount that a synapse adds to a neuron's next inbox.</>,
            ],
            [
              <b>Space</b>,
              <>The grid the neurons fill, of as many dimensions as its sizes name.</>,
            ],
            [
              <b>Synapse / edge</b>,
              <>
                A record of 6 bytes + 2 for each dimension of the space that leads from its neuron
                to the position in "to".
              </>,
            ],
            [
              <b>Tick</b>,
              <>One step of the whole network: every neuron reads, computes and sends once.</>,
            ],
            [<b>Tier</b>, <>Where the data lives during a run: gpu, ram or file.</>],
            [<b>View</b>, <>A copy of a run's records between two ticks, for the monitor.</>],
            [<b>Vote</b>, <>A replica's signed digest of its result of one tick.</>],
            [
              <b>Version byte</b>,
              <>
                The first byte of every record. A neuron's goes up by one in every tick; a synapse's
                is 0.
              </>,
            ],
            [<b>Workgroup</b>, <>256 invocations that the GPU schedules together.</>],
          ]}
        />
      </Section>
    </>
  );
}
