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
      <Section id="monitor" title={title('monitor')} tags={['built', 'looking']}>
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
                is still going on is left out, so the list is empty in the first minute. It is kept
                in the replica's memory: it starts again with the run, and no file holds it.
              </>,
            ],
            [
              <Code>GET /api/replicas/NAME/events?machine=M&amp;after=N</Code>,
              <>
                What happened in the run that holds the file: <Code>events</Code>, each with a{' '}
                <Code>number</Code> that counts from 0 and only grows, the time (<Code>atMs</Code>),
                the <Code>tick</Code> count then, a <Code>kind</Code> and a <Code>text</Code>; and{' '}
                <Code>next</Code>, the number to send as <Code>after</Code> the next time, so every
                request brings only what is new. A run keeps its last 500 events in memory. No
                events and <Code>next</Code> 0 for a file nobody runs; a page that sees{' '}
                <Code>next</Code> go down knows the file is run again and starts its list anew.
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
                The counters of <Code>traffic.rs</Code>: bytes of the protocol (not of TLS) per
                second and per peer.
              </>,
            ],
            [
              <Code>traffic history</Code>,
              <>The same counters by the minute, a day of them at most.</>,
            ],
            [
              <Code>events AFTER</Code>,
              <>
                The events of <Code>events.rs</Code> from number <Code>AFTER</Code> on. A replica
                keeps what it also prints: how the run started or was joined (kind <Code>run</Code>
                ), every file it wrote, a Ctrl-C that stops everyone; what went another way than
                computing a tick and agreeing on it (kind <Code>warning</Code>): a result that
                wasn't the committed one, a result taken from the group and how much of it came over
                the link, a tick computed again, ticks computed from the log, an answer of another
                replica that was left out, a recording that ended; and what changed about who takes
                part (kind <Code>members</Code>): a start without some replicas, the manifest the
                run goes on with, this replica leaving.
              </>,
            ],
            [
              <Code>bytes SECTION FIRST COUNT</Code>,
              <>
                Synapses from memory, or from the view when the model learns (only then do they
                change in a run). Node records and inboxes from a <b>view</b>: a copy the replica
                makes between two ticks, so the bytes are always those of one tick, the same a file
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
      <Section id="link" title={title('link')} tags={['built', 'looking']}>
        <P>
          Monitors on different machines can show each other's files. They talk over a link where{' '}
          <b>both ends prove a key</b> and each accepts only the keys it was told about. There is no
          central server and no certificate authority.
        </P>
        <Pre>{`spikke key new fra.key      # once per machine; prints its public key: ed25519:37de…
cat peers.txt               # the OTHER machines, one per line: NAME ADDRESS KEY
iad  iad.example.net:7701  ed25519:7e46…
spikke monitor net.0of2.bin --identity fra.key --listen 0.0.0.0:7701 --peers peers.txt --name fra`}</Pre>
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
            <b>One question per connection</b>: a <Code>GET</Code> under <Code>/peer/</Code>,
            answered with a status, a type and a length. Only JSON and raw bytes are ever passed on
            to the browser.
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
      <Section id="stitch" title={title('stitch')} tags={['built', 'looking']}>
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
      <Section id="page" title={title('page')} tags={['built', 'looking']}>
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
                The whole network in its space. Drag to turn, wheel to zoom, Space-drag to move,
                click a neuron to see where its synapses go.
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
        <H3>Showing 4 and 5 dimensions</H3>
        <P>
          The picture has 3 dimensions, so dimensions 3 and 4 are either <b>sliced</b> (show one
          value of them) or <b>turned</b> into dimensions 0 and 1 by an angle:{' '}
          <Code>screen = P · (position − centre)</Code> with a 3 × 5 matrix.
        </P>
        <ProjectionLab />
        <P>
          When a network has more than 4096 neurons the page draws every Nth one, so the whole space
          is always in view. The code is layered:{' '}
          <Code>app → pages → features → domain / designSystem → shared → core</Code>; a feature
          never imports another feature, and <Code>domain/record/constants</Code> must match{' '}
          <Code>format.rs</Code>. With <Code>PUBLIC_MONITOR_URL=mock</Code> (the default of{' '}
          <Code>npm start</Code>) the page answers from generated example data.
        </P>
      </Section>
    </>
  );
}
