import { Code, DataTable, H3, P, Pre, Section } from '../../../components';
import { LinkLab } from '../labs/LinkLab';
import { ProjectionLab } from '../labs/ProjectionLab';
import { StitchLab } from '../labs/StitchLab';
import { title } from './nav';
import { Ref } from './Ref';

/** The sections under "Looking at it" in the list on the left. */
export function Looking() {
  return (
    <>
      <Section id="monitor" title={title('monitor')} tags={['looking']}>
        <P>
          <Code>spikke monitor PATH…</Code> serves a web page about graph files. It is a separate
          command, it <b>only reads</b>, and it never keeps a file locked between requests. It
          prints a link that carries a random token:
        </P>
        <Pre>{`spikke monitor: 1 file(s)
open http://127.0.0.1:52144/?token=5ec56ddfb7c0ae046c585d3ac89d5226
press Ctrl-C to stop`}</Pre>
        <P>
          The page is embedded in the binary when it is built, from <Code>web/build</Code>: run{' '}
          <Code>npm install && npm run build</Code> in <Code>web/</Code>, then build spikke. A
          binary built without it serves a page that says so; the API works either way. To look from
          another computer, forward the port over SSH or link the monitors (
          <Ref to="link" />
          ).
        </P>
        <DataTable
          head={[<>Request</>, <>Answer</>]}
          rows={[
            [
              <>
                <Code>GET /</Code> and other paths
              </>,
              <>The page (embedded in the binary at build time). No token needed.</>,
            ],
            [
              <Code>GET /api/machines</Code>,
              <>
                This machine and its peers: name, address, key, and whether each answers right now (
                <Code>error</Code> says why not).
              </>,
            ],
            [
              <Code>GET /api/replicas</Code>,
              <>
                Every file of this machine and of every peer that answers: its machine, network id,
                space, shard, tick, and <Code>error</Code> if it can't be read. A file that a
                replica holds has <Code>running</Code>, its <Code>state</Code>, tier and adapter.
              </>,
            ],
            [
              <Code>
                GET
                /api/replicas/NAME/bytes?machine=M&amp;section=neurons|synapses|inboxes|outputs&amp;first=N&amp;count=N
              </Code>,
              <>
                <Code>count</Code> whole records from record <Code>first</Code> of that file, as raw
                bytes; at most 1 MiB; records past the end are left out. Without{' '}
                <Code>machine</Code>, or with this machine's name, the file is this machine's;
                otherwise the request is passed on to that peer.
              </>,
            ],
            [
              <Code>GET /api/replicas/NAME/traffic?machine=M</Code>,
              <>
                Of a file that a replica holds: the bytes received and sent in each of the last 30
                seconds, and for every other replica of the run its address, the bytes of the last
                second and how long ago it was heard from. Empty for any other file.
              </>,
            ],
            [
              <Code>GET /api/replicas/NAME/traffic?machine=M&amp;history=minutes</Code>,
              <>
                The longer view: the bytes received and sent in each whole minute since the replica
                first exchanged anything, the last 24 hours (1440 minutes) at most. The minute that
                is still going on is left out, so the list is empty in the first minute. It goes on
                over the runs of a file on one machine: of a file nobody runs, the answer is what
                its last run kept (below), as far as it is within the last day.
              </>,
            ],
            [
              <Code>GET /api/replicas/NAME/events?machine=M&amp;after=N&amp;wait=S</Code>,
              <>
                What happened in the runs of the file: <Code>events</Code>, each with a{' '}
                <Code>number</Code> that counts from 0 and only grows, the time (<Code>atMs</Code>),
                the <Code>tick</Code> count then, a <Code>kind</Code> and a <Code>text</Code>; and{' '}
                <Code>next</Code>, the number to send as <Code>after</Code> the next time, so every
                request brings only what is new. With <Code>wait</Code> (seconds, 5 at most) the
                monitor holds the answer back until there is an event to tell, or that long: the
                page asks again as soon as an answer comes, so an event is on the screen within a
                fifth of a second of happening (the monitor looks at the run that often), or within
                the page's half-second pause between two requests, and nothing is sent while nothing
                happens. At most 16 requests wait at once; one more is answered at once. A run keeps
                its last 500 events; of a file nobody runs, the answer is what its last run kept,
                and the next run goes on counting from there. No events and <Code>next</Code> 0 for
                a file no run left anything of; a page that sees <Code>next</Code> go down starts
                its list anew.
              </>,
            ],
          ]}
        />
        <H3>Why a local page needs four checks</H3>
        <ul>
          <li>
            <b>Loopback only.</b> The browser's socket binds <Code>127.0.0.1</Code>.
          </li>
          <li>
            <b>The token.</b> Other programs on the machine can reach a local port. Every{' '}
            <Code>/api/</Code> request must carry <Code>Authorization: Bearer TOKEN</Code>; the
            comparison takes the same time whatever the guess.
          </li>
          <li>
            <b>The Host check.</b> A web page elsewhere can point its own domain at 127.0.0.1.
            Requests whose <Code>Host</Code> is not the monitor's own address are refused.
          </li>
          <li>
            <b>The Origin check.</b> Requests made by scripts of another site are refused.{' '}
            <Code>--dev-origin URL</Code> allows one more origin, for the web page's development
            server.
          </li>
        </ul>
        <P>
          Only <Code>GET</Code> is answered. A file that is missing, damaged or was interrupted is
          listed with the reason instead of its contents. No file holds outputs (
          <Ref to="feeds" />
          ), so the <Code>outputs</Code> section answers "not found" unless something runs the file.
          A peer that is down or refuses costs one short timeout (peers are asked at the same time)
          and is shown as not answering.
        </P>
        <H3>A file while it runs</H3>
        <P>
          A run holds its file's lock, so the monitor can't read the file. Whatever runs it answers
          for it: a replica (<Ref to="replicas" />
          ), a run of one file, or a run of shards together, where each part answers for its own
          file. The run listens on a Unix socket named after the file (a hash of its full path) in a
          directory only its user can enter, and the monitor asks there before it opens a file. The
          directory is <Code>$XDG_RUNTIME_DIR/spikke</Code>, or <Code>spikke-$USER</Code> in the
          temporary directory; <Code>SPIKKE_RUN_DIR</Code> names another. No list of running
          programs is kept anywhere: a socket nobody listens on means no replica.
        </P>
        <DataTable
          head={[<>The monitor asks</>, <>The replica answers</>]}
          rows={[
            [
              <Code>status</Code>,
              <>
                Its shard and space, tier and adapter, the tick it completed, and what it is doing:
                waiting for the others, computing, waiting for a quorum, at the barrier, catching
                up, holding, writing its file, finished.
              </>,
            ],
            [
              <Code>traffic</Code>,
              <>
                The counters of <Code>domain/traffic.rs</Code>: bytes of the protocol (not of TLS)
                per second and per peer.
              </>,
            ],
            [
              <Code>traffic history</Code>,
              <>The same counters by the minute, a day of them at most.</>,
            ],
            [
              <Code>events AFTER</Code>,
              <>
                The events of <Code>domain/events.rs</Code> from number <Code>AFTER</Code> on. A
                replica keeps what it also prints: how the run started or was joined (kind{' '}
                <Code>run</Code>
                ), every file it wrote, a Ctrl-C that stops everyone; what went another way than
                computing a tick and agreeing on it (kind <Code>warning</Code>): a result that
                wasn't the committed one, a result taken from the group and how much of it came over
                the link, a tick computed again, ticks computed from the log, an answer of another
                replica that was left out, a recording that ended, what the replica finds about the
                balance of the run (<Ref to="balance" />
                ); and what changed about who takes part (kind <Code>members</Code>): a start
                without some replicas, the network file the run goes on with, this replica leaving.
              </>,
            ],
            [
              <Code>bytes SECTION FIRST COUNT</Code>,
              <>
                Node records, synapses and inboxes from a <b>view</b>: a copy the replica makes
                between two ticks, so the bytes are always those of one tick, the same a file
                written then would hold. <Code>outputs</Code> are in the view too: what each neuron
                returned in the tick before, 4 bytes each, when the replica computed that tick
                itself (a result taken from another replica comes without them, and the answer is
                "not found").
              </>,
            ],
          ]}
        />
        <P>
          A view costs a read-back of the inboxes and a copy of the node records, so a replica makes
          one only while the monitor asks (for 3 seconds after the last request) and at most twice a
          second. A request waits up to 2 seconds for a view made after it came; a replica inside a
          longer tick answers with the view before, or 409 if it has none. Every request on the
          socket reads: the monitor can't change a run, and a run that can't open the socket only
          warns.
        </P>
        <H3>What a run keeps for afterwards</H3>
        <P>
          The traffic by the minute and the events are not in the graph file, and the run that had
          them is gone when it ends. So a run writes both, as JSON, to a small file of its own (
          <Code>.kept</Code>) in the user's state directory: every 30 seconds, whenever it writes
          its graph file, and when it ends or stops with an error. A run of one process keeps its
          events when it starts computing and when it writes. The next run of the same file, if the
          file still holds the same network, starts from what is there: its history has the minutes
          before, and its events are numbered on from the last one.
        </P>
        <ul>
          <li>
            The run writes it and the monitor only reads it: still no request changes anything.
          </li>
          <li>
            It is written to a file of its own and renamed, so a reader never sees half of it, and
            it is readable by its owner only, in a directory only the owner can enter.
          </li>
          <li>
            <b>It outlives a reboot.</b> It is not with the sockets but in{' '}
            <Code>$XDG_STATE_HOME/spikke</Code>, or <Code>~/.local/state/spikke</Code> (
            <Code>~/Library/Application Support/spikke</Code> on macOS);{' '}
            <Code>SPIKKE_STATE_DIR</Code> names another directory. It is per machine and per user. A
            run removes the ones that weren't written for 30 days.
          </li>
          <li>
            <b>It follows the file.</b> Its name is the network id, the shard and a hash of the
            file's full path, and inside it says what the file is on disk (device and inode). A file
            that isn't found under its path is looked for among those kept for the same part of the
            same network: it is the same file if it is the same one on disk (moved or renamed on one
            disk), or if nothing is at the old path any more and the name is the same (moved to
            another disk). The next run then keeps it under the new path; the monitor only reads it
            where it is.
          </li>
          <li>
            <b>A copy starts with nothing</b> while the file it was copied from is still there: two
            replicas of one shard on one machine each have their own history.
          </li>
        </ul>
        <DataTable
          head={[<>What runs the file</>, <>What the page gets</>]}
          rows={[
            [
              <>A replica</>,
              <>
                State, traffic by the second and by the minute, events, synapses, and views of the
                neuron records, inboxes and outputs (of the ticks it computed itself).
              </>,
            ],
            [
              <>
                One process, <Code>gpu</Code> or <Code>ram</Code> tier (one file, or a part of
                shards run together)
              </>,
              <>
                The same, with the states "starting", "computing" and "writing", an empty traffic
                table and history (it talks to nobody), and three kinds of event: the start,
                computing, writing the file. Outputs of a file of several chunks are kept only while
                the page looks, so the first answer can be "not found".
              </>,
            ],
            [
              <>
                One process, <Code>file</Code> tier
              </>,
              <>
                State, tick and events only. Its records are in the file, which is whole only
                between two ticks and is locked: a request for bytes answers 409 with that reason.
              </>,
            ],
          ]}
        />
      </Section>
      <Section id="link" title={title('link')} tags={['looking']}>
        <P>
          Monitors on different machines can show each other's files. They talk over a link where{' '}
          <b>both ends prove a key</b> and each accepts only the keys it was told about. There is no
          central server and no certificate authority.
        </P>
        <Pre lang="shell">{`$ spikke key new fra.key    # once per machine; prints its public key: ed25519:37de…
$ cat peers.txt             # the OTHER machines, one per line: NAME ADDRESS KEY
iad  iad.example.net:7701  ed25519:7e46…
$ spikke monitor net.0of2.bin --identity fra.key --listen 0.0.0.0:7701 --peers peers.txt --name fra`}</Pre>
        <LinkLab />
        <H3>The rules, exactly</H3>
        <ul>
          <li>
            <b>The key file</b> is a machine's identity: an Ed25519 key pair. <Code>key new</Code>{' '}
            writes it readable by its owner only and never overwrites one. The monitor refuses a key
            file other users can read.
          </li>
          <li>
            <b>TLS 1.3 only</b>, with a post-quantum hybrid key exchange. Each side presents a
            self-signed certificate that is only a container for its public key; the name, dates and
            signer in it are ignored.
          </li>
          <li>
            <b>Asking</b>: the answer is believed only if the other side proves the key listed for
            that peer.
          </li>
          <li>
            <b>Answering</b>: only callers that prove a key in the peers file get as far as the
            request.
          </li>
          <li>
            <b>One question at a time</b>: a <Code>GET</Code> under <Code>/peer/</Code>, answered
            with a status, a type and a length. Only JSON and raw bytes are ever passed on to the
            browser.
          </li>
          <li>
            <b>A connection is kept for the next question</b>, so the handshake (two signatures and
            a key exchange) is paid once and not for every question. The asking side keeps up to 4
            idle connections per machine and uses one again within 10 seconds; the answering side
            closes one nobody asked on for 20 seconds, and at once when it stops or when half of its
            connections (32 for a monitor, 64 for a replica) are taken, so callers that keep
            connections can't shut out new ones. A question on a kept connection that turns out to
            be closed is asked again on a new one: nothing on the link changes anything when it
            arrives twice.
          </li>
          <li>
            <b>One hop.</b> A peer is answered about a machine's own files only. A request is never
            passed on twice, so it can't go in circles; list every machine you want to see.
          </li>
          <li>
            <b>
              No <Code>--listen</Code>
            </b>{' '}
            means a monitor that can ask but is never asked: a laptop looking at servers.
          </li>
          <li>
            <b>
              <Code>--listen</Code> is the only socket other machines can reach
            </b>
            , and it speaks nothing but this. Names and addresses are trusted for nothing: only keys
            are.
          </li>
        </ul>
      </Section>
      <Section id="stitch" title={title('stitch')} tags={['looking']}>
        <P>
          The page puts files together by network id: one readable part per shard, in the order of
          their neurons. On the page a neuron has one number in the whole network; in a request a
          record is counted within one file. The page translates:{' '}
          <Code>record = neuron − first neuron of the part</Code>.
        </P>
        <StitchLab />
        <P>
          A range that crosses parts becomes one request per part, sent at the same time and joined
          in order. What nobody holds stays in its place as a gap, and the Network page draws those
          neurons as hollow marks. Following a synapse whose "to" is in another part opens that
          part's file, on whichever machine has it.
        </P>
      </Section>
      <Section id="page" title={title('page')} tags={['looking']}>
        <DataTable
          head={[<>Screen</>, <>Shows</>]}
          rows={[
            [
              <b>Machine</b>,
              <>
                The machines and whether they answer; the networks and which shards are held; every
                file with its state.
              </>,
            ],
            [
              <b>Network</b>,
              <>
                The whole network, in one of two ways. <b>In its space</b>: drag to turn, wheel to
                zoom, Space-drag to move, click a neuron to see where its synapses go.{' '}
                <b>As words</b>: one section as the list of 32-bit words the GPU holds it in, with
                the bytes that change marked (below).
              </>,
            ],
            [
              <b>Bytes</b>,
              <>
                Any range of records as hex with the fields coloured, and one record decoded:
                position, source, target, file offset.
              </>,
            ],
          ]}
        />
        <H3>The network as words</H3>
        <P>
          The GPU holds every section as an array of <Code>u32</Code> (<Ref to="words" />
          ). The Network screen's second view shows a section that way: the neurons, the synapses,
          the inboxes or the outputs of the whole network as one list of words, whichever machines
          hold its parts.
        </P>
        <ul>
          <li>
            <b>A row is a word</b>: its index, its 4 bytes in the order they are stored and coloured
            by what they are (version, "to", info), the word as the GPU reads it (little-endian,{' '}
            <Code>0x…</Code>), and the record it is a part of. Records and words don't line up (a
            neuron is 17 bytes), so a mark shows where a record starts inside a word, and a word
            that two records share names both.
          </li>
          <li>
            <b>What changes is marked.</b> While a replica runs the words in view are read again
            every second, and a byte that isn't what it was a second ago is red for a moment. A file
            nobody runs doesn't change; its outputs don't exist and show as zeros.
          </li>
          <li>
            <b>Only the rows in view exist</b>, about twenty, and only their words are read: two
            blocks of 64 words around them, as the records that hold them. So the list is as quick
            for a billion words as for a hundred.
          </li>
          <li>
            <b>The scroll bar</b> moves by pixels while the list is short. A browser can't make a
            list of millions of rows tall enough, so past 6 000 000 pixels the bar's place is a
            share of the section, and the wheel moves by rows.
          </li>
          <li>
            <b>The two views share the selection.</b> A click on a word selects its neuron;
            switching to the words, or to another section, starts the list at the selected neuron's
            first word; "Go to its words" takes a neuron's number.
          </li>
          <li>
            The words are those of the whole network's section, counted from its first byte. A
            shard's own buffers start at its first neuron, so in a part that doesn't start at a
            multiple of 4 neurons the GPU's word boundaries fall elsewhere; the bytes are the same.
          </li>
        </ul>
        <H3>Showing 4 dimensions and more</H3>
        <P>
          The picture has 3 dimensions, so every dimension past the third is either <b>sliced</b>{' '}
          (the page shows one value of it, with a slider for each) or <b>turned</b> into view by an
          angle: dimension 3 into dimension 0, 4 into 1, 5 into 2, 6 into 0 again and so on, the
          first by the angle and each next one by 0.7 of the one before, so that no two of them fall
          on each other. <Code>screen = P · (position − centre)</Code>, where <Code>P</Code> has 3
          rows and a column for each dimension.
        </P>
        <ProjectionLab />
        <P>
          While neighbouring neurons are less than 6 pixels apart on the screen, the page draws the
          space as a cloud: at most 4096 neurons, a grid over every dimension (one coordinate in so
          many of each, the step doubled along the dimension with the most until few enough are
          left), each a faint dot wide enough to meet its neighbours, so where neurons are dense the
          cloud is too and no dot reads as one neuron. Zoomed in further, it draws every neuron in
          view, while at most 4096 are (more would cover the screen in a block of dots), each a dot
          of its own: a synapse then always ends on one. Which neurons are in view is solved a
          dimension at a time, since the screen is linear in the coordinates, so finding them costs
          what drawing them does, however large the space. The view has no perspective: depth only
          decides what is drawn on top, so neurons that differ only along the direction you look
          from are drawn at one place, at one size, and a synapse's line ends exactly where its
          target is. The code is layered:{' '}
          <Code>app → pages → features → domain / designSystem → shared → core</Code>; a feature
          never imports another feature, and <Code>domain/record/constants</Code> must match{' '}
          <Code>domain/format/</Code>. With <Code>PUBLIC_MONITOR_URL=mock</Code> (the default of{' '}
          <Code>npm start</Code>) the page answers from generated example data.
        </P>
        <P>
          While a part of the network runs, the space shows how it changes: the page reads the node
          and synapse records about once a second and compares each read with the one before, so a
          glow is what changed between two reads, however many ticks that was. A neuron whose node
          info changed gets a small green dot where it is, in a cloud too; a synapse whose info
          changed draws a cyan line from its source to where it leads, and one whose <Code>to</Code>{' '}
          changed an amber line from its source to where it leads now. At most the 300 neurons, and
          the 100 synapses of each kind, that changed last are marked. Each mark blinks: it is shown
          at full brightness for 0.4 seconds after the read that found it, then gone. Above the
          picture you choose which bytes count: the 16 info bytes of a node record and the 5 of a
          synapse, numbered from 0 after the version byte, any number of them, and <Code>to</Code>;
          with none chosen nothing is read. A network of up to 250 000 neurons is read whole; a
          larger one only where neurons are drawn one by one, the runs nearest to the centre first,
          at most 64 requests a read. A part that runs in the <Code>file</Code> tier doesn't serve
          its records while it runs, so it doesn't glow.
        </P>
      </Section>
    </>
  );
}
