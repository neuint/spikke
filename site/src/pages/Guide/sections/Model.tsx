import { Code, DataTable, H3, Note, P, Pre, Section, Soft } from '../../../components';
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
            <b>Read.</b> Every neuron reads its <b>inbox</b>: one <Code>i32</Code> for each of the
            model's channels, holding the sum of what it was sent in the tick before.
          </li>
          <li>
            <b>Compute.</b> The model's <Code>neuron</Code> function turns the neuron's 16 info
            bytes and its inbox into new info bytes and an <b>output</b>, a <Code>u32</Code>.
          </li>
          <li>
            <b>Ask for edits.</b> Only if the model has a <Code>change</Code> function: the neuron
            may ask for up to <Code>CHANGES</Code> edits of any synapse of the network. They wait
            for the end of the tick (<Ref to="change" />
            ).
          </li>
          <li>
            <b>Ask for a synapse.</b> Only if the model has a <Code>connect</Code> function: the
            neuron may ask for one new synapse of its own, to any neuron. It too waits for the end
            of the tick (<Ref to="targets" />
            ).
          </li>
          <li>
            <b>Send.</b> The model's <Code>synapse</Code> function runs for <i>every</i> synapse of
            the neuron, whatever its output, with the synapse as it was when the tick began. It
            returns what the synapse sends (a channel and an amount, added to that channel of the{' '}
            <i>next</i> inbox of the neuron the synapse led to when the tick began) and what the
            synapse is from the next tick on: its info bytes and where it leads.
          </li>
          <li>
            <b>Edit.</b> When every neuron of every shard has run, the edits the neurons asked for
            are applied, in a fixed order, after what <Code>synapse</Code> made of each synapse.
            Then the lists of the synapses that lead to each neuron follow the synapses that moved,
            and get those the neurons asked for (<Ref to="targets" />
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
              <>A neuron's info bytes</>,
              <>
                Replaced by what <Code>neuron</Code> returns.
              </>,
            ],
            [
              <>Version bytes, of neurons and of synapses</>,
              <>
                Nothing: a tick reads them and hands them to the model (<Ref to="setup" />
                ).
              </>,
            ],
            [
              <>Synapses</>,
              <>
                Their info bytes and where they lead become what <Code>synapse</Code> returns, then
                what the edits of <Code>change</Code> set. Only the records that changed are written
                (
                <Ref to="change" />
                ).
              </>,
            ],
            [<>Inboxes</>, <>Replaced by the sums of what was sent in this tick.</>],
            [
              <>The lists of who leads to each neuron</>,
              <>
                Read in the tick. At its end a synapse that moved leaves one list and joins another,
                and a synapse added with <Code>connect</Code> joins one (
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
          in, and the same holds for what a tick makes of a synapse. So within a tick nobody reads
          what anybody writes, and it doesn't matter in which order the neurons run. That is what
          lets spikke run them thousands at a time on the GPU, in chunks of any size, from RAM or
          from the file, in one file or split over machines, and always get the <b>same bytes</b>.
        </P>
        <Pre>{`tick count 0 → 1   A reads its inbox (zeros in a new file) and fires;
                   its synapse to B adds 5 to B's next inbox
                   swap: B's inbox is now 5
tick count 1 → 2   B reads 5`}</Pre>
        <ul>
          <li>
            Amounts that reach the same neuron on the same channel are <b>added</b>, as 32-bit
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
          In the file they are the section before the last: for every neuron, <Code>CHANNELS</Code>{' '}
          values of 4 bytes. During a run both inboxes of the <i>whole file</i> stay on the GPU
          while neurons and synapses stream through in chunks, because a synapse of any chunk may
          lead to any neuron (<Ref to="host" />
          ). Each must fit one GPU buffer: <Code>4 · CHANNELS · neurons</Code> bytes. A network
          whose inboxes don't fit is split into shards (<Ref to="shards" />
          ).
        </P>
        <H3>Checking that two runs agree</H3>
        <P>
          <Code>spikke digest PATH…</Code> prints the tick a network is at and a SHA-256 of its
          state: the space, the synapses per neuron, the network id, the model and the tick, then
          every neuron record, synapse record and inbox in neuron order, and last the lists of who
          leads to each neuron, not their bytes (<Ref to="targets" />
          ). Given all the parts of a network it prints what the whole network in one file gives. It
          is the way to check that two runs, two tiers or two machines agree, and it only reads.
        </P>
        <Pre>{`$ spikke digest net.0of2.bin net.1of2.bin
network 0000000000000abc at tick 200: 5d0c…e1        (64 hex digits)`}</Pre>
      </Section>
      <Section id="model" title={title('model')} tags={['model']}>
        <P>
          A <b>model</b> says what a neuron and a synapse are. It is one WESL file (WGSL plus{' '}
          <Code>import</Code>) with a constant and four functions; if its neurons edit synapses, a
          second constant and a fifth function; and if they add synapses, a sixth. spikke has one
          built in; <Code>--model FILE</Code> uses yours.
        </P>
        <Pre>{`const CHANNELS: u32 = 1u;                 // inbox values per neuron, 1 to 16

fn initNeuron(context: NeuronContext) -> NeuronInfo
fn initSynapse(context: SynapseContext) -> SynapseInit
fn neuron(info: NeuronInfo, inbox: array<i32, CHANNELS>, context: NeuronContext) -> NeuronResult
fn synapse(info: SynapseInfo, neuron: NeuronInfo, output: u32, context: SynapseContext) -> SynapseResult

// optional: neurons that edit synapses, any of the network
const CHANGES: u32 = 2u;                  // edits a neuron may ask for in a tick, 1 to 16
fn change(info: NeuronInfo, output: u32, context: NeuronContext, k: u32) -> SynapseChange

// optional: neurons that add synapses of their own
fn connect(info: NeuronInfo, output: u32, context: NeuronContext) -> Connection`}</Pre>
        <DataTable
          head={[<>Function</>, <>Called</>, <>Returns</>]}
          rows={[
            [
              <Code>initNeuron</Code>,
              <>Once for every neuron, when the file is created.</>,
              <>The neuron's 16 info bytes.</>,
            ],
            [
              <Code>initSynapse</Code>,
              <>Once for every synapse, when the file is created.</>,
              <>The position of the neuron it leads to, and its 5 info bytes.</>,
            ],
            [
              <Code>neuron</Code>,
              <>In every tick, for every neuron, with its info and its inbox.</>,
              <>The new info bytes and the output; 0 means "send nothing".</>,
            ],
            [
              <Code>synapse</Code>,
              <>
                In every tick, for every synapse, also of a neuron whose output is 0. It is given
                the synapse's info and context as they were when the tick began, its own neuron's{' '}
                <i>new</i> info and that neuron's output.
              </>,
              <>
                A <Code>SynapseResult</Code>: the signal it sends now (a channel and an amount added
                to the next inbox of the neuron it led to), and its info bytes and the neuron it
                leads to from the next tick on.
              </>,
            ],
            [
              <Code>change</Code>,
              <>
                Only in a model that declares it: in every tick, right after <Code>neuron</Code>,
                for every neuron, <Code>CHANGES</Code> times (<Code>k</Code> = 0, 1, …), with the
                neuron's new info and its output.
              </>,
              <>
                A <Code>SynapseChange</Code>: an edit of any synapse of the network, or none (
                <Ref to="change" />
                ).
              </>,
            ],
            [
              <Code>connect</Code>,
              <>
                Only in a model that declares it: in every tick, right after <Code>change</Code>,
                once for every neuron, with the neuron's new info and its output.
              </>,
              <>
                A <Code>Connection</Code>: a new synapse from the neuron to any neuron, or none (
                <Ref to="targets" />
                ).
              </>,
            ],
          ]}
        />
        <H3>What a function is told</H3>
        <DataTable
          head={[<>Context field</>, <>Type</>, <>Holds</>]}
          rows={[
            [
              <Code>NeuronContext.position</Code>,
              <Code>Position</Code>,
              <>
                Where the neuron is: an array of <Code>D</Code> coordinates, one for each dimension
                of the space, dimension 0 first.
              </>,
            ],
            [
              <Code>NeuronContext.seed</Code>,
              <Code>u32</Code>,
              <>
                A number of this neuron's own, derived from the network id and its position. The
                same in every tick and on every machine.
              </>,
            ],
            [
              <Code>NeuronContext.tick</Code>,
              <Code>u32</Code>,
              <>
                The tick being run, counted from 0 (its low 32 bits); 0 in <Code>initNeuron</Code>.
              </>,
            ],
            [
              <Code>NeuronContext.version</Code>,
              <Code>u32</Code>,
              <>
                The neuron's version byte (<Ref to="setup" />
                ); 0 in <Code>initNeuron</Code>.
              </>,
            ],
            [
              <Code>NeuronContext.firstIncoming</Code>,
              <Code>u32</Code>,
              <>
                Where the list of the synapses that lead to the neuron starts, as the tick began; 0
                when none does, and in <Code>initNeuron</Code>. A cursor for this tick only (
                <Ref to="targets" />
                ).
              </>,
            ],
            [
              <Code>SynapseContext.source</Code>,
              <Code>Position</Code>,
              <>The neuron the synapse comes from.</>,
            ],
            [
              <Code>SynapseContext.destination</Code>,
              <Code>Position</Code>,
              <>
                The neuron it leads to; all zeros in <Code>initSynapse</Code>, which chooses it.
              </>,
            ],
            [
              <Code>SynapseContext.index</Code>,
              <Code>u32</Code>,
              <>Which of its neuron's synapses it is, from 0.</>,
            ],
            [
              <Code>SynapseContext.seed</Code>,
              <Code>u32</Code>,
              <>A number of this synapse's own, like a neuron's.</>,
            ],
            [
              <Code>SynapseContext.tick</Code>,
              <Code>u32</Code>,
              <>
                The tick being run; 0 in <Code>initSynapse</Code>.
              </>,
            ],
            [
              <Code>SynapseContext.version</Code>,
              <Code>u32</Code>,
              <>
                The synapse's version byte; 0 in <Code>initSynapse</Code>.
              </>,
            ],
            [
              <Code>SynapseContext.neuronVersion</Code>,
              <Code>u32</Code>,
              <>The version byte of the neuron the synapse comes from.</>,
            ],
          ]}
        />
        <H3>The types</H3>
        <DataTable
          head={[<>Type</>, <>Is</>]}
          rows={[
            [
              <Code>NeuronInfo</Code>,
              <>
                <Code>array&lt;u32, 4&gt;</Code>: the 16 info bytes of a neuron, four to a word.
                Byte <Code>b</Code> is bits <Code>8 · (b % 4)</Code> on of word <Code>b / 4</Code>,
                little-endian as in the file, so <Code>info[1]</Code> is the 32-bit number in bytes
                4..8.
              </>,
            ],
            [
              <Code>SynapseInfo</Code>,
              <>
                <Code>array&lt;u32, 2&gt;</Code>: the 5 info bytes of a synapse, laid out the same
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
              <Code>NeuronResult</Code>,
              <>
                <Code>info: NeuronInfo</Code>, <Code>output: u32</Code>.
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
              <Code>SynapseResult</Code>,
              <>
                <Code>signal: Signal</Code>, <Code>info: SynapseInfo</Code>,{' '}
                <Code>destination: Position</Code>. A synapse that stays as it is returns its{' '}
                <Code>info</Code> and <Code>context.destination</Code>.
              </>,
            ],
            [
              <Code>SynapseChange</Code>,
              <>
                <Code>wanted: bool</Code>, <Code>source: Position</Code>, <Code>index: u32</Code>,{' '}
                <Code>setInfo: bool</Code>, <Code>info: SynapseInfo</Code>,{' '}
                <Code>setDestination: bool</Code>, <Code>destination: Position</Code>: synapse{' '}
                <Code>index</Code> of the neuron at <Code>source</Code>, and what to set of it.
              </>,
            ],
            [
              <Code>Connection</Code>,
              <>
                <Code>wanted: bool</Code>, <Code>destination: Position</Code>: the neuron the new
                synapse leads to.
              </>,
            ],
            [
              <Code>SynapseInit</Code>,
              <>
                <Code>destination: Position</Code>, <Code>info: SynapseInfo</Code>.
              </>,
            ],
            [
              <Code>Neuron</Code>,
              <>
                <Code>version: u32</Code>, <Code>info: NeuronInfo</Code>: a neuron record, in a
                set-up file.
              </>,
            ],
            [
              <Code>Synapse</Code>,
              <>
                <Code>version: u32</Code>, <Code>info: SynapseInfo</Code>: a synapse record without
                where it leads, in a set-up file.
              </>,
            ],
          ]}
        />
        <H3>
          What a model can call (<Code>shaders/core/api.wesl</Code>)
        </H3>
        <DataTable
          head={[<>Function</>, <>Does</>]}
          rows={[
            [
              <Code>random(seed, salt) -&gt; u32</Code>,
              <>
                A number that looks random and depends only on its arguments. Pass the context's
                seed, and a different salt for each number a function needs.
              </>,
            ],
            [
              <Code>randomPosition(seed, salt) -&gt; Position</Code>,
              <>A position anywhere in the space, picked the same way.</>,
            ],
            [
              <Code>getDimensionSize(d) -&gt; u32</Code>,
              <>The size of dimension d of the space; 1 for a dimension the space doesn't have.</>,
            ],
            [
              <>
                <Code>getCoordinate(position, d)</Code>,{' '}
                <Code>setCoordinate(&amp;position, d, value)</Code>
              </>,
              <>
                Coordinate d of a position. A <Code>Position</Code> has a coordinate for each
                dimension of the space the model runs in, so <Code>position[2]</Code> doesn't
                compile in a sheet; through these two, a dimension the space doesn't have reads as 0
                and isn't written, and one model runs in spaces of any number of dimensions.
              </>,
            ],
            [
              <>
                <Code>getNeuronI32(info, at)</Code>, <Code>setNeuronI32(&amp;info, at, value)</Code>
              </>,
              <>
                A little-endian 32-bit integer in info bytes at..at + 4 of a neuron, at any byte: it
                may lie across two words.
              </>,
            ],
            [
              <>
                <Code>getNeuronU8(info, at)</Code>, <Code>setNeuronU8(&amp;info, at, value)</Code>
              </>,
              <>One info byte of a neuron; the setter keeps the low 8 bits.</>,
            ],
            [
              <>
                <Code>getSynapseI16(info, at)</Code>,{' '}
                <Code>setSynapseI16(&amp;info, at, value)</Code>
              </>,
              <>A little-endian signed 16-bit integer in info bytes at..at + 2 of a synapse.</>,
            ],
            [
              <>
                <Code>getSynapseU8(info, at)</Code>, <Code>setSynapseU8(&amp;info, at, value)</Code>
              </>,
              <>One info byte of a synapse.</>,
            ],
            [
              <>
                <Code>nextIncoming(at)</Code>, <Code>incomingSource(at)</Code>,{' '}
                <Code>incomingIndex(at)</Code>
              </>,
              <>
                Walk the list that starts at <Code>context.firstIncoming</Code>: the next entry (0
                at the end), the neuron the synapse comes from, and which of its synapses it is (
                <Code>NO_INDEX</Code> for one added by <Code>connect</Code>). In <Code>neuron</Code>
                , <Code>change</Code> and <Code>connect</Code> (
                <Ref to="targets" />
                ).
              </>,
            ],
            [
              <Code>positionAfter(start, steps)</Code>,
              <>
                From <Code>navigate.wesl</Code>: the position <Code>steps</Code> neurons after{' '}
                <Code>start</Code>, wrapping around the space (<Ref to="space" />
                ).
              </>,
            ],
          ]}
        />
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
            refused, and so is one with a function named <Code>learn</Code>, which is gone (
            <Ref to="change" />
            ).
          </li>
          <li>
            <b>
              <Code>connect</Code>
            </b>{' '}
            needs no constant: a model that declares the function gets a connect outbox with room
            for one synapse per neuron. A model without one compiles{' '}
            <Code>shaders/core/connecting.wesl</Code> in its place (<Ref to="targets" />
            ).
          </li>
          <li>
            <b>A synapse changes in two ways only</b>: through what its own <Code>synapse</Code>{' '}
            returns, and through the edits neurons ask for with <Code>change</Code>. Neither touches
            its version byte.
          </li>
        </ul>
        <Pre>{`spikke 64x64x16 8 net.bin --model my.wesl      # create with your model
spikke net.bin --ticks 1000 --model my.wesl    # run it; another model is refused`}</Pre>
        <H3>The built-in model</H3>
        <P>
          <Code>shaders/model.wesl</Code> is a complete example: leaky integrate-and-fire neurons
          wired at random, with one channel.
        </P>
        <DataTable
          head={[<>Bytes</>, <>Holds</>, <>Set when created</>]}
          rows={[
            [
              <>Neuron info 0..4</>,
              <>
                The potential, an <Code>i32</Code>.
              </>,
              <>A random 0 to 63, so that neurons don't all fire in the same tick.</>,
            ],
            [<>Neuron info 4..8</>, <>The threshold.</>, <>64.</>],
            [
              <>Neuron info 8..12</>,
              <>The drive: what the neuron gains in every tick by itself.</>,
              <>A random 0 to 23.</>,
            ],
            [
              <>Synapse info 0..2</>,
              <>
                The weight, an <Code>i16</Code>.
              </>,
              <>A random −8 to 23: mostly exciting, sometimes inhibiting.</>,
            ],
            [
              <>Synapse "to"</>,
              <>The neuron it leads to.</>,
              <>Anywhere in the space, at random.</>,
            ],
          ]}
        />
        <P>
          In a tick a quarter of the potential leaks away, the drive and the inbox are added, and at
          the threshold the neuron fires: its output is 1 and its potential starts again from 0. A
          firing neuron sends each synapse's weight on channel 0, and its synapses stay as they are:
          the built-in model has no <Code>change</Code>, and its <Code>synapse</Code> returns what
          it was given, so a tick writes no synapse. With a quarter leaking, the potential settles
          at four times the drive, so about a third of the neurons fire without being sent anything
          and keep the network active.
        </P>
        <Soft>
          <Code>rust/tests/models/ring.wesl</Code> is a model whose results can be worked out by
          hand (every neuron leads to the ones after it and sends in every tick), and{' '}
          <Code>still.wesl</Code> one where a neuron only counts its ticks. <Code>hebb.wesl</Code>,{' '}
          <Code>hop.wesl</Code> and <Code>nudge.wesl</Code> are worked out by hand too: synapses
          that change their own info, a synapse that changes where it leads, and neurons that edit
          synapses with <Code>change</Code> (<Ref to="change" />
          ). <Code>incoming.wesl</Code> reads the lists of who leads to a neuron,{' '}
          <Code>drift.wesl</Code> moves every synapse in every tick, and <Code>grow.wesl</Code> adds
          a synapse to every neuron in every tick (<Ref to="targets" />
          ). The tests use all of them.
        </Soft>
      </Section>
      <Section id="change" title={title('change')} tags={['model']}>
        <P>
          A synapse holds 5 info bytes and the position of the neuron it leads to. Both can change
          in a tick, in two ways: the synapse's own <Code>synapse</Code> call returns them, and a
          neuron's <Code>change</Code> asks to edit any synapse of the network. Its version byte
          never changes (<Ref to="setup" />
          ).
        </P>
        <H3>A synapse that changes itself</H3>
        <Pre>{`// A synapse whose neuron fired sends its weight and gets one heavier, up to 255.
fn synapse(info: SynapseInfo, neuron: NeuronInfo, output: u32, context: SynapseContext) -> SynapseResult {
    var next = info;
    var amount = 0;
    if (output != 0u) {
        amount = i32(getSynapseU8(info, 0u));
        setSynapseU8(&next, 0u, min(getSynapseU8(info, 0u) + 1u, 255u));
    }
    return SynapseResult(Signal(0u, amount), next, context.destination);
}`}</Pre>
        <ul>
          <li>
            <b>Every synapse, every tick.</b> <Code>synapse</Code> runs whether its neuron fired or
            not, so a synapse can change in a tick in which it sends nothing.
          </li>
          <li>
            <b>What it sees.</b> Its own info and context (source, destination, index, seed, tick,
            versions) as they were when the tick began, the info its neuron has after this tick's{' '}
            <Code>neuron</Code> call, and the neuron's output. It doesn't see the receiving neuron:
            that one may be in another chunk, another file or on another machine. A rule that needs
            something from the receiver has the receiver send it back as a signal.
          </li>
          <li>
            <b>Where it leads.</b> The <Code>destination</Code> it returns is where it leads from
            the next tick on; <Code>context.destination</Code> keeps it where it is. A coordinate
            outside the space is brought back into it (modulo the dimension's size), as in{' '}
            <Code>create</Code>.
          </li>
          <li>
            <b>What it sends</b> goes with the info, and to the neuron, it had when the tick began:
            a tick's signals never depend on what the same tick made of a synapse.
          </li>
        </ul>
        <H3>Neurons that edit synapses</H3>
        <Pre>{`const CHANGES: u32 = 1u;

// A neuron that fires turns synapse 0 of its neighbour along dimension 0 towards itself.
fn change(info: NeuronInfo, output: u32, context: NeuronContext, k: u32) -> SynapseChange {
    var edit: SynapseChange;                     // wanted: false, so nothing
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
          head={[<>Field of SynapseChange</>, <>Says</>]}
          rows={[
            [
              <Code>wanted</Code>,
              <>Whether the neuron asks for this edit at all; nothing else counts without it.</>,
            ],
            [
              <>
                <Code>source</Code>, <Code>index</Code>
              </>,
              <>
                Which synapse: synapse <Code>index</Code> (from 0) of the neuron at{' '}
                <Code>source</Code>, anywhere in the network.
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
            <b>When.</b> Right after <Code>neuron</Code>, <Code>CHANGES</Code> times for every
            neuron, <Code>k</Code> = 0 to <Code>CHANGES − 1</Code>, whatever its output, with the
            neuron's new info, its output and its context.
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
            <b>An edit to a synapse that doesn't exist</b> (an index of <Code>EDGES</Code> or more,
            or a source outside the space) is dropped and counted: the run's summary ends with{' '}
            <Code>dropped 3 edits to synapses that don't exist</Code>. A shard run alone drops the
            edits of synapses in the other shards, as it drops its signals to them, without counting
            them.
          </li>
          <li>
            <b>
              <Code>learn</Code> is gone.
            </b>{' '}
            A model that still declares it is refused: return the synapse's new info from{' '}
            <Code>synapse</Code>.
          </li>
        </ul>
        <H3>The order rule</H3>
        <P>
          A synapse can be changed in one tick by its own <Code>synapse</Code> and by any number of
          edits. What it ends up as is fixed, in every tier and however the network is split:
        </P>
        <ol>
          <li>
            A synapse sends with the info, and to the destination, it had when the tick began.
          </li>
          <li>
            Its own <Code>synapse</Code> result is written first, in the tick, into the words its
            invocation owns. A destination outside the space is brought back into it (
            <Code>% dimensions</Code>), as in <Code>create</Code>.
          </li>
          <li>
            Then come the edits from neurons, sorted by synapse (its source's index in the space,
            then its index), then by the neuron that asked (its index in the space, then{' '}
            <Code>k</Code>). Each edit sets only the fields it marks, and later ones win.
          </li>
          <li>
            A synapse whose destination changed makes one move: from where it led when the tick
            began to where it ends up. It leaves the old target's list of incoming synapses and goes
            onto the end of the new one's (<Ref to="targets" />
            ).
          </li>
          <li>
            Everything is read from tick <i>t</i> + 1.
          </li>
        </ol>
        <H3>Where the edits go</H3>
        <ol>
          <li>
            <b>The edit outbox.</b> The GPU never writes an edit into a synapse record: the record
            may be in words another invocation owns (<Ref to="words" />
            ), in another chunk or in another shard. <Code>tick</Code> writes it to the edit outbox
            instead, a record of <Code>2·D + 6</Code> words (the source's position, the index, the
            flags, two info words, the destination's position, the neuron that asked and{' '}
            <Code>k</Code>), and the host empties the outbox after every dispatch.
          </li>
          <li>
            <b>The barrier.</b> When every chunk, and every shard, has run the tick and the signals
            between shards are delivered, the host drops the edits to synapses that don't exist,
            routes each of the others to the shard that holds its synapse, sorts them by the order
            rule and applies them: to the synapses in RAM (and, in the <Code>gpu</Code> tier, to
            their words on the GPU), or, in the <Code>file</Code> tier, to the records in the file,
            each read, changed and written back.
          </li>
          <li>
            <b>The lists follow.</b> Each file's lists of incoming synapses take the moves of the
            tick and the synapses asked for with <Code>connect</Code> (<Ref to="targets" />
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
            A synapse whose new info and destination equal the old ones writes nothing. One that
            changed writes its record and adds its number in the chunk to the <Code>changed</Code>{' '}
            list, through an atomic counter. The list's order isn't defined and doesn't matter: each
            entry names a different record.
          </li>
          <li>
            <Code>gather</Code> copies the records the list names into a staging buffer of at most
            16 MiB, a batch at a time, and the host reads each batch back and puts its records into
            its copy of the chunk. So only what changed comes back from the GPU, and a tick that
            changes nothing reads back no synapse.
          </li>
          <li>
            The host keeps a bitmap of the synapses changed since the file was last written, one bit
            per synapse (<Code>EdgeChanges</Code>); an edit applied at the barrier marks its synapse
            the same way.
          </li>
          <li>
            A write of the file (the end of a run, a checkpoint, a replica's barrier, every tick in
            the <Code>file</Code> tier) writes only the records the bitmap marks, adjacent ones
            together. A tick that changes nothing writes no synapse. The last line of a run counts
            them: <Code>… 1200 synapse record(s) written</Code>.
          </li>
          <li>
            Uploads are as before: in the <Code>ram</Code> and <Code>file</Code> tiers every chunk's
            synapses go to the GPU in every tick; in the <Code>gpu</Code> tier they stay there.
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
          ). spikke gives it no meaning: it says which kind of neuron or synapse the record is, in
          whatever sense your model needs. One model can hold several kinds of neuron (excitatory
          and inhibitory, an input layer and the rest) and branch on the version it is handed.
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
                Read and handed to the model: <Code>context.version</Code> in <Code>neuron</Code>{' '}
                and <Code>change</Code>, <Code>context.version</Code> (the synapse's) and{' '}
                <Code>context.neuronVersion</Code> (its neuron's) in <Code>synapse</Code>. Never
                written: not by what <Code>synapse</Code> returns, nor by an edit.
              </>,
            ],
          ]}
        />
        <H3>A set-up file</H3>
        <P>
          A <b>set-up file</b> is a step between the model's <Code>initNeuron</Code> and{' '}
          <Code>initSynapse</Code> and the file: it is given every new record and returns the record
          the file gets. It is a WESL file with one or both of these functions:
        </P>
        <Pre>{`fn setupNeuron(neuron: Neuron, context: NeuronContext) -> Neuron
fn setupSynapse(synapse: Synapse, context: SynapseContext) -> Synapse`}</Pre>
        <P>
          <Code>Neuron</Code> and <Code>Synapse</Code> hold a <Code>version</Code> and the{' '}
          <Code>info</Code> bytes, so a set-up can change both. Pass it when the file is created,
          with <Code>--setup FILE</Code>; several are applied in the order given, each to what the
          one before returned:
        </P>
        <Pre>{`spikke 64x64x16 8 net.bin --model my.wesl --setup kinds.wesl --setup inputs.wesl
spikke net.bin --ticks 1000 --model my.wesl      # a run needs the model only`}</Pre>
        <Pre>{`// kinds.wesl: every fifth neuron along dimension 0 is of kind 2, the others of kind 1,
// and the synapses of a kind-2 neuron start with a negative weight.
import package::core::structs::{Neuron, NeuronContext, Synapse, SynapseContext};
import package::core::api::{getCoordinate, getSynapseI16, setSynapseI16};

fn setupNeuron(neuron: Neuron, context: NeuronContext) -> Neuron {
    let kind = select(1u, 2u, getCoordinate(context.position, 0u) % 5u == 0u);
    return Neuron(kind, neuron.info);
}

fn setupSynapse(synapse: Synapse, context: SynapseContext) -> Synapse {
    var info = synapse.info;
    if (context.neuronVersion == 2u) {
        setSynapseI16(&info, 0u, -abs(getSynapseI16(info, 0u)));
    }
    return Synapse(context.neuronVersion, info);
}`}</Pre>
        <ul>
          <li>
            <b>What it is told.</b> The same contexts as a model's functions. <Code>version</Code>{' '}
            is 0 in them (the record's own version is in the record); in <Code>setupSynapse</Code>,{' '}
            <Code>context.neuronVersion</Code> is the version of the synapse's neuron as every
            set-up file left it, and <Code>context.destination</Code> is where the synapse leads.
          </li>
          <li>
            <b>What it can't change.</b> Where a synapse leads: that is the model's{' '}
            <Code>initSynapse</Code>. A version is one byte: the low 8 bits of what is returned.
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
