import {
  Code,
  DataTable,
  FunctionTable,
  H3,
  Note,
  P,
  Pre,
  Section,
  Signature,
} from '../../../components';
import { Example } from './Example';
import { API_EDGE_INFO, API_INCOMING, API_NODE_INFO, API_RANDOM, API_SPACE } from './functions/api';
import { MODEL } from './functions/model';
import { title } from './nav';
import { Ref } from './Ref';
import { Targets } from './Targets';

/** The sections under "The model" in the list on the left. */
export function Model() {
  return (
    <>
      <Section id="tick" title={title('tick')} tags={['model']}>
        <P>
          A <b>tick</b> is one step of the whole network. Everything spikke does while it runs is
          ticks, one after the other, and every tick has the same steps:
        </P>
        <ol>
          <li>
            <b>Read.</b> Every node reads its <b>inbox</b>: one <Code>i32</Code> for each of the
            model's channels, holding the sum of what it was sent in the tick before.
          </li>
          <li>
            <b>Compute.</b> The model's <Code>node</Code> function turns the node's 16 info bytes
            and its inbox into new info bytes and an <b>output</b>, a <Code>u32</Code>.
          </li>
          <li>
            <b>Ask for edits.</b> Only if the model has a <Code>change</Code> function: the node may
            ask for up to <Code>CHANGES</Code> edits of any edge of the network. They wait for the
            end of the tick (<Ref to="change" />
            ).
          </li>
          <li>
            <b>Ask for an edge.</b> Only if the model has a <Code>connect</Code> function: the node
            may ask for one new edge of its own, to any node. It too waits for the end of the tick (
            <Ref to="targets" />
            ).
          </li>
          <li>
            <b>Send.</b> The model's <Code>edge</Code> function runs for <i>every</i> edge of the
            node, whatever its output, with the edge as it was when the tick began. It returns what
            the edge sends (a channel and an amount, added to that channel of the <i>next</i> inbox
            of the node the edge led to when the tick began) and what the edge is from the next tick
            on: its info bytes and where it leads.
          </li>
          <li>
            <b>Edit.</b> When every node of every shard has run, the edits the nodes asked for are
            applied, in a fixed order, after what <Code>edge</Code> made of each edge. Then the
            lists of the edges that lead to each node follow the edges that moved, and get those the
            nodes asked for (<Ref to="targets" />
            ).
          </li>
          <li>
            <b>Swap.</b> The next inboxes become the inboxes, the new next inboxes are zeros, and
            the network's tick count goes up by one.
          </li>
        </ol>
        <DataTable
          head={[<>Part of the network</>, <>What a tick does to it</>]}
          rows={[
            [
              <>A node's info bytes</>,
              <>
                Replaced by what <Code>node</Code> returns.
              </>,
            ],
            [
              <>Version bytes, of nodes and of edges</>,
              <>
                Nothing: a tick reads them and hands them to the model (<Ref to="setup" />
                ).
              </>,
            ],
            [
              <>Edges</>,
              <>
                Their info bytes and where they lead become what <Code>edge</Code> returns, then
                what the edits of <Code>change</Code> set. Only the records that changed are written
                (
                <Ref to="change" />
                ).
              </>,
            ],
            [<>Inboxes</>, <>Replaced by the sums of what was sent in this tick.</>],
            [
              <>The lists of who leads to each node</>,
              <>
                Read in the tick. At its end an edge that moved leaves one list and joins another,
                and an edge added with <Code>connect</Code> joins one (
                <Ref to="targets" />
                ).
              </>,
            ],
            [<>The tick count in the header</>, <>Plus one for every tick of the run.</>],
          ]}
        />
        <H3>Why there are two inboxes</H3>
        <P>
          A signal sent in tick <i>t</i> is read in tick <i>t</i> + 1, never in the tick it was sent
          in, and the same holds for what a tick makes of an edge. So within a tick nobody reads
          what anybody writes, and it doesn't matter in which order the nodes run. That is what lets
          spikke run them thousands at a time on the GPU, in chunks of any size, from RAM or from
          the file, in one file or split over machines, and always get the <b>same bytes</b>.
        </P>
        <Pre>{`tick count 0 → 1   A reads its inbox (zeros in a new file) and fires;
                   its edge to B adds 5 to B's next inbox
                   swap: B's inbox is now 5
tick count 1 → 2   B reads 5`}</Pre>
        <ul>
          <li>
            Amounts that reach the same node on the same channel are <b>added</b>, as 32-bit
            integers that wrap around. A sum doesn't depend on the order of its parts.
          </li>
          <li>A signal with amount 0, or on a channel the model doesn't have, sends nothing.</li>
          <li>
            Nothing is delayed further than one tick and nothing is lost: a model that wants a
            longer delay counts ticks in its info bytes.
          </li>
        </ul>
        <Note tone="warning" title="The one rule a model must keep">
          The same input must give the same output on every machine. A model's functions are pure
          and use integers: floats round differently on different GPUs, and one different bit makes
          two runs, or two replicas, disagree.
        </Note>
        <H3>The tick count</H3>
        <P>
          The header of a file holds how many ticks its network has been through (<Ref to="file" />
          ); a new file is at 0. <Code>spikke PATH --ticks N</Code> runs <Code>N</Code> ticks and
          leaves the file at the new count, with the inboxes of the last tick, so the next run goes
          on exactly where this one stopped. A model sees the count as <Code>context.tick</Code>,
          and an input file names the tick count at which a signal is read (<Ref to="feeds" />
          ).
        </P>
        <H3>Where the inboxes are</H3>
        <P>
          In the file they are the section before the last: for every node, <Code>CHANNELS</Code>{' '}
          values of 4 bytes. During a run both inboxes of the <i>whole file</i> stay on the GPU
          while nodes and edges stream through in chunks, because an edge of any chunk may lead to
          any node (<Ref to="host" />
          ). Each must fit one GPU buffer: <Code>4 · CHANNELS · nodes</Code> bytes. A network whose
          inboxes don't fit is split into shards (<Ref to="shards" />
          ).
        </P>
        <H3>Checking that two runs agree</H3>
        <P>
          <Code>spikke digest PATH…</Code> prints the tick a network is at and a SHA-256 of its
          state: the space, the edges per node, the network id, the model and the tick, then every
          node record, edge record and inbox in node order, and last the lists of who leads to each
          node, not their bytes (<Ref to="targets" />
          ). Given all the parts of a network it prints what the whole network in one file gives. It
          is the way to check that two runs, two tiers or two machines agree, and it only reads.
        </P>
        <Pre lang="shell">{`$ spikke digest net.0of2.bin net.1of2.bin
network 0000000000000abc at tick 200: 5d0c…e1        (64 hex digits)`}</Pre>
      </Section>
      <Section id="model" title={title('model')} tags={['model']}>
        <P>
          A <b>model</b> says what a node and an edge are. It is one WESL file (WGSL plus{' '}
          <Code>import</Code>) with a constant and four functions; if its nodes edit edges, a second
          constant and a fifth function; and if they add edges, a sixth. spikke has one built in;{' '}
          <Code>--model FILE</Code> uses yours. A whole small one, with the commands that run it, is
          in the <Ref to="quick" named />.
        </P>
        <Pre lang="wesl">{`const CHANNELS: u32 = 1u;                 // inbox values per node, 1 to 16

fn initNode(context: NodeContext) -> NodeInfo
fn initEdge(context: EdgeContext) -> EdgeInit
fn node(info: NodeInfo, inbox: array<i32, CHANNELS>, context: NodeContext) -> NodeResult
fn edge(info: EdgeInfo, node: NodeInfo, output: u32, context: EdgeContext) -> EdgeResult

// optional: nodes that edit edges, any of the network
const CHANGES: u32 = 2u;                  // edits a node may ask for in a tick, 1 to 16
fn change(info: NodeInfo, output: u32, context: NodeContext, k: u32) -> EdgeChange

// optional: nodes that add edges of their own
fn connect(info: NodeInfo, output: u32, context: NodeContext) -> Connection`}</Pre>
        <P>
          Each function has a row of its own below, here and in every table of functions of this
          guide. A parameter's name is a button: <b>click it to read what the parameter is</b>, and
          click it again, or anywhere else, to put that away. <Ref to="example" named /> writes the
          six lines above out for a real model, one line at a time, with the reason for each.
        </P>
        <div className="functions calls">
          <DataTable
            head={[<>Function</>, <>Called</>, <>Returns</>]}
            rows={[
              [
                <Signature of={MODEL.initNode} />,
                <>Once for every node, when the file is created.</>,
                <>The node's 16 info bytes.</>,
              ],
              [
                <Signature of={MODEL.initEdge} />,
                <>Once for every edge, when the file is created.</>,
                <>The position of the node it leads to, and its 5 info bytes.</>,
              ],
              [
                <Signature of={MODEL.node} />,
                <>In every tick, for every node, with its info and its inbox.</>,
                <>The new info bytes and the output; 0 means "send nothing".</>,
              ],
              [
                <Signature of={MODEL.edge} />,
                <>
                  In every tick, for every edge, also of a node whose output is 0. It is given the
                  edge's info and context as they were when the tick began, its own node's{' '}
                  <i>new</i> info and that node's output.
                </>,
                <>
                  An <Code>EdgeResult</Code>: the signal it sends now (a channel and an amount added
                  to the next inbox of the node it led to), and its info bytes and the node it leads
                  to from the next tick on.
                </>,
              ],
              [
                <Signature of={MODEL.change} />,
                <>
                  Only in a model that declares it: in every tick, right after <Code>node</Code>,
                  for every node, <Code>CHANGES</Code> times (<Code>k</Code> = 0, 1, …), with the
                  node's new info and its output.
                </>,
                <>
                  An <Code>EdgeChange</Code>: an edit of any edge of the network, or none (
                  <Ref to="change" />
                  ).
                </>,
              ],
              [
                <Signature of={MODEL.connect} />,
                <>
                  Only in a model that declares it: in every tick, right after <Code>change</Code>,
                  once for every node, with the node's new info and its output.
                </>,
                <>
                  A <Code>Connection</Code>: a new edge from the node to any node, or none (
                  <Ref to="targets" />
                  ).
                </>,
              ],
            ]}
          />
        </div>
        <H3>What a function is told</H3>
        <DataTable
          head={[<>Context field</>, <>Type</>, <>Holds</>]}
          rows={[
            [
              <Code>NodeContext.position</Code>,
              <Code>Position</Code>,
              <>
                Where the node is: an array of <Code>D</Code> coordinates, one for each dimension of
                the space, dimension 0 first.
              </>,
            ],
            [
              <Code>NodeContext.seed</Code>,
              <Code>u32</Code>,
              <>
                A number of this node's own, derived from the network id and its position. The same
                in every tick and on every machine.
              </>,
            ],
            [
              <Code>NodeContext.tick</Code>,
              <Code>u32</Code>,
              <>
                The tick being run, counted from 0 (its low 32 bits); 0 in <Code>initNode</Code>.
              </>,
            ],
            [
              <Code>NodeContext.version</Code>,
              <Code>u32</Code>,
              <>
                The node's version byte (<Ref to="setup" />
                ); 0 in <Code>initNode</Code>.
              </>,
            ],
            [
              <Code>NodeContext.firstIncoming</Code>,
              <Code>u32</Code>,
              <>
                Where the list of the edges that lead to the node starts, as the tick began; 0 when
                none does, and in <Code>initNode</Code>. A cursor for this tick only (
                <Ref to="targets" />
                ).
              </>,
            ],
            [
              <Code>EdgeContext.source</Code>,
              <Code>Position</Code>,
              <>The node the edge comes from.</>,
            ],
            [
              <Code>EdgeContext.destination</Code>,
              <Code>Position</Code>,
              <>
                The node it leads to; all zeros in <Code>initEdge</Code>, which chooses it.
              </>,
            ],
            [
              <Code>EdgeContext.index</Code>,
              <Code>u32</Code>,
              <>Which of its node's edges it is, from 0.</>,
            ],
            [
              <Code>EdgeContext.seed</Code>,
              <Code>u32</Code>,
              <>A number of this edge's own, like a node's.</>,
            ],
            [
              <Code>EdgeContext.tick</Code>,
              <Code>u32</Code>,
              <>
                The tick being run; 0 in <Code>initEdge</Code>.
              </>,
            ],
            [
              <Code>EdgeContext.version</Code>,
              <Code>u32</Code>,
              <>
                The edge's version byte; 0 in <Code>initEdge</Code>.
              </>,
            ],
            [
              <Code>EdgeContext.nodeVersion</Code>,
              <Code>u32</Code>,
              <>The version byte of the node the edge comes from.</>,
            ],
          ]}
        />
        <H3>The types</H3>
        <DataTable
          head={[<>Type</>, <>Is</>]}
          rows={[
            [
              <Code>NodeInfo</Code>,
              <>
                <Code>array&lt;u32, 4&gt;</Code>: the 16 info bytes of a node, four to a word. Byte{' '}
                <Code>b</Code> is bits <Code>8 · (b % 4)</Code> on of word <Code>b / 4</Code>,
                little-endian as in the file, so <Code>info[1]</Code> is the 32-bit number in bytes
                4..8.
              </>,
            ],
            [
              <Code>EdgeInfo</Code>,
              <>
                <Code>array&lt;u32, 2&gt;</Code>: the 5 info bytes of an edge, laid out the same
                way: <Code>info[0]</Code> is bytes 0..4 and the low 8 bits of <Code>info[1]</Code>{' '}
                are byte 4. The other 24 bits of <Code>info[1]</Code> aren't kept: they read as 0.
              </>,
            ],
            [
              <Code>Position</Code>,
              <>
                <Code>array&lt;u32, D&gt;</Code>: one coordinate per dimension of the space.
              </>,
            ],
            [
              <Code>NodeResult</Code>,
              <>
                <Code>info: NodeInfo</Code>, <Code>output: u32</Code>.
              </>,
            ],
            [
              <Code>Signal</Code>,
              <>
                <Code>channel: u32</Code>, <Code>amount: i32</Code>. An amount of 0, or a channel
                the model doesn't have, sends nothing.
              </>,
            ],
            [
              <Code>EdgeResult</Code>,
              <>
                <Code>signal: Signal</Code>, <Code>info: EdgeInfo</Code>,{' '}
                <Code>destination: Position</Code>. An edge that stays as it is returns its{' '}
                <Code>info</Code> and <Code>context.destination</Code>.
              </>,
            ],
            [
              <Code>EdgeChange</Code>,
              <>
                <Code>wanted: bool</Code>, <Code>source: Position</Code>, <Code>index: u32</Code>,{' '}
                <Code>setInfo: bool</Code>, <Code>info: EdgeInfo</Code>,{' '}
                <Code>setDestination: bool</Code>, <Code>destination: Position</Code>: edge{' '}
                <Code>index</Code> of the node at <Code>source</Code>, and what to set of it.
              </>,
            ],
            [
              <Code>Connection</Code>,
              <>
                <Code>wanted: bool</Code>, <Code>destination: Position</Code>: the node the new edge
                leads to.
              </>,
            ],
            [
              <Code>EdgeInit</Code>,
              <>
                <Code>destination: Position</Code>, <Code>info: EdgeInfo</Code>.
              </>,
            ],
            [
              <Code>Node</Code>,
              <>
                <Code>version: u32</Code>, <Code>info: NodeInfo</Code>: a node record, in a set-up
                file.
              </>,
            ],
            [
              <Code>Edge</Code>,
              <>
                <Code>version: u32</Code>, <Code>info: EdgeInfo</Code>: an edge record without where
                it leads, in a set-up file.
              </>,
            ],
          ]}
        />
        <H3>
          What a model can call (<Code>shaders/core/api.wesl</Code>)
        </H3>
        <P>
          A model imports what it calls: <Code>import package::core::api::&#123;random&#125;;</Code>
          . Every function is declared here as it is in the file; click a parameter to read what to
          pass.
        </P>
        <FunctionTable title="Random numbers" functions={API_RANDOM}>
          Numbers that look random and are the same on every machine, so a file created twice from
          the same network id is the same file.
        </FunctionTable>
        <FunctionTable title="The space" functions={API_SPACE}>
          Positions and their coordinates (<Ref to="space" />
          ). <Code>positionAfter</Code> is in <Code>shaders/core/navigate.wesl</Code>: import it
          from <Code>package::core::navigate</Code>.
        </FunctionTable>
        <FunctionTable title="A node's info bytes" functions={API_NODE_INFO}>
          A <Code>NodeInfo</Code> is four words; these read and write a number at any of its 16
          bytes. A word can be used as it is too: <Code>info[1]</Code> is the number in bytes 4..8.
        </FunctionTable>
        <FunctionTable title="An edge's info bytes" functions={API_EDGE_INFO}>
          The same for the 5 bytes of an <Code>EdgeInfo</Code>.
        </FunctionTable>
        <FunctionTable title="The edges that lead to a node" functions={API_INCOMING}>
          In <Code>node</Code>, <Code>change</Code> and <Code>connect</Code>: a walk of the list
          that starts at <Code>context.firstIncoming</Code> (<Ref to="targets" />
          ).
        </FunctionTable>
        <H3>The rules</H3>
        <ul>
          <li>
            <b>Pure, with integers.</b> The same arguments give the same result on every machine. No
            floats, and nothing kept between calls except in the info bytes.
          </li>
          <li>
            <b>
              <Code>CHANNELS</Code> is a plain number
            </b>{' '}
            from 1 to 16, written as <Code>const CHANNELS: u32 = 2u;</Code>. The host reads it from
            the source before the shader is compiled, because it sizes the inboxes.
          </li>
          <li>
            <b>Compiled when a run starts</b>, together with spikke's own shader modules. A mistake
            stops the run with the compiler's message.
          </li>
          <li>
            <b>A file runs only with the model that created it.</b> The header keeps the channel
            count and a hash (FNV-1a) of the model's source; a run with another model is refused
            with both hashes. Changing a comment changes the hash.
          </li>
          <li>
            <b>
              <Code>CHANGES</Code> too
            </b>{' '}
            is a plain number, from 1 to 16, and only in a model with a <Code>change</Code>{' '}
            function: the host sizes the edit outbox by it. A model with one and not the other is
            refused (<Ref to="change" />
            ).
          </li>
          <li>
            <b>
              <Code>connect</Code>
            </b>{' '}
            needs no constant: a model that declares the function gets a connect outbox with room
            for one edge per node. A model without one compiles{' '}
            <Code>shaders/core/connecting.wesl</Code> in its place (<Ref to="targets" />
            ).
          </li>
          <li>
            <b>An edge changes in two ways only</b>: through what its own <Code>edge</Code> returns,
            and through the edits nodes ask for with <Code>change</Code>. Neither touches its
            version byte.
          </li>
        </ul>
        <Pre lang="shell">{`spikke 64x64x16 8 net.bin --model my.wesl      # create with your model
spikke net.bin --ticks 1000 --model my.wesl    # run it; another model is refused`}</Pre>
        <H3>The built-in model</H3>
        <P>
          <Code>shaders/model.wesl</Code> is a complete example: leaky integrate-and-fire nodes
          wired at random, with one channel. <Ref to="example" named /> writes it from an empty
          file: what its records hold, and every line of its four functions with what the line does
          and why it is there.
        </P>
      </Section>
      <Example />
      <Section id="change" title={title('change')} tags={['model']}>
        <P>
          An edge holds 5 info bytes and the position of the node it leads to. Both can change in a
          tick, in two ways: the edge's own <Code>edge</Code> call returns them, and a node's{' '}
          <Code>change</Code> asks to edit any edge of the network. Its version byte never changes (
          <Ref to="setup" />
          ).
        </P>
        <H3>An edge that changes itself</H3>
        <Pre lang="wesl">{`// An edge whose node fired sends its weight and gets one heavier, up to 255.
fn edge(info: EdgeInfo, node: NodeInfo, output: u32, context: EdgeContext) -> EdgeResult {
    var next = info;
    var amount = 0;
    if (output != 0u) {
        amount = i32(getEdgeU8(info, 0u));
        setEdgeU8(&next, 0u, min(getEdgeU8(info, 0u) + 1u, 255u));
    }
    return EdgeResult(Signal(0u, amount), next, context.destination);
}`}</Pre>
        <ul>
          <li>
            <b>Every edge, every tick.</b> <Code>edge</Code> runs whether its node fired or not, so
            an edge can change in a tick in which it sends nothing.
          </li>
          <li>
            <b>What it sees.</b> Its own info and context (source, destination, index, seed, tick,
            versions) as they were when the tick began, the info its node has after this tick's{' '}
            <Code>node</Code> call, and the node's output. It doesn't see the receiving node: that
            one may be in another chunk, another file or on another machine. A rule that needs
            something from the receiver has the receiver send it back as a signal.
          </li>
          <li>
            <b>Where it leads.</b> The <Code>destination</Code> it returns is where it leads from
            the next tick on; <Code>context.destination</Code> keeps it where it is. A coordinate
            outside the space is brought back into it (modulo the dimension's size), as in{' '}
            <Code>create</Code>.
          </li>
          <li>
            <b>What it sends</b> goes with the info, and to the node, it had when the tick began: a
            tick's signals never depend on what the same tick made of an edge.
          </li>
        </ul>
        <H3>Nodes that edit edges</H3>
        <Pre lang="wesl">{`const CHANGES: u32 = 1u;

// A node that fires turns edge 0 of its neighbour along dimension 0 towards itself.
fn change(info: NodeInfo, output: u32, context: NodeContext, k: u32) -> EdgeChange {
    var edit: EdgeChange;                     // wanted: false, so nothing
    if (output != 0u) {
        edit.wanted = true;
        edit.source = context.position;
        let next = (getCoordinate(context.position, 0u) + 1u) % getDimensionSize(0u);
        setCoordinate(&edit.source, 0u, next);
        edit.index = 0u;
        edit.setDestination = true;
        edit.destination = context.position;
    }
    return edit;
}`}</Pre>
        <DataTable
          head={[<>Field of EdgeChange</>, <>Says</>]}
          rows={[
            [
              <Code>wanted</Code>,
              <>Whether the node asks for this edit at all; nothing else counts without it.</>,
            ],
            [
              <>
                <Code>source</Code>, <Code>index</Code>
              </>,
              <>
                Which edge: edge <Code>index</Code> (from 0) of the node at <Code>source</Code>,
                anywhere in the network.
              </>,
            ],
            [
              <>
                <Code>setInfo</Code>, <Code>info</Code>
              </>,
              <>Whether to set its 5 info bytes, and to what.</>,
            ],
            [
              <>
                <Code>setDestination</Code>, <Code>destination</Code>
              </>,
              <>
                Whether to set where it leads, and where. A destination outside the space is brought
                back into it.
              </>,
            ],
          ]}
        />
        <ul>
          <li>
            <b>When.</b> Right after <Code>node</Code>, <Code>CHANGES</Code> times for every node,{' '}
            <Code>k</Code> = 0 to <Code>CHANGES − 1</Code>, whatever its output, with the node's new
            info, its output and its context.
          </li>
          <li>
            <b>
              <Code>CHANGES</Code>
            </b>{' '}
            is a plain number from 1 to 16, fixed per model like <Code>CHANNELS</Code>: the host
            reads it before compiling the shader, because it sizes the edit outbox. A model without{' '}
            <Code>change</Code> declares none (or 0), and the shader then compiles{' '}
            <Code>shaders/core/changing.wesl</Code>, whose <Code>change</Code> is never called.
          </li>
          <li>
            <b>An edit to an edge that doesn't exist</b> (an index of <Code>EDGES</Code> or more, or
            a source outside the space) is dropped and counted: the run's summary ends with{' '}
            <Code>dropped 3 edits to edges that don't exist</Code>. A shard run alone drops the
            edits of edges in the other shards, as it drops its signals to them, without counting
            them.
          </li>
        </ul>
        <H3>The order rule</H3>
        <P>
          An edge can be changed in one tick by its own <Code>edge</Code> and by any number of
          edits. What it ends up as is fixed, in every tier and however the network is split:
        </P>
        <ol>
          <li>An edge sends with the info, and to the destination, it had when the tick began.</li>
          <li>
            Its own <Code>edge</Code> result is written first, in the tick, into the words its
            invocation owns. A destination outside the space is brought back into it (
            <Code>% dimensions</Code>), as in <Code>create</Code>.
          </li>
          <li>
            Then come the edits from nodes, sorted by edge (its source's index in the space, then
            its index), then by the node that asked (its index in the space, then <Code>k</Code>).
            Each edit sets only the fields it marks, and later ones win.
          </li>
          <li>
            An edge whose destination changed makes one move: from where it led when the tick began
            to where it ends up. It leaves the old target's list of incoming edges and goes onto the
            end of the new one's (<Ref to="targets" />
            ).
          </li>
          <li>
            Everything is read from tick <i>t</i> + 1.
          </li>
        </ol>
        <H3>Where the edits go</H3>
        <ol>
          <li>
            <b>The edit outbox.</b> The GPU never writes an edit into an edge record: the record may
            be in words another invocation owns (<Ref to="words" />
            ), in another chunk or in another shard. <Code>tick</Code> writes it to the edit outbox
            instead, a record of <Code>2·D + 6</Code> words (the source's position, the index, the
            flags, two info words, the destination's position, the node that asked and{' '}
            <Code>k</Code>), and the host empties the outbox after every dispatch.
          </li>
          <li>
            <b>The barrier.</b> When every chunk, and every shard, has run the tick and the signals
            between shards are delivered, the host drops the edits to edges that don't exist, routes
            each of the others to the shard that holds its edge, sorts them by the order rule and
            applies them: to the edges in RAM (and, in the <Code>gpu</Code> tier, to their words on
            the GPU), or, in the <Code>file</Code> tier, to the records in the file, each read,
            changed and written back.
          </li>
          <li>
            <b>The lists follow.</b> Each file's lists of incoming edges take the moves of the tick
            and the edges asked for with <Code>connect</Code> (<Ref to="targets" />
            ).
          </li>
          <li>
            <b>Then the tick ends</b>: the inboxes swap (<Ref to="tick" />
            ).
          </li>
        </ol>
        <P>
          Between processes the edits travel with the signals, in the batches the replicas vote on (
          <Ref to="replicas" />
          ).
        </P>
        <H3>Only what changed is written</H3>
        <ul>
          <li>
            An edge whose new info and destination equal the old ones writes nothing. One that
            changed writes its record and adds its number in the chunk to the <Code>changed</Code>{' '}
            list, through an atomic counter. The list's order isn't defined and doesn't matter: each
            entry names a different record.
          </li>
          <li>
            <Code>gather</Code> copies the records the list names into a staging buffer of at most
            16 MiB, a batch at a time, and the host reads each batch back and puts its records into
            its copy of the chunk. So only what changed comes back from the GPU, and a tick that
            changes nothing reads back no edge.
          </li>
          <li>
            The host keeps a bitmap of the edges changed since the file was last written, one bit
            per edge (<Code>EdgeChanges</Code>); an edit applied at the barrier marks its edge the
            same way.
          </li>
          <li>
            A write of the file (the end of a run, a checkpoint, a replica's barrier, every tick in
            the <Code>file</Code> tier) writes only the records the bitmap marks, adjacent ones
            together. A tick that changes nothing writes no edge. The last line of a run counts
            them: <Code>… 1200 edge record(s) written</Code>.
          </li>
          <li>
            Uploads are as before: in the <Code>ram</Code> and <Code>file</Code> tiers every chunk's
            edges go to the GPU in every tick; in the <Code>gpu</Code> tier they stay there.
          </li>
          <li>
            The list, the staging buffer and the edit outbox take GPU memory, which the plan counts
            (<Ref to="plan" />
            ).
          </li>
        </ul>
      </Section>
      <Targets />
      <Section id="setup" title={title('setup')} tags={['model']}>
        <P>
          Every record starts with a <b>version byte</b> (<Ref to="records" />
          ). spikke gives it no meaning: it says which kind of node or edge the record is, in
          whatever sense your model needs. One model can hold several kinds of node (excitatory and
          inhibitory, an input layer and the rest) and branch on the version it is handed.
        </P>
        <DataTable
          head={[<>When</>, <>What happens to a version byte</>]}
          rows={[
            [
              <>The file is created</>,
              <>
                0, then whatever the set-up files return for the record. Without a set-up file it
                stays 0.
              </>,
            ],
            [
              <>A tick</>,
              <>
                Read and handed to the model: <Code>context.version</Code> in <Code>node</Code> and{' '}
                <Code>change</Code>, <Code>context.version</Code> (the edge's) and{' '}
                <Code>context.nodeVersion</Code> (its node's) in <Code>edge</Code>. Never written:
                not by what <Code>edge</Code> returns, nor by an edit.
              </>,
            ],
          ]}
        />
        <H3>A set-up file</H3>
        <P>
          A <b>set-up file</b> is a step between the model's <Code>initNode</Code> and{' '}
          <Code>initEdge</Code> and the file: it is given every new record and returns the record
          the file gets. It is a WESL file with one or both of these functions:
        </P>
        <Pre lang="wesl">{`fn setupNode(node: Node, context: NodeContext) -> Node
fn setupEdge(edge: Edge, context: EdgeContext) -> Edge`}</Pre>
        <P>
          <Code>Node</Code> and <Code>Edge</Code> hold a <Code>version</Code> and the{' '}
          <Code>info</Code> bytes, so a set-up can change both. Pass it when the file is created,
          with <Code>--setup FILE</Code>; several are applied in the order given, each to what the
          one before returned:
        </P>
        <Pre lang="shell">{`spikke 64x64x16 8 net.bin --model my.wesl --setup kinds.wesl --setup inputs.wesl
spikke net.bin --ticks 1000 --model my.wesl      # a run needs the model only`}</Pre>
        <Pre lang="wesl">{`// kinds.wesl: every fifth node along dimension 0 is of kind 2, the others of kind 1,
// and the edges of a kind-2 node start with a negative weight.
import package::core::structs::{Node, NodeContext, Edge, EdgeContext};
import package::core::api::{getCoordinate, getEdgeI16, setEdgeI16};

fn setupNode(node: Node, context: NodeContext) -> Node {
    let kind = select(1u, 2u, getCoordinate(context.position, 0u) % 5u == 0u);
    return Node(kind, node.info);
}

fn setupEdge(edge: Edge, context: EdgeContext) -> Edge {
    var info = edge.info;
    if (context.nodeVersion == 2u) {
        setEdgeI16(&info, 0u, -abs(getEdgeI16(info, 0u)));
    }
    return Edge(context.nodeVersion, info);
}`}</Pre>
        <ul>
          <li>
            <b>What it is told.</b> The same contexts as a model's functions. <Code>version</Code>{' '}
            is 0 in them (the record's own version is in the record); in <Code>setupEdge</Code>,{' '}
            <Code>context.nodeVersion</Code> is the version of the edge's node as every set-up file
            left it, and <Code>context.destination</Code> is where the edge leads.
          </li>
          <li>
            <b>What it can't change.</b> Where an edge leads: that is the model's{' '}
            <Code>initEdge</Code>. A version is one byte: the low 8 bits of what is returned.
          </li>
          <li>
            <b>The same rules as a model</b>: pure, with integers, so every tier, every split into
            shards and every machine gives the same bytes. It runs on the GPU, inside the step that
            creates the records.
          </li>
          <li>
            <b>Only when the file is created.</b> <Code>--setup</Code> with an existing file is
            refused. A run needs the model and not the set-up files.
          </li>
          <li>
            <b>The header keeps a hash</b> of the set-up files' sources, in their order (0 without
            any): the parts of one network must have been created with the same ones, and files that
            differ in it aren't run together (<Ref to="shards" />
            ).
          </li>
          <li>
            <b>A file with neither function</b> is refused, and a mistake in one stops the creation
            with the compiler's message, before anything is written.
          </li>
        </ul>
      </Section>
    </>
  );
}
