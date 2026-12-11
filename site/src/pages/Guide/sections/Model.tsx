import { Code, DataTable, H3, Note, P, Pre, Section, Soft } from '../../../components';
import { title } from './nav';
import { Ref } from './Ref';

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
            <b>Send.</b> If the output isn't 0, the model's <Code>synapse</Code> function is asked
            for each of the neuron's synapses what it sends: a channel and an amount. The amount is
            added to that channel of the <i>next</i> inbox of the neuron the synapse leads to.
          </li>
          <li>
            <b>Learn.</b> Only if the model has a <Code>learn</Code> function: every synapse gets
            new info bytes from it. A synapse sends with the info it had <i>before</i> the tick;
            what it learned counts from the next tick on.
          </li>
          <li>
            <b>Swap.</b> When every neuron has run, the next inboxes become the inboxes, the new
            next inboxes are zeros, and the network's tick count goes up by one.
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
                Only read, unless the model learns: then every synapse's info bytes are replaced by
                what <Code>learn</Code> returns. Where a synapse leads never changes.
              </>,
            ],
            [<>Inboxes</>, <>Replaced by the sums of what was sent in this tick.</>],
            [<>The tick count in the header</>, <>Plus one for every tick of the run.</>],
          ]}
        />
        <H3>Why there are two inboxes</H3>
        <P>
          A signal sent in tick <i>t</i> is read in tick <i>t</i> + 1, never in the tick it was sent
          in. So within a tick nobody reads what anybody writes, and it doesn't matter in which
          order the neurons run. That is what lets spikke run them thousands at a time on the GPU,
          in chunks of any size, from RAM or from the file, in one file or split over machines, and
          always get the <b>same bytes</b>.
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
          In the file they are the last section: for every neuron, <Code>CHANNELS</Code> values of 4
          bytes. During a run both inboxes of the <i>whole file</i> stay on the GPU while neurons
          and synapses stream through in chunks, because a synapse of any chunk may lead to any
          neuron (<Ref to="host" />
          ). Each must fit one GPU buffer: <Code>4 · CHANNELS · neurons</Code> bytes. A network
          whose inboxes don't fit is split into shards (<Ref to="shards" />
          ).
        </P>
        <H3>Checking that two runs agree</H3>
        <P>
          <Code>spikke digest PATH…</Code> prints the tick a network is at and a SHA-256 of its
          state: the space, the synapses per neuron, the network id, the model and the tick, then
          every neuron record, synapse record and inbox in neuron order. Given all the parts of a
          network it prints what the whole network in one file gives. It is the way to check that
          two runs, two tiers or two machines agree, and it only reads.
        </P>
        <Pre>{`$ spikke digest net.0of2.bin net.1of2.bin
network 0000000000000abc at tick 200: 5d0c…e1        (64 hex digits)`}</Pre>
      </Section>
      <Section id="model" title={title('model')} tags={['model']}>
        <P>
          A <b>model</b> says what a neuron and a synapse are. It is one WESL file (WGSL plus{' '}
          <Code>import</Code>) with a constant, four functions and, if its synapses learn, a fifth.
          spikke has one built in; <Code>--model FILE</Code> uses yours.
        </P>
        <Pre>{`const CHANNELS: u32 = 1u;                 // inbox values per neuron, 1 to 16

fn initNeuron(context: NeuronContext) -> NeuronInfo
fn initSynapse(context: SynapseContext) -> SynapseInit
fn neuron(info: NeuronInfo, inbox: array<i32, CHANNELS>, context: NeuronContext) -> NeuronResult
fn synapse(info: SynapseInfo, output: u32, context: SynapseContext) -> Signal

// optional: a model with it learns
fn learn(info: SynapseInfo, neuron: NeuronInfo, output: u32, context: SynapseContext) -> SynapseInfo`}</Pre>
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
              <>In a tick, for each synapse of a neuron whose output isn't 0.</>,
              <>The channel and the amount added to the receiving neuron's next inbox.</>,
            ],
            [
              <Code>learn</Code>,
              <>
                In every tick, for every synapse, also of a neuron whose output is 0. It is given
                the synapse's info, its own neuron's <i>new</i> info and that neuron's output.
              </>,
              <>The synapse's new 5 info bytes.</>,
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
                <Code>channel: u32</Code>, <Code>amount: i32</Code>.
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
          What a model can call (<Code>shaders/api.wesl</Code>)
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
              Only <Code>learn</Code> changes a synapse.
            </b>{' '}
            <Code>synapse</Code> reads a synapse's info and can't change it, and nothing changes
            where a synapse leads.
          </li>
        </ul>
        <H3>A model that learns</H3>
        <P>
          Give the model a function named <Code>learn</Code> and its synapses change with every
          tick. spikke finds the function in the source, so there is no option to set, and the
          source's hash already tells a learning model from another.
        </P>
        <Pre>{`// A synapse whose neuron fired gets one heavier, up to 255.
fn learn(info: SynapseInfo, neuron: NeuronInfo, output: u32, context: SynapseContext) -> SynapseInfo {
    var next = info;
    if (output != 0u) {
        setSynapseU8(&next, 0u, min(getSynapseU8(info, 0u) + 1u, 255u));
    }
    return next;
}`}</Pre>
        <ul>
          <li>
            <b>What it sees.</b> The synapse's own info, the info its neuron has after this tick's{' '}
            <Code>neuron</Code> call, the neuron's output, and the synapse's context (source,
            destination, index, seed, tick). It doesn't see the receiving neuron: that neuron may be
            in another chunk, another file or on another machine. A rule that needs something from
            the receiver has the receiver send it back as a signal.
          </li>
          <li>
            <b>Order within a tick.</b> <Code>synapse</Code> is asked first, with the old info; then{' '}
            <Code>learn</Code>'s result is written. So a tick's signals never depend on what the
            same tick learned, and every tier and every split gives the same bytes.
          </li>
          <li>
            <b>The version byte</b> of a synapse stays what it was: <Code>learn</Code> returns the
            info bytes only.
          </li>
          <li>
            <b>What it costs.</b> Without <Code>learn</Code> a tick only reads synapses: the host
            never copies them back and never writes them again. With it, every chunk's synapses come
            back from the GPU after the tick and are written to the file with the neurons: for a
            file with many synapses per neuron, most of a tick's reading and writing. A graph that
            is one chunk keeps them on the GPU until the run ends.
          </li>
          <li>
            <b>Replicas</b> vote on the synapses too, and a replica that takes a result from its
            group takes the synapses with it (<Ref to="replicas" />
            ).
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
          firing neuron sends each synapse's weight on channel 0. With a quarter leaking, the
          potential settles at four times the drive, so about a third of the neurons fire without
          being sent anything and keep the network active.
        </P>
        <Soft>
          <Code>rust/tests/models/ring.wesl</Code> is a model whose results can be worked out by
          hand (every neuron leads to the ones after it and sends in every tick), and{' '}
          <Code>still.wesl</Code> one where a neuron only counts its ticks. The tests use both.
        </Soft>
      </Section>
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
                Read and handed to the model: <Code>context.version</Code> in <Code>neuron</Code>,{' '}
                <Code>context.version</Code> (the synapse's) and <Code>context.neuronVersion</Code>{' '}
                (its neuron's) in <Code>synapse</Code> and <Code>learn</Code>. Never written, by a
                model that learns either.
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
import package::structs::{Neuron, NeuronContext, Synapse, SynapseContext};
import package::api::{getCoordinate, getSynapseI16, setSynapseI16};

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
