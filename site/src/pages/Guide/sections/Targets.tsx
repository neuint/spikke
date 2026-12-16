import { Code, DataTable, H3, Note, P, Pre, Section, Soft } from '../../../components';
import { TargetsLab } from '../labs/TargetsLab';
import { title } from './nav';
import { Ref } from './Ref';

/** The section on the synapseTarget lists: who leads to a neuron, and how the lists follow. */
export function Targets() {
  return (
    <Section id="targets" title={title('targets')} tags={['data', 'model']}>
      <P>
        A synapse stores where it leads and not where it comes from (<Ref to="records" />
        ), so a neuron can't tell from the synapse section who sends to it. The last section of
        every file, <b>synapseTarget</b>, can: for each neuron of the file, the <b>list</b> of the
        synapses that lead to it, in a fixed order. A new file already holds them, a model reads
        them in every tick, and they follow the synapses that move and the ones neurons add with{' '}
        <Code>connect</Code>. The host holds the copy that counts (
        <Code>domain/synapse_target/</Code>
        ); the GPU only reads, and never writes a list.
      </P>
      <H3>The layout</H3>
      <DataTable
        head={[<>Bytes</>, <>Holds</>]}
        rows={[
          [
            <>0..8</>,
            <>
              The <b>free pointer</b>, a <Code>u64</Code>: the first empty byte, so also the length
              of the section in use. The header keeps the same length at bytes 52..60 (
              <Ref to="file" />
              ).
            </>,
          ],
          [
            <Code>8 + 8·r</Code>,
            <>
              The <b>head</b> of the list of record <Code>r</Code> (neuron <Code>first + r</Code>),
              a <Code>u64</Code>: the byte of its first entry, 0 when no synapse leads to it. 0 is
              never an entry: byte 0 is the free pointer.
            </>,
          ],
          [
            <>
              from <Code>8 + 8·N</Code>
            </>,
            <>
              The <b>heap</b>: entries of <Code>2·D + 12</Code> bytes, one after the other. An entry
              is the source's position (a <Code>u16</Code> for each dimension, as a synapse's "to"
              stores it), the synapse's index among its source's synapses (a <Code>u32</Code>;{' '}
              <Code>NO_INDEX</Code>, <Code>0xFFFFFFFF</Code>, for one added by <Code>connect</Code>)
              and a <Code>u64</Code> link to the next entry of the same list, 0 at its end.
            </>,
          ],
        ]}
      />
      <Soft>
        All little-endian; <Code>N</Code> is the neurons of the file and <Code>D</Code> the
        dimensions of the space. An entry is 14 bytes in a space of one dimension (a line,{' '}
        <Code>D = 1</Code>) and 18 in a space of three (a block, <Code>D = 3</Code>): with an odd{' '}
        <Code>D</Code> every other entry starts inside a word, and the shader joins a number from
        the parts of two words, as it does for records (<Ref to="words" />
        ). A file whose lists are damaged (a link past the end or into the heads, a cycle, an entry
        in two lists, a source outside the space, a free pointer that disagrees with the header) is
        refused before a run starts.
      </Soft>
      <H3>Append and remove</H3>
      <ul>
        <li>
          <b>Append</b> source <i>S</i> to the list of neuron <i>T</i>: write the entry at the free
          pointer <i>P</i> with a link of 0; write <i>P</i> into <i>T</i>'s head if it is 0,
          otherwise into the link of the last entry of its list; move the free pointer on by an
          entry.
        </li>
        <li>
          <b>Remove</b> a synapse from a list: the link that points at its entry gets the entry's
          own link, and the entry's bytes become zeros, a <b>hole</b>. The free pointer doesn't move
          back, and a hole is never used again: only a compaction takes holes back (below).
        </li>
      </ul>
      <P>
        The lab steps through six appends, then three barriers: a synapse that moves, a move with a
        synapse added by <Code>connect</Code>, and a tick in which every synapse moves, which leaves
        more holes than entries, so the section compacts. "Show" gives the view of a chunk, what the
        GPU holds of the lists (below).
      </P>
      <TargetsLab />
      <H3>The order rule</H3>
      <P>
        The appends of a file are always in one order: by tick, and in a tick by the source's index
        in the space, then by the synapse's index (a synapse added by <Code>connect</Code> after its
        source's own). At a barrier every remove comes first, then every append. So:
      </P>
      <ul>
        <li>every tier, every chunk size and a run in pieces give the same bytes;</li>
        <li>every replica of a shard holds the same bytes;</li>
        <li>
          the whole network in one file and its parts hold the same list for every neuron, but in
          other bytes, since each file counts its own. So <Code>spikke digest</Code> (
          <Ref to="tick" />) and the votes hash the lists, never the bytes of the section. The
          digest takes, for each neuron in order, the length of its list, then each entry's source
          (its index in the space) and synapse index. A vote takes the lists' digest words, which
          the host computes itself, since the GPU holds only a chunk's view: for each neuron a hash
          of its index and of every entry of its list, in list order, added to the four words of its
          block of 1024 neurons, as the GPU does for the records (<Ref to="shader" />
          ); from the lists as the tick began, and once until they change.
        </li>
      </ul>
      <H3>Where the entries come from</H3>
      <DataTable
        head={[<>When</>, <>What happens to the lists</>]}
        rows={[
          [
            <Code>create</Code>,
            <>
              Every shard goes over every neuron of the space in index order. The{' '}
              <Code>destinations</Code> step of the shader asks the model only where each synapse
              leads (the seed is enough), and the host appends those that lead into the shard's own
              neurons. A shard needs no other shard's file. A whole network's new file lists every
              synapse: <Code>8 + 8·N + N·EDGES·(2·D + 12)</Code> bytes.
            </>,
          ],
          [
            <>A synapse moves</>,
            <>
              Its own <Code>synapse</Code> result, or an edit of <Code>change</Code>, sets another
              destination (<Ref to="change" />
              ). At the barrier it leaves the list that holds it and joins the end of its new
              target's.
            </>,
          ],
          [
            <>
              A neuron calls <Code>connect</Code>
            </>,
            <>
              At the barrier a new entry joins the end of the destination's list, with index{' '}
              <Code>NO_INDEX</Code> (below).
            </>,
          ],
        ]}
      />
      <H3>Moves</H3>
      <ul>
        <li>
          <b>A change of destination</b> is <Code>(source, index, by, destination)</Code>:{' '}
          <Code>by</Code> is none for the synapse's own result and the neuron that asked, with{' '}
          <Code>k</Code>, for an edit. Sorted by source, index, then <Code>by</Code> (the own result
          first), the last one is where the synapse leads after the tick: the order rule of{' '}
          <Ref to="change" />. Only a change to another neuron counts, and an edit the barrier drops
          (of a synapse that doesn't exist) is dropped here too.
        </li>
        <li>
          <b>At the barrier</b>, after the signals are delivered and the edits applied and before
          the inboxes swap, each file changes its own lists: a synapse whose final destination isn't
          the neuron whose list holds it leaves that list, and joins its new target's if that neuron
          is in the file. A list changed in tick <i>t</i> is read from tick <i>t</i> + 1, like the
          synapses.
        </li>
        <li>
          <b>Which list holds a synapse.</b> A file knows the neurons of its lists, not where
          another file's synapse used to lead. It finds the entry of <Code>(source, index)</Code>{' '}
          through a map, <Code>located</Code>, built from its lists at the first barrier with a
          change and kept with every append and remove. It maps a synapse to the neuron of its list,
          not to a byte, so a compaction leaves it right; synapses added by <Code>connect</Code>{' '}
          never move and aren't in it.
        </li>
        <li>
          <b>Every part learns every change.</b> The part that holds a synapse knows its own result;
          the part of the neuron that edited it knows the edit; the parts of the old and the new
          target need both. So every part hands every change it knows to every other at the barrier
          (shards together), or in its batches (replicas), and each works out the final destinations
          itself, with no second round.
        </li>
        <li>
          <b>A part run alone</b> applies only the changes of its own synapses, as it drops the
          edits of other parts' synapses: a synapse of another part keeps its entry. The other parts
          aren't told: where its own synapses move to or from their neurons, their lists stop
          matching its synapses, and the warning of a part run alone says so. Run the parts together
          to keep them in step.
        </li>
        <li>
          In the <Code>file</Code> tier a barrier writes only the bytes it changed, and the new
          length, with the tick; the <Code>gpu</Code> and <Code>ram</Code> tiers write the section
          at the end of the run, when it changed.
        </li>
      </ul>
      <H3>
        <Code>connect</Code>: synapses added during a run
      </H3>
      <Pre>{`// optional: neurons that add synapses of their own
fn connect(info: NeuronInfo, output: u32, context: NeuronContext) -> Connection

// A neuron that fires asks for a synapse to its neighbour along dimension 0.
fn connect(info: NeuronInfo, output: u32, context: NeuronContext) -> Connection {
    var asked: Connection;                       // wanted: false, so nothing
    if (output != 0u) {
        asked.wanted = true;
        asked.destination = context.position;
        setCoordinate(&asked.destination, 0u, getCoordinate(context.position, 0u) + 1u);
    }
    return asked;
}`}</Pre>
      <ul>
        <li>
          <b>When.</b> Once a tick for every neuron, right after <Code>neuron</Code> and{' '}
          <Code>change</Code>, whatever its output, with its new info, its output and its context. A
          destination outside the space is brought back into it, as in <Code>initSynapse</Code>. A
          model without <Code>connect</Code> compiles <Code>shaders/core/connecting.wesl</Code> in
          its place, whose <Code>CONNECTS</Code> is false.
        </li>
        <li>
          <b>Where it goes.</b> The GPU never appends: <Code>tick</Code> writes the request to the
          connect outbox (binding 17: the destination's position and the neuron that asked,{' '}
          <Code>D + 1</Code> words, room for one per neuron of the chunk), the host empties it after
          every dispatch, and at the barrier routes each request to the part that holds its
          destination, sorted by source and destination, and appends it there with the moves.
          Connects inside one part take the same path, so one file and its parts make the same
          lists.
        </li>
        <li>
          <b>What it adds.</b> An entry and nothing else: source the neuron that asked, index{' '}
          <Code>NO_INDEX</Code>. It has no synapse record (the synapse section keeps{' '}
          <Code>EDGES</Code> per neuron), it sends nothing, it never moves, and the destination
          reads it from the next tick. Signals go only along synapse records.
        </li>
        <li>
          <b>A part run alone</b> drops the connects that lead into other parts, as it drops its
          signals to them.
        </li>
        <li>
          <b>The cost.</b> The host holds a tick's requests until the barrier, 56 bytes each, and
          the outbox keeps room for one a neuron on the GPU; the plan counts both (<Ref to="plan" />
          ). The lists of such a model only grow: see "The room" below.
        </li>
      </ul>
      <H3>What a model reads</H3>
      <Pre>{`// In neuron, change or connect: walk the synapses that lead to this neuron.
var at = context.firstIncoming;               // 0: no synapse leads here
var count = 0u;
var sum = 0u;
while (at != 0u) {
    let source = incomingSource(at);          // where it comes from, a Position
    let index = incomingIndex(at);            // which of its source's synapses; NO_INDEX for a connect
    count += 1u;
    sum += getCoordinate(source, 0u);
    at = nextIncoming(at);                    // the next entry of the list, 0 at its end
}`}</Pre>
      <P>
        <Code>NeuronContext.firstIncoming</Code> is the first entry of the neuron's list as the tick
        began (0 in <Code>initNeuron</Code>), and <Code>incomingSource</Code>,{' '}
        <Code>incomingIndex</Code> and <Code>nextIncoming</Code> of <Code>api.wesl</Code> read on
        from there (<Ref to="model" />
        ). The test model <Code>incoming.wesl</Code> does exactly this.
      </P>
      <Note tone="warning" title="A list position is a cursor for one tick">
        <Code>firstIncoming</Code> and what <Code>nextIncoming</Code> returns are bytes of the view
        of the chunk's lists on the GPU (below), which differ by tier and chunk size, and a barrier
        may compact the lists and move every entry. So a position holds only within the tick and for
        the neuron that read it: keep it in no info and no output, and do nothing with it but pass
        it to the three helpers. A model that stores one, or computes with it, gives other bytes in
        another tier. Nothing checks this, as nothing checks that a model is pure.
      </Note>
      <H3>Compaction</H3>
      <P>
        A move leaves a hole and appends, so a model that keeps moving synapses would grow the
        section without end. So at <b>every barrier</b>, after the list changes, with changes or
        without, a file whose holes take more bytes than its entries in use (
        <Code>holes &gt; live</Code>, both in bytes of the heap) <b>compacts</b> its heap: every
        list is written again, in neuron order, its entries in list order, one after the other from{' '}
        <Code>8 + 8·N</Code>; the heads point at their new places and the free pointer at the end of
        the last entry. Holes equal to the entries stay.
      </P>
      <ul>
        <li>
          <b>A rule of the lists alone.</b> The holes and the entries follow from the lists'
          history, which is the same in every tier, for every budget, for a run in one piece or in
          many, and for every replica of a shard. So a compaction comes at the same tick everywhere,
          and the bytes stay the same everywhere. It never happens for any other reason: not at the
          start or the end of a run, and not because a run is short of room.
        </li>
        <li>
          <b>Parts compact on their own.</b> The whole network and its parts compact at different
          ticks, since each file counts its own holes. They held the same lists in other bytes
          already, and the digest and the votes see the lists.
        </li>
        <li>
          <b>What it bounds.</b> After every barrier the heap holds at most twice its entries. A
          file whose incoming synapses don't grow in number keeps as many entries, so its section,
          compact when created, stays in the room a run plans (below): a whole network of a model
          that only moves (the test model <Code>drift.wesl</Code>, whose every synapse moves in
          every tick, compacts every second tick). A part of a network can gain entries when other
          parts' synapses move into it (a model that moves every synapse to neuron 0 fills part 0),
          and outgrow its room as a model that connects does.
        </li>
        <li>
          <b>Writing it.</b> A compaction changes the whole heap: the <Code>file</Code> tier writes
          the whole section and its shorter length with the tick, inside the "being written" window
          (<Ref to="safety" />
          ); the <Code>gpu</Code> and <Code>ram</Code> tiers write it at the end; a replica at its
          barrier. The GPU's view is made again.
        </li>
        <li>
          <b>No format change.</b> A compacted section is a valid version 9 section: between
          compactions no hole is reused, and an older file reads the same.
        </li>
      </ul>
      <H3>The room, and a run that outgrows it</H3>
      <ul>
        <li>
          <b>The room.</b> A run reads the section's length from the header and keeps twice that in
          RAM: the section, and as much again for it to grow into (<Code>SECTION_RESERVE</Code>
          ); twice again on memory the GPU shares. On top come what a barrier holds of the lists:
          the entries the barriers that pass the room may append before the run stops, the map of
          where each synapse is and what each synapse that moves or is added costs on the way (
          <Ref to="plan" /> has the numbers). Lists whose reserve is past the RAM budget are refused
          from the header's lengths, before a list is read. <Code>create</Code> builds the section
          in RAM and plans its chunks in what it leaves of the budget: a whole network's section is
          known before any GPU work (the heads and an entry for every synapse), and one past the
          budget is refused with the run's advice, to split the network into shards with{' '}
          <Code>--shard</Code>; a part's is planned at its share and checked as it grows, with the
          same advice. A file whose run would keep more for its lists than the budget is created
          with a warning.
        </li>
        <li>
          <b>Outgrowing it.</b> Lists that grow past the room at a barrier, the section in RAM or
          the view of a chunk on the GPU, end the run there, as a Ctrl-C does: the run finishes the
          tick, writes the file whole and complete at it, and exits with an error:
          <Pre>{`the incoming lists (synapseTarget) grew past the room this run planned for them at tick 4:
run again to go on; the next run plans for the lists as they are`}</Pre>
          Run it again: the next run plans its room for the lists as they are. A run in pieces gives
          the bytes of a run in one piece, so a stop costs a restart and nothing else. Parts run
          together all stop at the same tick.
        </li>
        <li>
          <b>Who outgrows it.</b> A model that connects (the test model <Code>grow.wesl</Code> adds
          a synapse to every neuron in every tick: no hole, nothing to compact) and a part that
          other parts' synapses move into. A whole network of a model that only moves stays in its
          room.
        </li>
        <li>
          <b>A replica</b> whose lists outgrow its room stops every replica, as a Ctrl-C does: it
          holds them, takes the furthest tick any of them is in and makes it everyone's last. No
          replica passes a barrier without every shard, so that is at most one tick past the
          outgrown lists, which that tick reads from a view buffer grown once for them (an error if
          the GPU has no room). Every replica writes its file at that tick, whole: those whose lists
          outgrew exit with the same error, the others with one that names the shard. Run again,
          every replica goes on from that tick (<Ref to="replicas" />
          ). A replica that is behind (another has completed more ticks) stops nobody: its group
          committed those ticks without it and goes on, so it writes its file where its lists
          outgrew and leaves alone, as any replica may, and catches up when run again.
        </li>
      </ul>
      <H3>On the GPU: a view of the chunk's lists</H3>
      <P>
        The section stays whole in RAM, where the host keeps it. The GPU holds only the lists of the
        chunk it runs, in binding 16: a <b>view</b>, the section's own layout made for the chunk's
        records alone. Bytes 0..8 hold its length, the head of the chunk's record <Code>j</Code>{' '}
        (the file's record <Code>first of the chunk + j</Code>) is at <Code>8 + 8·j</Code>, and the
        entries follow with no hole, each list in record order and in list order, linked within the
        view. The view of every record of a file is its section compacted.
      </P>
      <ul>
        <li>
          <b>Where views live.</b> A file of one chunk (the <Code>gpu</Code> tier) has one view,
          uploaded at the start and again after a barrier that changed a list. A file of several
          chunks makes each chunk's view on the host when the chunk is uploaded, from the section in
          RAM, and uploads it with the chunk's records.
        </li>
        <li>
          <b>The plan.</b> When a run starts it takes the list bytes of every record from the
          section, as a running sum (<Code>ListSizes</Code>). The largest view of a chunk of{' '}
          <Code>n</Code> neurons is <Code>8 + 8·n</Code> and the most list bytes any <Code>n</Code>{' '}
          consecutive neurons hold, wherever they start; the GPU budget holds it twice, with the
          chunk, and one binding must hold it (<Ref to="plan" />
          ). So the lists bound a chunk, not a network: the view buffer, twice the largest view,
          must stay within 4 GiB (one binding, 4 GiB − 4 at most, since the shader addresses bytes
          with 32-bit numbers), and the section must fit RAM.
        </li>
        <li>
          <b>A view that outgrows its buffer</b> at a barrier ends the run as above, naming the
          chunk and the GPU's room for its lists. The buffer follows from the chunk size, so where a
          run stops depends on its budgets; what it writes doesn't.
        </li>
      </ul>
      <H3>Shards and replicas</H3>
      <ul>
        <li>
          A part lists the synapses of every part that lead into its own neurons:{' '}
          <Code>create</Code> builds every file's lists from the whole space. The lists of the
          parts, one after the other, are the whole network's.
        </li>
        <li>
          Shards run together hand each other the changes of destination and the connects at the
          barrier (<Ref to="together" />
          ); replicas carry them in their batches, which are voted on (<Ref to="replicas" />
          ).
        </li>
        <li>
          A replica's vote covers its lists as they were when the tick began (the barrier changes
          them after the vote); a replica that takes a result takes the lists with it, the whole
          section, and checks them against the vote; <Code>spikke sync</Code> brings them with the
          rest.
        </li>
      </ul>
    </Section>
  );
}
