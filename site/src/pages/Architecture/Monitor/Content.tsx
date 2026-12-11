import { Code, DataTable, Figure, H3, Note, P, Pre, Section, Summary } from '../../../components';
import { Link } from '../../../ds';
import { BytesSim } from './sims/BytesSim';
import { SpaceSim } from './sims/SpaceSim';
import { TrafficSim } from './sims/TrafficSim';

/** The text of the page; the interactive parts are in `sims/`. */
export function Content() {
  return (
    <>
      <Summary title="The proposal in seven points">
        <ul>
          <li>
            <b>One command, one page.</b> <Code>spikke monitor</Code> starts a small web server on{' '}
            <Code>127.0.0.1</Code> and prints a link. It is part of the <Code>spikke</Code> binary;
            the page is built from <Code>web/</Code> and embedded in it.
          </li>
          <li>
            <b>It finds what is on this machine by itself.</b> Every running replica writes a small
            entry into a directory and opens a local socket. The monitor lists them, plus graph
            files you point it at.
          </li>
          <li>
            <b>Screen 1, machine:</b> every local replica with its shard, tick and state, and the
            bytes going in and out per second, per peer and per message type.
          </li>
          <li>
            <b>Screen 2, network:</b> the neurons drawn in their space. 1, 2 and 3 dimensions
            directly; 4 dimensions and more through a projection into 3 that you can slice and turn.
          </li>
          <li>
            <b>Screen 3, bytes:</b> any range of neurons, synapses, inboxes (inputs), outputs and
            signal batches, as hex with every field coloured and decoded.
          </li>
          <li>
            <b>It only reads, and only what one committed tick left behind.</b> A replica answers
            the monitor at the barrier between two ticks, so a picture never mixes two ticks.
          </li>
          <li>
            <b>Part of it can be built today.</b> Screens 2 and 3 work on a graph file of the
            current format. Traffic, inboxes and outputs need version 3 and the replica protocol
            first.
          </li>
        </ul>
      </Summary>
      <Note tone="highlight" title="What is built of this proposal">
        <P>
          The page, the files, the linked monitors and the live view of running replicas are in the
          repository and tested; the <Link href="../guide.html#monitor">guide</Link> describes them
          as they are. Where the code differs from this text:
        </P>
        <ul>
          <li>
            There is no registry of running replicas. A replica listens on a Unix socket named after
            its file, and the monitor asks there for each file it was started with: it shows the
            files you name, not whatever runs on the machine.
          </li>
          <li>
            Records are read from a copy the replica makes between two ticks while the monitor asks,
            not from GPU buffers at the barrier, and there are no view cells: the page reads records
            as it does from a file.
          </li>
          <li>
            Traffic is polled once a second: bytes of the protocol in each of the last 30 seconds,
            and per peer in the last one. There is no event stream and no <Code>seconds</Code>{' '}
            parameter.
          </li>
          <li>
            A tick keeps no outputs, so that section is empty; a run of one process has no live
            view.
          </li>
        </ul>
      </Note>
      <Section id="s1" title="1. Requirements, as understood">
        <DataTable
          head={[<>#</>, <>Requirement</>, <>How the design answers it</>]}
          rows={[
            [
              <>W1</>,
              <>A web application that shows all instances and replicas on my machine.</>,
              <>
                A local registry of running replicas and one monitor process that reads it (sections
                2 and 3).
              </>,
            ],
            [
              <>W2</>,
              <>Incoming and outgoing traffic.</>,
              <>
                The replica's network layer counts bytes per peer and message type; the monitor
                draws them live (section 3).
              </>,
            ],
            [
              <>W3</>,
              <>See my network, at least the part my replicas hold, in 2 and 3 dimensions.</>,
              <>
                A WebGPU view of the shard's space, with levels of detail for large shards (section
                4).
              </>,
            ],
            [
              <>W4</>,
              <>For more dimensions, a projection into 3-dimensional space.</>,
              <>
                One 3 × 5 projection matrix, with two ways to use it: slice and turn (section 4).
              </>,
            ],
            [
              <>W5</>,
              <>Show any part of the nodes, edges, inputs and outputs in bytes.</>,
              <>
                A byte inspector fed by range reads from the file, the RAM or the GPU of a replica
                (section 5).
              </>,
            ],
          ]}
        />
        <P>
          <b>"Inputs" and "outputs"</b> are read here as version 3's per-neuron inbox (4 bytes ×{' '}
          <Code>CHANNELS</Code>) and output (4 bytes), plus the signal batches that cross between
          shards. If you meant external input fed into the network, that is question 2 at the end.
        </P>
      </Section>
      <Section id="s2" title="2. Architecture">
        <H3>Three ways to build it</H3>
        <DataTable
          head={[<>Approach</>, <>For</>, <>Against</>]}
          rows={[
            [
              <b>A. Every replica serves its own page</b>,
              <>No extra process.</>,
              <span className="cost">
                One port and one tab per replica. No view of the machine. Nothing to look at when a
                replica isn't running.
              </span>,
            ],
            [
              <>
                <b>B. One monitor process per machine</b> <span className="ok">(proposed)</span>
              </>,
              <>
                One page for everything local. Works on files with no replica running. A crashing
                monitor can't hurt a run.
              </>,
              <>A small local protocol between monitor and replicas.</>,
            ],
            [
              <b>C. A static page that opens files in the browser</b>,
              <>No server at all.</>,
              <span className="cost">
                No live state, no traffic, no GPU buffers. Covers W5 for files only.
              </span>,
            ],
          ]}
        />
        <Figure
          caption={
            <>
              The monitor never talks to other machines. Remote replicas appear as names on the
              traffic screen, with what the local replicas exchanged with them.
            </>
          }>
          <svg
            viewBox="0 0 920 430"
            role="img"
            aria-label="Browser, monitor process, replicas and files on one machine">
            <defs>
              <marker
                id="ah"
                viewBox="0 0 10 10"
                refX="9"
                refY="5"
                markerWidth="7"
                markerHeight="7"
                orient="auto-start-reverse">
                <path className="head" d="M0 0L10 5L0 10z" />
              </marker>
            </defs>
            <rect className="lane" x="10" y="10" width="900" height="330" rx="10" />
            <text className="t-soft" x="24" y="32">
              your machine
            </text>
            <rect className="vio" x="40" y="50" width="220" height="90" rx="8" />
            <text className="t-title" x="56" y="76">
              browser tab
            </text>
            <text className="t-soft" x="56" y="97">
              page + WebGPU drawing
            </text>
            <text className="t-soft" x="56" y="115">
              http://127.0.0.1:7700/?token=…
            </text>
            <rect className="acc" x="350" y="50" width="220" height="90" rx="8" />
            <text className="t-title" x="366" y="76">
              spikke monitor
            </text>
            <text className="t-soft" x="366" y="97">
              serves the page · JSON · bytes
            </text>
            <text className="t-soft" x="366" y="115">
              live updates as an event stream
            </text>
            <path className="wire" markerStart="url(#ah)" markerEnd="url(#ah)" d="M260 95H350" />
            <text className="t-soft t-mid" x="305" y="86">
              HTTP
            </text>
            <rect className="box" x="660" y="50" width="220" height="90" rx="8" />
            <text className="t-title" x="676" y="76">
              registry directory
            </text>
            <text className="t-soft" x="676" y="97">
              one entry per running replica:
            </text>
            <text className="t-soft" x="676" y="115">
              name, pid, file, socket path
            </text>
            <path className="wire dash" markerEnd="url(#ah)" d="M570 95H660" />
            <text className="t-soft t-mid" x="615" y="86">
              reads
            </text>
            <rect className="box" x="40" y="200" width="250" height="120" rx="8" />
            <text className="t-title" x="56" y="226">
              replica 0a (running)
            </text>
            <text className="t-soft" x="56" y="247">
              tick loop · network thread
            </text>
            <text className="t-soft" x="56" y="265">
              traffic counters
            </text>
            <text className="t-soft" x="56" y="283">
              monitor socket, answered
            </text>
            <text className="t-soft" x="56" y="301">
              at the barrier
            </text>
            <rect className="box" x="320" y="200" width="250" height="120" rx="8" />
            <text className="t-title" x="336" y="226">
              replica 1a (running)
            </text>
            <text className="t-soft" x="336" y="247">
              the same
            </text>
            <rect className="box" x="600" y="200" width="280" height="120" rx="8" />
            <text className="t-title" x="616" y="226">
              net.1of2.bin (no replica running)
            </text>
            <text className="t-soft" x="616" y="247">
              the monitor reads the file itself,
            </text>
            <text className="t-soft" x="616" y="265">
              read-only, under a shared lock
            </text>
            <path
              className="wire"
              markerStart="url(#ah)"
              markerEnd="url(#ah)"
              d="M400 140L180 200"
            />
            <path
              className="wire"
              markerStart="url(#ah)"
              markerEnd="url(#ah)"
              d="M460 140L445 200"
            />
            <path className="wire" markerEnd="url(#ah)" d="M520 140L720 200" />
            <text className="t-soft" x="196" y="172">
              Unix sockets
            </text>
            <text className="t-soft" x="640" y="172">
              positioned reads
            </text>
            <rect className="warm" x="40" y="360" width="250" height="56" rx="8" />
            <text className="t-title" x="56" y="384">
              GPU of 0a
            </text>
            <text className="t-soft" x="56" y="403">
              inboxes · outputs · view cells
            </text>
            <path className="wire" markerStart="url(#ah)" markerEnd="url(#ah)" d="M165 320V360" />
            <rect className="box" x="600" y="360" width="280" height="56" rx="8" />
            <text className="t-title" x="616" y="384">
              replicas elsewhere (0b, 0c, 1b …)
            </text>
            <text className="t-soft" x="616" y="403">
              seen only as peers of 0a and 1a
            </text>
            <path
              className="wire dash"
              markerStart="url(#ah)"
              markerEnd="url(#ah)"
              d="M290 300C420 350 500 380 600 388"
            />
          </svg>
        </Figure>
        <DataTable
          head={[<>Part</>, <>What it does</>]}
          rows={[
            [
              <b>Registry</b>,
              <>
                A directory in the user's runtime directory. A replica writes{' '}
                <Code>&lt;pid&gt;.json</Code> when it starts and removes it when it ends. An entry
                whose process is gone is ignored and cleaned up.
              </>,
            ],
            [
              <b>Monitor socket</b>,
              <>
                A Unix socket per replica, readable only by you. Four requests: <Code>STATUS</Code>,{' '}
                <Code>TRAFFIC</Code>, <Code>VIEW</Code> (cells for the network screen),{' '}
                <Code>READ</Code> (a byte range).
              </>,
            ],
            [
              <b>Monitor</b>,
              <>
                Turns those into HTTP for the page. Reads files directly when no replica holds them.
                Keeps the last minutes of traffic samples so a page reload doesn't lose the chart.
              </>,
            ],
            [
              <b>Page</b>,
              <>
                The build of the <Code>web/</Code> application, embedded in the binary. The network
                screen draws with WebGPU in the browser.
              </>,
            ],
          ]}
        />
      </Section>
      <Section id="s3" title="3. Screen 1: machine and traffic">
        <P>A prototype with simulated numbers. Click a row to see its peers.</P>
        <TrafficSim />
        <DataTable
          head={[<>Shown</>, <>Where it comes from</>]}
          rows={[
            [
              <>Replica, shard, file, tier, adapter</>,
              <>
                The registry entry and <Code>STATUS</Code>.
              </>,
            ],
            [
              <>Tick and state</>,
              <>
                <Code>STATUS</Code>: computing, voted, waiting for a quorum, stopped and catching
                up, lagging, not running.
              </>,
            ],
            [
              <>In and out, bytes per second</>,
              <>
                Counters in the replica's network layer, added up where a message is written to or
                read from a connection. Counted after TLS framing is removed, so they are the
                protocol's bytes.
              </>,
            ],
            [
              <>Per peer and per message type</>,
              <>
                The same counters, kept per connection and per message kind (<Code>VOTE</Code>,{' '}
                <Code>BATCH</Code>, <Code>HAVE</Code>, <Code>DELTA</Code>, <Code>SYNC</Code>).
              </>,
            ],
            [
              <>Per tick</>,
              <>
                Bytes and signals of the last committed tick, next to the per-second rate: a rate
                alone hides whether ticks are slow or batches are large.
              </>,
            ],
            [
              <>Last heard, reconnects</>,
              <>
                Time since the last message of a peer and the count of reconnects: this is where a
                bad intercontinental link shows first.
              </>,
            ],
          ]}
        />
      </Section>
      <Section id="s4" title="4. Screen 2: the network in its space">
        <P>
          A prototype with a small made-up network. Drag to orbit, click a neuron to see its
          position and its synapses. Green dots are neurons with an output in the current tick.
        </P>
        <SpaceSim />
        <H3>How more than 3 dimensions are shown</H3>
        <P>
          Every view is the same computation: <Code>screen position = P · (position − centre)</Code>
          , where <b>P</b> has 3 rows and one column per dimension. The page shows P, so a picture
          can always be read back to coordinates.
        </P>
        <DataTable
          head={[<>View</>, <>What it does</>, <>Good for</>]}
          rows={[
            [
              <b>2 or 3 dimensions</b>,
              <>P is the identity. A 2-dimensional space starts flat, seen from above.</>,
              <>Everything; nothing is lost.</>,
            ],
            [
              <b>Slice</b>,
              <>
                Three dimensions are drawn; each hidden dimension is fixed to one value by a slider.
                Only neurons on that slice are shown.
              </>,
              <>Exact pictures. Stepping through layers of a 4th dimension.</>,
            ],
            [
              <>
                <b>Project</b>, turn = 0
              </>,
              <>
                Hidden dimensions are dropped: all neurons that differ only there land on one point,
                and their activity is added up.
              </>,
              <>Overview of activity along three chosen dimensions.</>,
            ],
            [
              <b>Project and turn</b>,
              <>
                The space is rotated in a plane that mixes a shown dimension with a hidden one, then
                the hidden ones are dropped. Copies along the hidden dimension slide apart, as in
                drawings of a 4-dimensional cube.
              </>,
              <>Seeing structure and synapses that run along the hidden dimensions.</>,
            ],
          ]}
        />
        <ul>
          <li>
            <b>Which dimensions are shown</b> is your choice: any three of them, in any order.
          </li>
          <li>
            <b>A projection always overlaps something.</b> Two different neurons can land on one
            point. The slice view and the P matrix are there so that this is never a guess.
          </li>
          <li>
            <b>Selecting</b> a point in a projected view lists every neuron under it; picking one
            opens it on the bytes screen.
          </li>
        </ul>
        <H3>Large shards: cells first, neurons when you zoom in</H3>
        <DataTable
          head={[<>Level</>, <>What is drawn</>, <>Where the data comes from</>]}
          rows={[
            [
              <b>Cells</b>,
              <>
                The visible box of the space cut into a grid of at most 64 × 64 × 64 cells. Each
                cell shows how many of its neurons had an output, and their sum.
              </>,
              <>
                Computed on the replica's GPU while the neuron phase runs (below). 2 words per cell:
                at most 2 MiB per picture, usually far less.
              </>,
            ],
            [
              <b>Neurons</b>,
              <>
                When the visible box holds fewer than about 100 000 neurons: one point each,
                coloured by output.
              </>,
              <>
                <Code>READ</Code> of the outputs of the box (4 bytes per neuron).
              </>,
            ],
            [
              <b>Synapses</b>,
              <>
                For a selected neuron: its outgoing synapses as lines to their targets. Targets on
                another shard end at the shard's border with a label.
              </>,
              <>
                <Code>READ</Code> of that neuron's synapses: <Code>EDGES</Code> × (6 + 2·D) bytes, D
                the number of dimensions, found directly by index.
              </>,
            ],
            [
              <b>Incoming synapses</b>,
              <>
                The same for synapses that point <i>to</i> the selected neuron.
              </>,
              <>
                Needs the reverse index discussed earlier. Without it this would be a scan of the
                whole synapse section, so the page doesn't offer it.
              </>,
            ],
          ]}
        />
        <H3>The GPU part</H3>
        <Pre>{`// neurons entry point, when a page is watching this replica (framework code, not the model's)
let position = getNeuronPosition(n);                    // navigate.wesl, as today
let cell = viewCell(position);                          // box and grid from a small uniform; NOT_IN_VIEW if outside
if (cell != NOT_IN_VIEW && result.output != 0u) {
    atomicAdd(&viewCells[2u * cell], 1u);               // how many fired
    atomicAdd(&viewCells[2u * cell + 1u], result.output);
}`}</Pre>
        <ul>
          <li>
            <b>It rides along with the neuron phase.</b> The position, the record and the output are
            already in the invocation's hands. In the <Code>file</Code> tier nothing is read from
            disk a second time.
          </li>
          <li>
            <b>Sums are order-independent</b>, like the inboxes and the digest words, so the picture
            is the same on every replica of a shard.
          </li>
          <li>
            <b>The cell is chosen in the space's own coordinates.</b> The browser applies P to
            cells, so turning or orbiting needs no new data; only changing the box, the slice or the
            three shown dimensions does.
          </li>
          <li>
            <b>Cost when nobody watches: none.</b> The buffer isn't bound and the branch is compiled
            out through an <Code>override</Code> constant. When watching, a picture is taken at most
            a few times per second, not every tick.
          </li>
          <li>
            <b>In the browser</b> the cells and points are drawn with WebGPU, with the projection in
            the vertex shader.
          </li>
        </ul>
      </Section>
      <Section id="s5" title="5. Screen 3: bytes">
        <P>
          A prototype on a made-up graph: a 5 × 2 space, 10 neurons, 3 synapses each, 2 channels.
          Click a record.
        </P>
        <BytesSim />
        <DataTable
          head={[<>What</>, <>Record</>, <>Addressed by</>, <>Read from</>]}
          rows={[
            [<b>Header</b>, <>360 bytes</>, <>—</>, <>The file.</>],
            [
              <b>Neurons</b>,
              <>17 B: version, 16 info</>,
              <>Index, position, or a box of the space</>,
              <>
                <Code>gpu</Code> tier: GPU buffer. <Code>ram</Code> tier: host memory.{' '}
                <Code>file</Code> tier: the file.
              </>,
            ],
            [
              <b>Synapses</b>,
              <>6 + 2·D B: version, to (2 for each dimension), 5 info</>,
              <>Neuron and number, or a range; "from" follows from the index</>,
              <>
                The same three places. They don't change during a run in version 3, so the file is
                always right.
              </>,
            ],
            [
              <b>Inboxes</b>,
              <>
                4 B × <Code>CHANNELS</Code>
              </>,
              <>Neuron index or position</>,
              <>Always the GPU: they live there for the whole run.</>,
            ],
            [<b>Outputs</b>, <>4 B</>, <>Neuron index or position</>, <>Always the GPU.</>],
            [
              <b>Signal batches</b>,
              <>sorted list of (target, channel, amount)</>,
              <>Tick, from shard, to shard</>,
              <>The replica's log of committed batches (kept since the last checkpoint).</>,
            ],
          ]}
        />
        <H3>One byte request, from the click down to the GPU</H3>
        <ol className="steps">
          <li>
            <b>Browser</b>
            <span>
              <Code>GET /api/replicas/0a/bytes?section=inboxes&amp;first=4096&amp;count=256</Code>.
              A position or a box is turned into index ranges by the page, with the same mixed-radix
              rule as <Code>format.rs</Code>.
            </span>
          </li>
          <li>
            <b>Monitor</b>
            <span>
              Checks the token and the limits (at most 1 MiB per request), and passes{' '}
              <Code>READ</Code> on to the replica's socket. No replica running: it reads the file
              itself, and answers "not in a file" for inboxes and outputs unless a checkpoint holds
              them.
            </span>
          </li>
          <li>
            <b>Replica, at the next barrier</b>
            <span>
              The monitor thread only queues the request. The tick loop serves the queue between two
              ticks, where it already waits for commits, so the bytes belong to exactly one
              committed tick.
            </span>
          </li>
          <li>
            <b>GPU</b>
            <span>
              For a GPU buffer: <Code>copy_buffer_to_buffer</Code> of just that range into a small
              staging buffer, map, read. Offsets are rounded out to whole words, as{' '}
              <Code>Gpu::upload</Code> does for odd lengths today.
            </span>
          </li>
          <li>
            <b>Answer</b>
            <span>
              Raw bytes with a header: section, first record, record size, tick, and where they were
              read from. The page splits them into records and colours the fields.
            </span>
          </li>
        </ol>
        <ul>
          <li>
            <b>The info bytes are shown raw</b>, and also as u8, u16, u32, i32 and f32, because only
            the model knows what they mean. A model may ship a small description of its fields later
            (question 4).
          </li>
          <li>
            <b>Follow a synapse:</b> clicking "to" opens the target neuron; if it lives on another
            shard held by a local replica, the page switches to that replica.
          </li>
          <li>
            <b>Compare:</b> the same range from two local replicas of one shard side by side,
            differences marked. This is the manual version of what the digest does.
          </li>
          <li>
            <b>A file with status "being written"</b> and no replica is shown with a warning: its
            bytes may be a mix of two ticks.
          </li>
        </ul>
      </Section>
      <Section id="s6" title="6. The HTTP interface">
        <DataTable
          head={[<>Request</>, <>Answer</>]}
          rows={[
            [<Code>GET /</Code>, <>The page.</>],
            [
              <Code>GET /api/replicas</Code>,
              <>
                Every local replica and opened file: name, shard, file, space, edges per node, tier,
                adapter, tick, state.
              </>,
            ],
            [
              <Code>GET /api/events</Code>,
              <>An event stream: status changes, and one traffic sample per replica per second.</>,
            ],
            [
              <Code>GET /api/replicas/&#123;name&#125;/traffic?seconds=300</Code>,
              <>The kept samples, per peer and message type.</>,
            ],
            [
              <Code>GET /api/replicas/&#123;name&#125;/view?box=…&amp;grid=…&amp;slice=…</Code>,
              <>Cells: 2 × u32 each, with the tick they belong to.</>,
            ],
            [
              <Code>
                GET /api/replicas/&#123;name&#125;/bytes?section=…&amp;first=…&amp;count=…
              </Code>,
              <>Raw bytes, as in section 5.</>,
            ],
            [
              <Code>GET /api/replicas/&#123;name&#125;/batches?tick=…&amp;to=…</Code>,
              <>One committed signal batch.</>,
            ],
          ]}
        />
        <Pre>{`spikke monitor                      # every replica running on this machine
spikke monitor net.0of2.bin g.bin   # and these files, when no replica holds them
spikke monitor --port 7700          # default: a free port; the link is printed with its token`}</Pre>
      </Section>
      <Section id="s7" title="7. Safety and cost">
        <ul>
          <li>
            <b>The page is local only.</b> The server that the browser talks to binds{' '}
            <Code>127.0.0.1</Code> and nothing else. To look from another computer, forward the port
            over SSH.
          </li>
          <li>
            <b>Machines are linked, not centralised</b> (built). A monitor started with a key (
            <Code>spikke key new</Code>, <Code>--identity</Code>) and a peers file lists the files
            of the other monitors next to its own and passes on requests for their bytes, so the
            page shows a whole network whose shards are on different machines. The link is TLS 1.3
            with both ends proving an Ed25519 key that the other lists; every machine runs the same
            program and any of them shows all it can reach. A peer is answered about a machine's own
            files only, so no request is passed on twice.
          </li>
          <li>
            <b>A token in the link.</b> Other programs and web pages on the machine can reach a
            local port; without the token every request is refused. The page also refuses requests
            whose origin isn't itself.
          </li>
          <li>
            <b>Read-only.</b> No request changes a file, a replica or a run. The monitor opens files
            read-only and takes a shared lock, so it can never collide with a run's exclusive lock.
            Stopping or starting replicas from the page is left out of the first version on purpose.
          </li>
          <li>
            <b>It can't stall a run.</b> Requests are served at the barrier with a budget of a few
            milliseconds per tick; what doesn't fit waits for the next barrier. A closed tab stops
            all work within one tick.
          </li>
          <li>
            <b>It can't change results.</b> The view cells and the staging buffer are separate
            buffers; nothing the monitor does is part of a digest.
          </li>
          <li>
            <b>It shows the network in the clear.</b> Whoever can open the page can read every byte
            of the shards on this machine, like whoever can read the files.
          </li>
        </ul>
      </Section>
      <Section id="s8" title="8. What changes in the code">
        <ul>
          <li>
            <b>New modules.</b> <Code>monitor.rs</Code> (HTTP server, event stream),{' '}
            <Code>registry.rs</Code> (entries and stale-entry cleanup),{' '}
            <Code>monitor_socket.rs</Code> (the four requests, on the replica's side),{' '}
            <Code>traffic.rs</Code> (counters and the sample ring).
          </li>
          <li>
            <b>
              <Code>graph_file.rs</Code>
            </b>{' '}
            gets a shared lock next to today's exclusive one.
          </li>
          <li>
            <b>Shaders.</b> <Code>view.wesl</Code> with <Code>viewCell</Code>; the{' '}
            <Code>neurons</Code> entry point adds the guarded lines above. The page's own shaders
            are separate WGSL files.
          </li>
          <li>
            <b>
              <Code>web/</Code>
            </b>
            : a React and TypeScript application built with Rsbuild, in layers (core, domain,
            features, design system, pages), with the components of <Code>@neuint/system-ui</Code>.
            The monitor serves its production build, <Code>web/build</Code>, embedded in the binary.
            The scaffold exists and runs on example data until the monitor does.
          </li>
          <li>
            <b>New dependency:</b> one small blocking HTTP server crate. Live updates use an event
            stream over plain HTTP, so no WebSocket library is needed.
          </li>
          <li>
            <b>Tests.</b> Index ↔ position ↔ range in JavaScript against the values of{' '}
            <Code>format.rs</Code>; the HTTP interface end to end on a created file;{' '}
            <Code>viewCell</Code> through <Code>navigate_test.wesl</Code>-style entry points; a
            request without the token is refused.
          </li>
        </ul>
      </Section>
      <Section id="s9" title="9. Build order">
        <ol className="steps">
          <li>
            <b>Files and bytes</b>
            <span>
              <Code>spikke monitor FILE</Code>: the server, the token, the bytes screen for header,
              neurons and synapses of a format-2 file. Possible today.
            </span>
          </li>
          <li>
            <b>The space, from a file</b>
            <span>
              Network screen for 1 to 3 dimensions: points and the selected neuron's synapses, cells
              computed on the host for larger files. Possible today.
            </span>
          </li>
          <li>
            <b>Projection</b>
            <span>
              Slice, project and turn for 4 dimensions and more; the P matrix on screen. Possible
              today.
            </span>
          </li>
          <li>
            <b>Live replica</b>
            <span>
              Registry, monitor socket, <Code>READ</Code> at the barrier, inboxes and outputs from
              the GPU, view cells in the neuron phase. Needs version 3's tick loop.
            </span>
          </li>
          <li>
            <b>Traffic</b>
            <span>
              Counters, samples, the machine screen. Needs the network layer and the replica
              protocol.
            </span>
          </li>
          <li>
            <b>Batches and compare</b>
            <span>Signal batches by tick, side-by-side compare of two replicas.</span>
          </li>
        </ol>
      </Section>
      <Section id="s10" title="10. Questions that change the design">
        <DataTable
          head={[<>#</>, <>Question</>, <>What depends on it</>]}
          rows={[
            [
              <>1</>,
              <>
                Is <b>this machine only</b> enough, or do you want one page for all your machines?
              </>,
              <>
                <b>Answered: the whole network, and not centralised.</b> Built as linked monitors
                (section 7): keys and TLS as in the replica protocol, every monitor an equal.
              </>,
            ],
            [
              <>2</>,
              <>
                Do "inputs and outputs" mean the <b>inboxes and outputs of neurons</b>, or data fed
                into and read out of the whole network?
              </>,
              <>
                The second needs the external-input design that is still open in the replica
                proposal.
              </>,
            ],
            [
              <>3</>,
              <>
                Must the picture follow <b>every tick</b>, or is a few pictures per second enough?
              </>,
              <>
                Every tick means a read-back per tick and a slower run while watching. A "step one
                tick at a time" mode is a control action, which the first version leaves out.
              </>,
            ],
            [
              <>4</>,
              <>
                Should the info bytes be shown <b>by field name</b>?
              </>,
              <>
                Then a model needs a field description next to its code, and the file should record
                its hash.
              </>,
            ],
            [
              <>5</>,
              <>
                Do you need <b>incoming</b> synapses of a neuron on screen?
              </>,
              <>That makes the reverse index a requirement, with its extra file section.</>,
            ],
            [
              <>6</>,
              <>
                Should the page be able to <b>stop, pause or resync</b> a replica later?
              </>,
              <>
                Then the token must become real authentication, and every action needs the same care
                as Ctrl-C handling today.
              </>,
            ],
          ]}
        />
      </Section>
    </>
  );
}
