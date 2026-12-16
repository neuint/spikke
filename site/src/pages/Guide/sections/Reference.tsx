import { Code, DataTable, More, P, Section } from '../../../components';
import { title } from './nav';
import { Ref } from './Ref';

/** The sections under "Reference" in the list on the left. */
export function Reference() {
  return (
    <>
      <Section id="cli" title={title('cli')} tags={[]}>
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
              <Code>spikke create NETWORK [OUT]</Code>,
              <>
                Creates the shard files of the network the YAML file <Code>NETWORK</Code> describes
                (<Ref to="netfile" />
                ): every shard beside it, or the one <Code>--shard K</Code> or{' '}
                <Code>--replica NAME</Code> names. Creates nothing when one of the files exists.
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
              <Code>spikke run NETWORK [FILE]</Code>,
              <>
                Runs this machine's shard as one replica of the run the network file describes (
                <Ref to="replicas" />
                ). Which replica: the one of <Code>--identity</Code>'s key, else{' '}
                <Code>--replica NAME</Code>, else the only replica of <Code>--shard K</Code>. A
                network file that lists no replicas runs every shard in this process, from the files
                beside it, with the WebSocket of its <Code>inputs</Code> and <Code>outputs</Code> (
                <Ref to="socket" />
                ).
              </>,
            ],
            [
              <Code>spikke sync NETWORK [FILE]</Code>,
              <>
                Brings this machine's shard file to the latest committed tick of a run under way,
                without computing.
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
              <>create with flags</>,
              <>
                Make only part K of N of the equal split, numbered from 0. Default <Code>0/1</Code>.
              </>,
            ],
            [
              <Code>--shard K</Code>,
              <>create, run, sync with a network file</>,
              <>
                Shard K of the network file, which says how many there are and what each holds: the
                file to create, or the shard whose only replica this machine is.
              </>,
            ],
            [
              <Code>--replica NAME</Code>,
              <>create, run, sync with a network file</>,
              <>
                The replica of that name in the network file: its shard, and its entry's file, key
                pair, adapter and budgets.
              </>,
            ],
            [
              <Code>--network ID</Code>,
              <>create with flags</>,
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
                ): what a new neuron and synapse hold, what a neuron does in a tick, and what a
                synapse sends and becomes. Default: the built-in one. A file runs only with the
                model that created it. Beside a network file it is refused, as <Code>--setup</Code>{' '}
                and <Code>--network</Code> are: the file's <Code>model</Code> and <Code>setup</Code>{' '}
                say them.
              </>,
            ],
            [
              <Code>--setup FILE</Code>,
              <>create</>,
              <>
                A set-up file, WESL: changes the version and the info of the records the model made
                (<Ref to="setup" />
                ). Given several times, they are applied in that order. The parts of a network need
                the same ones.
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
              <>
                Overwrite even when free disk space is below what the file may take: its size and
                what its lists may grow by.
              </>,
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
              <Code>--identity FILE</Code>,
              <>monitor, replica, sync</>,
              <>
                This machine's key pair. For a monitor it turns the link on; a replica proves it and
                signs its votes with it, and is found in the network file by it. Default for a
                replica: the <Code>identity</Code> of its entry in the network file.
              </>,
            ],
            [
              <Code>--listen HOST:PORT</Code>,
              <>monitor, replica</>,
              <>
                Accept the other machines there. A replica listens on its address in the network
                file unless this, or its entry's <Code>listen</Code>, names another.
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
              <Code>SPIKKE_TEST_CHUNK_BUDGETS</Code>, when set, makes the budgets given those of the
              chunks: a run adds what it keeps for its lists, in RAM and on the GPU, to each budget
              given.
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
              <Code>SPIKKE_TEST_REPLICA_TARGET_FAULT_AT_TICK=t</Code> flips one bit of an entry's
              source in its lists at the start of that tick, once;{' '}
              <Code>SPIKKE_TEST_REPLICA_UNREACHABLE=names</Code> makes its own connections to those
              replicas fail; <Code>SPIKKE_TEST_START_GRACE_MS</Code> and{' '}
              <Code>SPIKKE_TEST_GIVE_UP_MS</Code> shorten a replica's waits;{' '}
              <Code>SPIKKE_TEST_BALANCE_WINDOW=n</Code> makes it judge the balance of the run from
              its last <Code>n</Code> ticks, not 100.
            </li>
            <li>
              The file tier counts one step per chunk of every tick; the gpu and ram tiers count
              each chunk once when it runs a tick and once when written.
            </li>
          </ul>
        </More>
      </Section>
      <Section id="errors" title={title('errors')} tags={[]}>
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
                bytes; 6: when a tick counted in the version bytes; 7: before the synapseTarget
                section; 8: when every shard was an equal part).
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
              <>its synapseTarget section is damaged</>,
              <>
                A link of the lists leads past the end or into the heads, a list doesn't end, an
                entry is in two lists or names a source outside the space, or the free pointer isn't
                the length the header gives.
              </>,
              <>
                The file was changed outside spikke. Restore it or create it again (
                <Ref to="targets" />
                ).
              </>,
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
              <>`learn` is gone</>,
              <>
                The model declares a function named <Code>learn</Code>, from before{' '}
                <Code>synapse</Code> returned what a synapse becomes.
              </>,
              <>
                Return the synapse's new info, and where it leads, from <Code>synapse</Code> (
                <Ref to="change" />
                ).
              </>,
            ],
            [
              <>CHANGES</>,
              <>
                A model with <Code>fn change</Code> declares no <Code>CHANGES</Code>, or one that
                isn't a plain number from 1 to 16; or one declares <Code>CHANGES</Code> without{' '}
                <Code>change</Code>.
              </>,
              <>
                Write <Code>const CHANGES: u32 = 2u;</Code> beside <Code>change</Code> (
                <Ref to="change" />
                ).
              </>,
            ],
            [
              <>a tick binds 15 storage buffers</>,
              <>The GPU allows fewer storage buffers per shader stage than a tick needs.</>,
              <>
                Use another adapter (<Code>--adapter</Code>).
              </>,
            ],
            [
              <>--setup only applies when creating a file</>,
              <>
                <Code>--setup</Code> was given with a file that exists.
              </>,
              <>
                A set-up changes new records, once. Create the file again with it, or leave it out.
              </>,
            ],
            [
              <>a set-up file declares setupNeuron, setupSynapse, or both</>,
              <>The set-up file has neither function.</>,
              <>
                Write one (<Ref to="setup" />
                ).
              </>,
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
            [
              <>the synapseTarget section and room for it to double, kept whole in RAM</>,
              <>
                The lists and their room don't fit the RAM budget (<Ref to="targets" />
                ).
              </>,
              <>
                Raise <Code>--ram-budget</Code>, or split the network into shards (
                <Ref to="plan" />
                ).
              </>,
            ],
            [
              <>the incoming lists of one node and room for them to double</>,
              <>
                One neuron's view, doubled, doesn't fit the GPU budget or one binding (
                <Ref to="targets" />
                ).
              </>,
              <>
                Raise <Code>--gpu-budget</Code>, or use another adapter.
              </>,
            ],
            [
              <>the incoming lists (synapseTarget) … run again to go on</>,
              <>
                At a barrier the lists outgrew the room the run kept for them (<Ref to="targets" />
                ). The file is whole at that tick.
              </>,
              <>Run it again: the next run plans for the lists as they are.</>,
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
              <>The network file has no replica with this identity's public key.</>,
              <>
                Add the replica with <Code>key show</Code>'s output, in every copy of the network
                file.
              </>,
            ],
            [
              <>runs with a network file that describes another run</>,
              <>Two replicas were started with network files that differ.</>,
              <>
                Give every replica the same file; only a machine's own settings may differ (
                <Ref to="netfile" />
                ).
              </>,
            ],
            [
              <>--manifest is gone</>,
              <>
                A run is described by a network file now, which says what the manifest said and what
                the network is.
              </>,
              <>
                Write the network file and use <Code>spikke run NETWORK</Code>.
              </>,
            ],
            [
              <>lists no replicas, so it runs every shard in this process</>,
              <>
                <Code>run NETWORK</Code> of a network file without replicas was given a{' '}
                <Code>FILE</Code>, <Code>--shard</Code>, <Code>--replica</Code>,{' '}
                <Code>--identity</Code> or <Code>--listen</Code>, which only a replica takes.
              </>,
              <>
                Leave them out, or list the replicas in the file (<Ref to="socket" />
                ).
              </>,
            ],
            [
              <>only applies to a run of one process, and this file lists replicas</>,
              <>
                The network file has <Code>inputs</Code>, <Code>outputs</Code> or{' '}
                <Code>socket</Code> and replicas: replicas must all add a signal at the same tick,
                which a live socket can't promise.
              </>,
              <>
                Use <Code>--input FILE</Code> for replicas, or run without them.
              </>,
            ],
            [
              <>socket takes an address of this machine</>,
              <>
                <Code>socket</Code> names an address other than <Code>127.0.0.1</Code> or{' '}
                <Code>[::1]</Code>, or a host name.
              </>,
              <>
                The socket changes a run, so it only listens on this machine: reach it from
                elsewhere through a tunnel you trust.
              </>,
            ],
            [
              <>listening on ws://…</>,
              <>The socket's port is taken, often by another run.</>,
              <>
                Pick another port, or <Code>0</Code> for any free one: the run prints it.
              </>,
            ],
            [
              <>line N: … is not a key of</>,
              <>The network file has a key its format doesn't know, perhaps misspelt.</>,
              <>The message lists the keys that place takes.</>,
            ],
            [
              <>the shards hold … neurons and the space has …</>,
              <>
                The <Code>neurons</Code> of the network file's shards don't add up to the space.
              </>,
              <>
                Correct the sizes, or leave one shard without <Code>neurons</Code>: it takes what is
                left.
              </>,
            ],
            [
              <>say which one this machine is · which replica of … is this machine?</>,
              <>
                <Code>--shard K</Code> names a shard with several replicas, or nothing says which
                replica to run.
              </>,
              <>
                Pass <Code>--replica NAME</Code> or <Code>--identity FILE</Code>.
              </>,
            ],
            [
              <>is not there: it is the file of replica</>,
              <>The replica's shard file was never created on this machine.</>,
              <>
                Run the <Code>spikke create NETWORK --replica NAME</Code> the message gives.
              </>,
            ],
            [
              <>the network file gives shard … the nodes</>,
              <>
                The shard file was created for another split of the network than the network file
                describes.
              </>,
              <>Create the shard again from this network file.</>,
            ],
            [
              <>these are parts of different splits of it</>,
              <>
                The files named together don't follow each other: one doesn't start where the one
                before ends.
              </>,
              <>Name the parts of one split, created from one network file.</>,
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
              <>the network file makes '…' a replica of shard</>,
              <>The file is another shard, or another network, than the network file says.</>,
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
      <Section id="modules" title={title('modules')} tags={[]}>
        <P>
          <Code>rust/src</Code> is five layers, a folder each, and a layer uses only itself and the
          layers after it: <Code>app</Code> (the command line), <Code>commands</Code> (what the
          binary does, a module a command), <Code>engine</Code> (running a graph on this machine:
          its files and the GPU), <Code>domain</Code> (the rules, as pure code) and{' '}
          <Code>platform</Code> (the machine, which knows nothing of graphs). A folder's{' '}
          <Code>mod.rs</Code> is its contents page: what the folder is for, and each of its files
          with what it is for. No file is longer than 300 lines, and{' '}
          <Code>rust/tests/structure.rs</Code> holds these rules.
        </P>
        <DataTable
          head={[<>File</>, <>Level</>, <>Holds</>]}
          rows={[
            [
              <>
                <Code>rust/src/main.rs</Code>, <Code>app/</Code>
              </>,
              <>command line</>,
              <>
                Parse the arguments into a command, without touching the disk (<Code>cli/</Code>),
                and call it (<Code>dispatch.rs</Code>).
              </>,
            ],
            [
              <>
                <Code>rust/src/commands/create/</Code>, <Code>ticks/</Code>, <Code>digest.rs</Code>,{' '}
                <Code>key.rs</Code>
              </>,
              <>run</>,
              <>
                A new file, or the shard files of a network file; ticks of one file in place, and of
                all the shards of a network together; the digest of a network; key pairs. Each is
                safety checks, the plan print-out, then the engine.
              </>,
            ],
            [
              <>
                <Code>rust/src/engine/planning/</Code>, <Code>sections/</Code>,{' '}
                <Code>barrier/</Code>, <Code>report.rs</Code>
              </>,
              <>run</>,
              <>
                The budgets, the plan of a run and the checks before it starts; the sections between
                a file and RAM; what the host does at a tick's barrier (routing, edits, lists); what
                a run prints about itself.
              </>,
            ],
            [
              <Code>rust/src/domain/plan/</Code>,
              <>plan</>,
              <>Tier and chunk size. Pure arithmetic.</>,
            ],
            [
              <>
                <Code>rust/src/domain/model/</Code>, <Code>rust/shaders/core/api.wesl</Code>,{' '}
                <Code>model.wesl</Code>, <Code>changing.wesl</Code>, <Code>connecting.wesl</Code>,{' '}
                <Code>setup.wesl</Code>
              </>,
              <>model, setup</>,
              <>
                Compiling a model and the set-up files with the shaders, its channels and hashes;
                what a model is written with; the built-in one; the <Code>change</Code> and{' '}
                <Code>connect</Code> of a model without them; the set-up that changes nothing.
              </>,
            ],
            [
              <Code>rust/src/domain/synapse_target/</Code>,
              <>file, run</>,
              <>
                The synapseTarget section: append, remove, the barrier's moves and connects,
                compaction, the view of a chunk and the list sizes a run plans from.
              </>,
            ],
            [
              <>
                <Code>rust/src/domain/edit.rs</Code>, <Code>edge_changes.rs</Code>
              </>,
              <>run</>,
              <>
                The edits neurons ask for, their order, routing and application; the synapses
                changed since a file was last written.
              </>,
            ],
            [
              <>
                <Code>rust/src/engine/inputs.rs</Code>, <Code>recorder.rs</Code>
              </>,
              <>run</>,
              <>
                <Code>--input</Code> and <Code>--record</Code>.
              </>,
            ],
            [
              <>
                <Code>rust/src/engine/socket_io.rs</Code>,{' '}
                <Code>rust/src/domain/socket_messages.rs</Code>, <Code>node_set.rs</Code>,{' '}
                <Code>rust/src/platform/websocket/</Code>
              </>,
              <>run</>,
              <>
                The live socket of a run of one process: its messages and output frames as pure
                code, the neurons a network file names, and a WebSocket server that never waits for
                a client.
              </>,
            ],
            [
              <Code>rust/src/domain/format/</Code>,
              <>file</>,
              <>Header, dimensions, positions, shards.</>,
            ],
            [
              <Code>rust/src/engine/graph_file/</Code>,
              <>file</>,
              <>Positioned reads and writes, status flag, sync, lock; the files of one network.</>,
            ],
            [
              <>
                <Code>rust/src/platform/interrupt.rs</Code>, <Code>progress.rs</Code>,{' '}
                <Code>system.rs</Code>
              </>,
              <>run</>,
              <>Ctrl-C, progress bars, RAM, disk space, random bytes.</>,
            ],
            [
              <>
                <Code>rust/src/engine/chunk_processor/</Code>, <Code>rust/src/platform/gpu/</Code>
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
              <Code>rust/src/commands/monitor/</Code>,
              <>monitor</>,
              <>
                What is answered, the sockets, the embedded page; <Code>rust/src/engine/live/</Code>
                , the socket a run answers the monitor on, and <Code>engine/watch/</Code>, what a
                run of one process answers there.
              </>,
            ],
            [
              <>
                <Code>rust/src/platform/identity.rs</Code>, <Code>link/</Code>
              </>,
              <>link</>,
              <>Key pairs and signatures; TLS with listed keys.</>,
            ],
            [
              <>
                <Code>rust/src/domain/manifest/</Code>, <Code>rust/src/engine/network_file/</Code>
              </>,
              <>file, replicas</>,
              <>
                The network file: its YAML read as the text written, the neurons of every shard, who
                computes what and the quorums, as pure code; and the file on disk, with its paths
                and which replica of it a machine is.
              </>,
            ],
            [
              <>
                <Code>rust/src/domain/vote/</Code>, <Code>digest.rs</Code>
              </>,
              <>replicas</>,
              <>Signed votes and the commit rule; the digest of a tick on the host. All pure.</>,
            ],
            [
              <Code>rust/src/domain/balance/</Code>,
              <>replicas</>,
              <>
                What a replica finds out about the balance of its run from the ticks it measured: a
                shard that holds the network back or waits, a replica slower than its group, and the
                shard sizes that would even the ticks. Pure: times come in as numbers.
              </>,
            ],
            [
              <>
                <Code>rust/src/commands/replica/</Code>, <Code>rust/src/domain/traffic.rs</Code>,{' '}
                <Code>events.rs</Code>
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
                <Code>rust/tests/cli.rs</Code>, <Code>rust/src/engine/shader_tests/</Code>,{' '}
                <Code>rust/tests/structure.rs</Code>
              </>,
              <>tests</>,
              <>
                End-to-end runs of the binary; the shader helpers against the host; the layers of{' '}
                <Code>rust/src</Code>.
              </>,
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
                The end of a tick: every shard's result is committed, its signals are delivered, its
                edits applied and its lists changed. The only moment a file is written or a run
                stops.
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
              <b>Compaction</b>,
              <>
                Writing the lists again with no hole, at a barrier whose holes take more bytes than
                the entries.
              </>,
            ],
            [
              <b>Connect</b>,
              <>
                A synapse a neuron adds in a tick with the model's <Code>connect</Code>: an entry in
                its destination's list, with no record.
              </>,
            ],
            [
              <b>Digest</b>,
              <>
                A fingerprint of state: of a whole network (<Code>spikke digest</Code>), or of one
                tick's result, which replicas vote on.
              </>,
            ],
            [<b>Dispatch</b>, <>One run of the compute shader over a chunk.</>],
            [
              <b>Edit</b>,
              <>
                A change of a synapse a neuron asks for with <Code>change</Code>: its info, where it
                leads, or both. Applied at the barrier, in a fixed order.
              </>,
            ],
            [<b>Frame</b>, <>The records of one tick in a recording.</>],
            [<b>Hole</b>, <>The zeros a removed entry leaves in the lists, until a compaction.</>],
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
              <b>List (incoming)</b>,
              <>
                The synapses that lead to a neuron, in the synapseTarget section: an entry for each,
                its source and index.
              </>,
            ],
            [<b>Model</b>, <>The WESL file that says what a neuron and a synapse hold and do.</>],
            [<b>Network</b>, <>All shards with the same network id.</>],
            [
              <b>Network file</b>,
              <>
                The YAML file that describes a network and its run: the space, the neurons of every
                shard, the replicas with their keys, and the quorums.
              </>,
            ],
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
            [
              <b>Set-up file</b>,
              <>
                A WESL file that changes the version and the info of new records when a file is
                created (<Code>--setup</Code>).
              </>,
            ],
            [
              <b>Shard</b>,
              <>One of the N parts of a network, of any size, in a file of its own.</>,
            ],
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
            [
              <b>View of the lists</b>,
              <>
                The lists of a chunk's neurons in the layout of the section, which the GPU holds
                while it runs the chunk.
              </>,
            ],
            [<b>Vote</b>, <>A replica's signed digest of its result of one tick.</>],
            [
              <b>Version byte</b>,
              <>
                The first byte of every record: which kind of neuron or synapse it is. 0, or what a
                set-up file gave it; a tick reads it and never writes it.
              </>,
            ],
            [<b>Workgroup</b>, <>256 invocations that the GPU schedules together.</>],
          ]}
        />
      </Section>
    </>
  );
}
