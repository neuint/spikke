import { Code, DataTable, Figure, H3, Note, P, Pre, Section, Summary } from '../../../components';
import { Link } from '../../../ds';
import { ByteSim } from './sims/ByteSim';
import { NetworkSim } from './sims/NetworkSim';
import { SizeCalc } from './sims/SizeCalc';

/** The text of the page; the interactive parts are in `sims/`. */
export function Content() {
  return (
    <>
      <Summary title="The proposal in six points">
        <ul>
          <li>
            <b>You write a model, spikke runs it.</b> A model is one WESL file with two functions:{' '}
            <Code>neuron()</Code>, called once per neuron per tick, and <Code>synapse()</Code>,
            called for each outgoing synapse of a neuron that produced an output. Thresholds,
            potentials, weights and learning exist only inside your functions.
          </li>
          <li>
            <b>The framework knows only bytes and signals.</b> A neuron is 16 info bytes, a synapse
            is a target position plus 5 info bytes; their meaning is yours. Between them travel{' '}
            <i>signals</i>: integers that the framework adds up in the target's <i>inbox</i>.
          </li>
          <li>
            <b>One restriction buys all the parallelism:</b> signals to the same neuron are combined
            by integer addition, so their order never matters. Outgoing synapses per neuron are
            fixed (EDGES); incoming are unlimited.
          </li>
          <li>
            <b>A tick has two phases.</b> The neuron phase calls <Code>neuron()</Code> for every
            neuron. The synapse phase calls <Code>synapse()</Code> only where there is an output,
            and delivers the signals.
          </li>
          <li>
            <b>Several instances = several owners of index ranges.</b> A signal for a neuron on
            another instance goes through an outbox and TCP. A barrier after every tick keeps all
            instances on the same tick. Your model doesn't know or care where a neuron lives.
          </li>
          <li>
            <b>Same result everywhere.</b> If your functions are deterministic, the network gives
            bit-identical results with any chunk size, tier, GPU or number of instances.
          </li>
        </ul>
      </Summary>
      <Note tone="highlight" title="What is built of this proposal">
        <P>
          Steps 1, 2, 3 and 5 of the build order (section 9) are in the repository and tested; the{' '}
          <Link href="../guide.html">guide</Link> describes them as they are. Where the code differs
          from this text:
        </P>
        <ul>
          <li>
            A tick is one entry point, <Code>tick</Code>, not <Code>neurons</Code> and then{' '}
            <Code>synapses</Code>: a neuron's function and its synapses run in the same invocation,
            and two inbox buffers (<Code>inbox</Code> read, <Code>nextInbox</Code> added to) are
            swapped by the host after every tick. Outputs aren't kept in a buffer of their own.
          </li>
          <li>
            The commands are <Code>spikke SPACE EDGES [OUT]</Code> and{' '}
            <Code>spikke PATH --ticks N</Code>, and the file format is version 5.
          </li>
          <li>
            Shards run together in one process (<Code>spikke A.bin B.bin …</Code>) or one process
            each. Between processes there is no protocol of its own over TCP: each shard is a
            replica of the replicas proposal, and batches travel over the encrypted link.
          </li>
          <li>
            Inputs (step 4) are a text file of <Code>TICK NODE CHANNEL AMOUNT</Code> lines added on
            the host through <Code>deliver</Code>, and a recording holds the node records after
            every tick, not the outputs.
          </li>
          <li>
            Not built: writable synapses and delays (step 6), the <Code>file</Code> tier for shards
            run together, inputs and recordings for replicas.
          </li>
        </ul>
      </Note>
      <Section id="s1" title="1. What is the framework, what is yours">
        <Figure>
          <svg
            viewBox="0 0 920 372"
            role="img"
            aria-label="Framework steps and the functions you provide">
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
              <marker
                id="ah-warm"
                viewBox="0 0 10 10"
                refX="9"
                refY="5"
                markerWidth="7"
                markerHeight="7"
                orient="auto-start-reverse">
                <path className="head-warm" d="M0 0L10 5L0 10z" />
              </marker>
            </defs>
            <text className="t-soft t-mid" x="165" y="20">
              framework
            </text>
            <text className="t-mid t-title" x="460" y="20">
              your model.wesl
            </text>
            <text className="t-soft t-mid" x="755" y="20">
              framework
            </text>
            <text className="t-title" x="20" y="50">
              Every tick · neuron phase
            </text>
            <rect className="box" x="20" y="60" width="290" height="62" rx="6" />
            <text x="34" y="85">
              reads the neuron's 16 info bytes,
            </text>
            <text x="34" y="105">
              takes its inbox and leaves it empty
            </text>
            <rect className="warm" x="370" y="60" width="180" height="62" rx="8" />
            <text className="t-mid t-title" x="460" y="87">
              neuron()
            </text>
            <text className="t-mid t-soft" x="460" y="106">
              new info bytes + output
            </text>
            <rect className="box" x="610" y="60" width="290" height="62" rx="6" />
            <text x="624" y="85">
              writes the info bytes back,
            </text>
            <text x="624" y="105">
              keeps the output for the synapse phase
            </text>
            <path className="wire" markerEnd="url(#ah)" d="M310 91H368" />
            <path className="wire" markerEnd="url(#ah)" d="M550 91H608" />
            <text className="t-title" x="20" y="158">
              Every tick · synapse phase
            </text>
            <rect className="box" x="20" y="168" width="290" height="62" rx="6" />
            <text x="34" y="193">
              for every neuron whose output isn't 0,
            </text>
            <text x="34" y="213">
              walks its EDGES outgoing synapses
            </text>
            <rect className="warm" x="370" y="168" width="180" height="62" rx="8" />
            <text className="t-mid t-title" x="460" y="195">
              synapse()
            </text>
            <text className="t-mid t-soft" x="460" y="214">
              a signal for the target
            </text>
            <rect className="box" x="610" y="168" width="290" height="62" rx="6" />
            <text x="624" y="193">
              adds the signal to the target's inbox,
            </text>
            <text x="624" y="213">
              on this GPU or on another instance
            </text>
            <path className="wire" markerEnd="url(#ah)" d="M310 199H368" />
            <path className="wire" markerEnd="url(#ah)" d="M550 199H608" />
            <text className="t-title" x="20" y="266">
              Once · creating the graph file
            </text>
            <rect className="box" x="20" y="276" width="290" height="62" rx="6" />
            <text x="34" y="301">
              visits every neuron and every synapse
            </text>
            <text x="34" y="321">
              of the space
            </text>
            <rect className="warm" x="345" y="276" width="230" height="62" rx="8" />
            <text className="t-mid t-title" x="460" y="303">
              initNeuron() · initSynapse()
            </text>
            <text className="t-mid t-soft" x="460" y="322">
              first bytes, where it leads
            </text>
            <rect className="box" x="610" y="276" width="290" height="62" rx="6" />
            <text x="624" y="301">
              writes the records to the graph file
            </text>
            <text x="624" y="321">
              (the file of each instance)
            </text>
            <path className="wire" markerEnd="url(#ah)" d="M310 307H343" />
            <path className="wire" markerEnd="url(#ah)" d="M575 307H608" />
            <text className="t-soft" x="20" y="362">
              Orange = your code. Everything else is the same for every model: files, chunks, tiers,
              GPU buffers, atomics, the network, the barrier.
            </text>
          </svg>
        </Figure>
        <DataTable
          head={['', <>The framework</>, <>Your model</>]}
          rows={[
            [
              <b>Data</b>,
              <>
                Record sizes and where each record is; the space and positions; the inbox and output
                of every neuron.
              </>,
              <>The meaning of the 16 neuron info bytes and the 5 synapse info bytes.</>,
            ],
            [
              <b>Behaviour</b>,
              <>
                When each function is called, for which neuron or synapse, and how signals reach
                their target.
              </>,
              <>
                What a neuron does with its inbox, when it produces an output, what a synapse sends.
              </>,
            ],
            [
              <b>Structure</b>,
              <>EDGES synapses per neuron, each with a target position.</>,
              <>
                Which positions they lead to, set in <Code>initSynapse()</Code>.
              </>,
            ],
            [
              <b>Scale</b>,
              <>Chunks, tiers, several GPUs and machines, checkpoints, Ctrl-C.</>,
              <>Nothing. The same model file runs on one GPU or on ten instances.</>,
            ],
          ]}
        />
      </Section>
      <Section id="s2" title="2. The model API">
        <P>
          A model is one WESL file. The framework's shader imports these names from it; a model that
          lacks one, or gives it another signature, fails to compile with the shader error shown as
          today.
        </P>
        <Pre>{`// model.wesl: everything a model defines

const CHANNELS: u32 = 1u;   // integers in every neuron's inbox

// Every tick, once per neuron.
fn neuron(info: NeuronInfo, inbox: array<i32, CHANNELS>, context: NeuronContext) -> NeuronResult

// Every tick, once per outgoing synapse of every neuron whose output isn't 0.
fn synapse(info: SynapseInfo, output: u32, context: SynapseContext) -> Signal

// Once per neuron and per synapse, when the graph file is created.
fn initNeuron(context: NeuronContext) -> NeuronInfo
fn initSynapse(context: SynapseContext) -> SynapseInit`}</Pre>
        <DataTable
          head={[<>Type</>, <>What it is</>]}
          rows={[
            [
              <Code>NeuronInfo</Code>,
              <>The neuron's 16 info bytes (exists today). The layout is yours.</>,
            ],
            [
              <Code>SynapseInfo</Code>,
              <>The synapse's 5 info bytes (exists today). The layout is yours.</>,
            ],
            [
              <Code>inbox</Code>,
              <>
                For each channel, the sum of all signals sent to this neuron in the previous tick,
                from any number of synapses, any instance, and external input.
              </>,
            ],
            [
              <Code>NeuronResult</Code>,
              <>
                <Code>info</Code>: the 16 bytes to store. <Code>output</Code>: a <Code>u32</Code>{' '}
                handed to this neuron's synapses in the same tick. 0 means "nothing to send": the
                synapses are not visited at all.
              </>,
            ],
            [
              <Code>Signal</Code>,
              <>
                <Code>channel</Code> and <Code>amount</Code> (an <Code>i32</Code>): added to that
                channel of the target's inbox. Amount 0 sends nothing.
              </>,
            ],
            [
              <Code>SynapseInit</Code>,
              <>
                <Code>to</Code>: the position the synapse leads to. <Code>info</Code>: its first 5
                info bytes.
              </>,
            ],
            [
              <>
                <Code>NeuronContext</Code>, <Code>SynapseContext</Code>
              </>,
              <>
                Read-only facts: the tick number, the neuron's position, the size of the space, and
                for a synapse its number 0…EDGES−1.
              </>,
            ],
            [
              <>Helpers</>,
              <>
                Reading and writing integers in info bytes (<Code>getNeuronI32(info, offset)</Code>,{' '}
                <Code>setNeuronI32(&amp;info, offset, value)</Code>,{' '}
                <Code>getSynapseI16(info, offset)</Code>, …), <Code>positionAfter</Code>, and a
                repeatable <Code>random(context, salt)</Code>.
              </>,
            ],
          ]}
        />
        <H3>Example model A: integrate and fire</H3>
        <Pre>{`const CHANNELS: u32 = 1u;

fn neuron(info: NeuronInfo, inbox: array<i32, CHANNELS>, context: NeuronContext) -> NeuronResult {
    var next = info;
    var potential = getNeuronI32(info, 0u);
    potential = potential - potential / 4 + inbox[0];
    let fires = potential >= getNeuronI32(info, 4u);     // this model keeps a threshold in the record
    if (fires) { potential = 0; }
    setNeuronI32(&next, 0u, potential);
    return NeuronResult(next, u32(fires));
}

fn synapse(info: SynapseInfo, output: u32, context: SynapseContext) -> Signal {
    return Signal(0u, getSynapseI16(info, 0u));          // send the weight
}`}</Pre>
        <H3>Example model B: no spikes at all, graded activity</H3>
        <Pre>{`const CHANNELS: u32 = 1u;

fn neuron(info: NeuronInfo, inbox: array<i32, CHANNELS>, context: NeuronContext) -> NeuronResult {
    var next = info;
    let activity = u32(clamp(inbox[0], 0, 255));
    next[0] = activity;
    return NeuronResult(next, activity);                 // the output is a level, not a spike
}

fn synapse(info: SynapseInfo, output: u32, context: SynapseContext) -> Signal {
    return Signal(0u, i32(output) * getSynapseI16(info, 0u) / 256);
}`}</Pre>
        <P>
          Both run on the same framework, files, tiers and instances. Both animations further down
          use model A; nothing in the architecture depends on it.
        </P>
        <H3>The rules of the API</H3>
        <DataTable
          head={[<>Rule</>, <>Why</>]}
          rows={[
            [
              <>
                <Code>neuron()</Code> sees only its own info bytes, its inbox and the context.
              </>,
              <>
                No neuron reads another neuron's record, so chunks and instances are independent.
                Everything a neuron needs from others must arrive as signals.
              </>,
            ],
            [
              <>
                <Code>synapse()</Code> sees its own info bytes, its source's output and the context,
                not its target.
              </>,
              <>The target may be in a chunk that is on disk, or on another machine.</>,
            ],
            [
              <>Signals to one neuron are added per channel, as integers.</>,
              <>
                Addition gives the same sum in any order, on any number of GPUs. This is the one
                restriction that makes unlimited incoming synapses and distribution possible. If one
                sum is not enough (for example excitation and inhibition kept apart), use more
                channels.
              </>,
            ],
            [
              <>
                A signal sent in tick <i>t</i> is in the inbox in tick <i>t + 1</i>.
              </>,
              <>All neurons of a tick can then be computed at the same time, in any order.</>,
            ],
            [
              <>
                Inside a function, anything WGSL allows: floats, loops, your own helper functions
                and constants.
              </>,
              <>
                Only what crosses between neurons has to be an integer. Note that float maths can
                differ between GPU vendors; integer maths cannot.
              </>,
            ],
          ]}
        />
        <H3>How a model is used</H3>
        <Pre>{`spikke new 1024x1024x256 40 net.bin --model my_model.wesl   # create: runs initNeuron / initSynapse
spikke run net.bin --ticks 1000 --model my_model.wesl        # simulate
spikke run net.bin --ticks 1000 --model my_model.wesl --input signals.bin --record 0-63x0-63x255 out.bin`}</Pre>
        <ul>
          <li>
            <b>The model is compiled when spikke starts</b>, with the <Code>wesl</Code> crate that{' '}
            <Code>build.rs</Code> already uses, so changing a model needs no rebuild of spikke.
          </li>
          <li>
            <b>External input</b> is a list of signals (tick, target position, channel, amount) that
            the host adds to inboxes, exactly like signals from another instance. <b>Recording</b>{' '}
            writes the outputs of a region of the space every tick. Neither knows what the numbers
            mean.
          </li>
          <li>
            <b>The file remembers</b> CHANNELS and a hash of the model, so a file is not continued
            with a different model by accident, and all instances of one run are checked to use the
            same model.
          </li>
        </ul>
      </Section>
      <Section id="s3" title="3. See it run: the network">
        <P>
          A toy network running example model A in your browser: 48 neurons in a 12 × 4 space, 3
          outgoing synapses each, split over 3 instances. Inputs enter on the left, synapses lead
          mostly to the right, and the right column is the output. The middle instance is
          deliberately slower, to show the barrier.
        </P>
        <NetworkSim />
        <DataTable
          head={[<>What you see</>, <>What it is</>]}
          rows={[
            [
              <>Small orange box with a number</>,
              <>
                <b>Framework.</b> The neuron's inbox: the sum of the signals that arrived for the
                next tick.
              </>,
            ],
            [
              <>
                <b>neuron()</b> phase
              </>,
              <>
                <b>Framework</b> empties every inbox into a call of your <Code>neuron()</Code>.{' '}
                <b>Model A</b> shows its potential as the green fill and returns output 1 when it
                fires (orange).
              </>,
            ],
            [
              <>
                <b>synapse()</b> phase
              </>,
              <>
                <b>Framework</b> calls your <Code>synapse()</Code> for each synapse of an orange
                neuron and moves the returned signal (a dot) to the target's inbox. Several dots may
                land on one box. Dots for a neuron in another instance (dashed lines) drop into the
                outbox.
              </>,
            ],
            [
              <b>send</b>,
              <>
                <b>Framework.</b> The outbox travels over TCP to the inbox tray of the owning
                instance and is added to the neurons' inboxes there.
              </>,
            ],
            [
              <>
                <b>wait</b>, violet frame
              </>,
              <>
                <b>Framework.</b> A finished instance waits at the barrier until every instance has
                sent and delivered everything.
              </>,
            ],
            [
              <>Violet dots</>,
              <>
                <b>Model A.</b> Signals with a negative amount (about a quarter of the weights
                here).
              </>,
            ],
            [
              <>Dots entering from the left</>,
              <>
                <b>Framework.</b> External input: signals the host adds to the inboxes of the first
                column.
              </>,
            ],
            [<>Chart below</>, <>Which neuron had an output in which tick, by instance.</>],
          ]}
        />
      </Section>
      <Section id="s4" title="4. See it run: one neuron as bytes, on the CPU and the GPU">
        <P>
          The same tick, zoomed in to one neuron. The example is the smallest that still shows
          everything: a 4 × 4 space, 3 synapses per neuron, and this instance owns neurons 0 to 7 as
          one chunk. Follow neuron 5, at position (1, 1). The record sizes, byte offsets and word
          arithmetic are the framework's. The values inside the info bytes belong to example model
          A.
        </P>
        <ByteSim />
      </Section>
      <Section id="s5" title="5. One tick in two phases">
        <P>This is the framework's loop around your two functions:</P>
        <Pre>{`// Neuron phase: for every neuron n of the chunk
inbox = take(inbox[n])                             // read all channels, leave 0
result = neuron(info[n], inbox, context)           // your code
info[n] = result.info
output[n] = result.output

// Synapse phase: for every neuron n with output[n] != 0, for each of its EDGES synapses s
signal = synapse(info[s], output[n], context)      // your code
if signal.amount != 0:
    if s.to is in this instance:  atomicAdd(inbox[s.to][signal.channel], signal.amount)
    else:                         append (s.to, signal) to the outbox`}</Pre>
        <Figure
          caption={
            <>
              Splitting the tick means the two big sections never have to be on the GPU together:
              neurons (17 bytes each) in the neuron phase, synapses (16 × EDGES bytes each) in the
              synapse phase.
            </>
          }>
          <svg viewBox="0 0 920 410" role="img" aria-label="Buffers of the two phases">
            <text className="t-title" x="20" y="24">
              Neuron phase: every neuron, no synapses on the GPU
            </text>
            <rect className="box" x="20" y="44" width="260" height="56" rx="6" />
            <text className="t-title" x="36" y="68">
              neurons of the chunk
            </text>
            <text className="t-soft" x="36" y="87">
              17 bytes each · read and write
            </text>
            <rect className="warm" x="20" y="110" width="260" height="56" rx="6" />
            <text className="t-title" x="36" y="134">
              inboxes of the chunk
            </text>
            <text className="t-soft" x="36" y="153">
              4 bytes per channel · taken, then 0
            </text>
            <rect className="acc" x="370" y="58" width="190" height="90" rx="8" />
            <text className="t-mid t-title" x="465" y="100">
              neuron()
            </text>
            <text className="t-mid t-soft" x="465" y="120">
              your code
            </text>
            <rect className="vio" x="650" y="75" width="250" height="56" rx="6" />
            <text className="t-title" x="666" y="99">
              outputs of the chunk
            </text>
            <text className="t-soft" x="666" y="118">
              4 bytes per neuron · 0 = nothing to send
            </text>
            <path className="wire" markerStart="url(#ah)" markerEnd="url(#ah)" d="M282 74L368 92" />
            <path
              className="wire"
              markerStart="url(#ah)"
              markerEnd="url(#ah)"
              d="M282 138L368 116"
            />
            <path className="wire" markerEnd="url(#ah)" d="M560 103L648 103" />
            <path className="wire dash" d="M20 190L900 190" />
            <text className="t-title" x="20" y="222">
              Synapse phase: only neurons with an output, no neuron records on the GPU
            </text>
            <rect className="vio" x="20" y="242" width="260" height="56" rx="6" />
            <text className="t-title" x="36" y="266">
              outputs of the chunk
            </text>
            <text className="t-soft" x="36" y="285">
              read · all 0 → chunk skipped
            </text>
            <rect className="box" x="20" y="308" width="260" height="56" rx="6" />
            <text className="t-title" x="36" y="332">
              outgoing synapses of the chunk
            </text>
            <text className="t-soft" x="36" y="351">
              16 bytes each · read-only
            </text>
            <rect className="acc" x="370" y="258" width="190" height="90" rx="8" />
            <text className="t-mid t-title" x="465" y="300">
              synapse()
            </text>
            <text className="t-mid t-soft" x="465" y="320">
              your code
            </text>
            <rect className="warm" x="650" y="242" width="250" height="56" rx="6" />
            <text className="t-title" x="666" y="266">
              inboxes, whole instance
            </text>
            <text className="t-soft" x="666" y="285">
              atomicAdd at any target · stay on GPU
            </text>
            <rect className="box" x="650" y="308" width="250" height="56" rx="6" />
            <text className="t-title" x="666" y="332">
              outbox
            </text>
            <text className="t-soft" x="666" y="351">
              signals for targets on other instances
            </text>
            <path className="wire" markerEnd="url(#ah)" d="M282 272L368 292" />
            <path className="wire" markerEnd="url(#ah)" d="M282 336L368 314" />
            <path className="wire" markerEnd="url(#ah)" d="M560 292L648 272" />
            <path className="wire" markerEnd="url(#ah)" d="M560 314L648 336" />
            <text className="t-soft" x="20" y="396">
              Every neuron() of a tick finishes before the first synapse() starts, so one set of
              inboxes is enough.
            </text>
          </svg>
        </Figure>
        <H3>Why your functions can't cause a race</H3>
        <DataTable
          head={[<>Data</>, <>Who writes it</>, <>Why it is safe</>]}
          rows={[
            [
              <>Neuron records</>,
              <>
                The framework, with what <Code>neuron()</Code> returned
              </>,
              <>
                An invocation owns 4 whole neurons (17 whole words), as today. Your function never
                touches a buffer; it gets values and returns values.
              </>,
            ],
            [<>Synapse records</>, <>Nobody after creation</>, <>Read-only in both phases.</>],
            [
              <>Inboxes</>,
              <>Neuron phase: own. Synapse phase: any.</>,
              <>
                <Code>array&lt;atomic&lt;i32&gt;&gt;</Code>, whole words. The phases never overlap
                in time.
              </>,
            ],
            [<>Outputs</>, <>Neuron phase, own word</>, <>One whole word per neuron.</>],
            [
              <>Outbox</>,
              <>Synapse phase</>,
              <>
                A slot is reserved with <Code>atomicAdd</Code> on a counter. The host knows how many
                neurons have an output, so it sizes the outbox to that × EDGES and it cannot
                overflow.
              </>,
            ],
          ]}
        />
        <H3>What changes in the code</H3>
        <ul>
          <li>
            <b>New shader modules.</b> <Code>api.wesl</Code>: the types and helpers a model uses.{' '}
            <Code>model.wesl</Code>: the built-in example model, replaced by <Code>--model</Code>.{' '}
            <Code>graph.wesl</Code> becomes the framework's entry points <Code>neurons</Code>,{' '}
            <Code>synapses</Code>, <Code>deliver</Code> and <Code>create</Code>, which call the
            model. <Code>navigate.wesl</Code> and <Code>bindings.wesl</Code> stay.
          </li>
          <li>
            <b>
              Shader compilation moves from <Code>build.rs</Code> to start-up
            </b>{' '}
            when a model file is given; the built-in model is still embedded at build time.
          </li>
          <li>
            <b>Inboxes and outputs live on the GPU for the whole run</b>, for the instance's whole
            range: 4 bytes per channel plus 4 bytes per neuron. <Code>plan.rs</Code> takes them out
            of the GPU budget first, then plans two chunk sizes: a large one for the neuron phase, a
            smaller one for the synapse phase (synapses + outbox). If they don't fit in one binding
            each (about 1 billion neurons at 4 GiB), the run is refused with advice to split into
            more instances.
          </li>
          <li>
            <b>File format v3:</b> a third section with the inboxes; in the header a tick counter,
            CHANNELS and the model hash. Between ticks the state of the network is neurons +
            synapses + inboxes; outputs are temporary.
          </li>
          <li>
            <b>In-place writes stay safe.</b> No phase reads another chunk's records. The
            status-flag order is unchanged.
          </li>
          <li>
            <b>Tests.</b> The framework is tested with tiny test models whose result is known in
            closed form (for example "every neuron sends 1 to each target": the inbox must equal the
            number of incoming synapses), and with the rule that K instances must produce the same
            bytes as one. A model's own correctness is the model author's.
          </li>
        </ul>
      </Section>
      <Section id="s6" title="6. Where the time goes">
        <P>
          Today one run is one pass over the file. A simulation runs thousands of ticks, so the loop
          over ticks moves <i>inside</i> the tier and the file is touched only where it must be.
        </P>
        <DataTable
          head={[
            <>Tier</>,
            <>Neuron phase, per tick</>,
            <>Synapse phase, per tick</>,
            <>File written</>,
          ]}
          rows={[
            [
              <Code>gpu</Code>,
              <>One dispatch; records stay on the GPU.</>,
              <>One dispatch.</>,
              <>At checkpoints and at the end</>,
            ],
            [
              <Code>ram</Code>,
              <>Neuron chunks uploaded and read back.</>,
              <>
                Synapse chunks with at least one output uploaded. Nothing read back but the outbox.
              </>,
              <>At checkpoints and at the end</>,
            ],
            [
              <Code>file</Code>,
              <span className="cost">Neuron section read and written.</span>,
              <span className="cost">
                Synapse chunks with at least one output read. Nothing written.
              </span>,
              <>Neurons every tick; synapses never</>,
            ],
          ]}
        />
        <ul>
          <li>
            <b>The sections can sit in different tiers.</b> Neurons are 17 bytes each, synapses 16 ×
            EDGES. With 40 synapses the neuron section is under 3% of the file, so it will often fit
            in RAM or on the GPU while the synapses stay on disk.
          </li>
          <li>
            <b>Work follows activity, and the model controls it.</b> Returning output 0 is how a
            model says "skip my synapses". A model whose neurons are mostly silent is cheap; a model
            where every neuron has an output every tick (like example B) visits every synapse every
            tick.
          </li>
          <li>
            <b>Splitting into instances moves each part into a faster tier.</b> A network that needs
            the <Code>file</Code> tier on one machine may fit <Code>ram</Code> or <Code>gpu</Code>{' '}
            on each of four.
          </li>
        </ul>
      </Section>
      <Section id="s7" title="7. Several instances, one network">
        <P>
          Each instance gets an ID, <Code>k</Code> of <Code>K</Code>, and owns one contiguous range
          of neuron indices. Because the index is mixed radix with dimension 0 least significant, a
          contiguous range is a <b>slab along the highest dimension</b>. An instance stores its
          neurons, their outgoing synapses and their inboxes in its own file. It never sees another
          instance's records, and the model never sees instances at all.
        </P>
        <Figure
          caption={
            <>
              Two GPUs in one machine are simply two instances on localhost with different{' '}
              <Code>--adapter</Code> values: one mechanism for both cases.
            </>
          }>
          <svg
            viewBox="0 0 920 400"
            role="img"
            aria-label="Three instances own three slabs and exchange signals">
            <text className="t-soft" x="20" y="22">
              The space by neuron index (slabs along the highest dimension)
            </text>
            <rect className="acc" x="20" y="34" width="290" height="40" />
            <text className="t-mid" x="165" y="59">
              neurons 0 … N/3
            </text>
            <rect className="vio" x="315" y="34" width="290" height="40" />
            <text className="t-mid" x="460" y="59">
              N/3 … 2N/3
            </text>
            <rect className="warm" x="610" y="34" width="290" height="40" />
            <text className="t-mid" x="755" y="59">
              2N/3 … N
            </text>
            <path className="wire dash" d="M165 74L165 118" />
            <path className="wire dash" d="M460 74L460 118" />
            <path className="wire dash" d="M755 74L755 118" />
            <rect className="acc" x="20" y="120" width="290" height="150" rx="8" />
            <text className="t-title" x="36" y="146">
              instance 0 of 3
            </text>
            <text x="36" y="170">
              GPU on machine A
            </text>
            <text x="36" y="192">
              file: net.0of3.bin
            </text>
            <text className="t-soft" x="36" y="218">
              its neurons + their outgoing synapses
            </text>
            <text className="t-soft" x="36" y="238">
              inboxes of its own neurons · the same model
            </text>
            <rect className="vio" x="315" y="120" width="290" height="150" rx="8" />
            <text className="t-title" x="331" y="146">
              instance 1 of 3
            </text>
            <text x="331" y="170">
              GPU on machine B
            </text>
            <text x="331" y="192">
              file: net.1of3.bin
            </text>
            <text className="t-soft" x="331" y="218">
              its neurons + their outgoing synapses
            </text>
            <text className="t-soft" x="331" y="238">
              inboxes of its own neurons · the same model
            </text>
            <rect className="warm" x="610" y="120" width="290" height="150" rx="8" />
            <text className="t-title" x="626" y="146">
              instance 2 of 3
            </text>
            <text x="626" y="170">
              second GPU on machine B
            </text>
            <text x="626" y="192">
              file: net.2of3.bin
            </text>
            <text className="t-soft" x="626" y="218">
              its neurons + their outgoing synapses
            </text>
            <text className="t-soft" x="626" y="238">
              inboxes of its own neurons · the same model
            </text>
            <path
              className="wire"
              markerStart="url(#ah)"
              markerEnd="url(#ah)"
              d="M165 272L165 326"
            />
            <path
              className="wire"
              markerStart="url(#ah)"
              markerEnd="url(#ah)"
              d="M460 272L460 326"
            />
            <path
              className="wire"
              markerStart="url(#ah)"
              markerEnd="url(#ah)"
              d="M755 272L755 326"
            />
            <path d="M60 330L860 330" style={{ stroke: 'var(--ink)', strokeWidth: '4' }} />
            <text className="t-mid t-title" x="460" y="356">
              signal exchange over TCP
            </text>
            <text className="t-mid t-soft" x="460" y="376">
              only signals whose target lives on another instance: (target position, channel,
              amount), 16 bytes each
            </text>
          </svg>
        </Figure>
        <H3>Outbox and inbox</H3>
        <ul>
          <li>
            <b>Sending.</b> After each synapse-phase chunk the host reads the outbox back, sorts the
            signals by owning instance (a range comparison on the position) and streams them to
            those instances while the next chunk runs.
          </li>
          <li>
            <b>Receiving.</b> Signals arriving from other instances are uploaded in batches and the
            framework's <Code>deliver</Code> entry point adds each one to its inbox with{' '}
            <Code>atomicAdd</Code>. They are held back until the receiver has finished its own
            neuron phase of that tick, so they count for the next tick.
          </li>
          <li>
            <b>Traffic depends on the model.</b> Per tick an instance sends at most (neurons with an
            output) × EDGES × (share of its synapses that leave the slab) signals. Where synapses
            lead is decided in <Code>initSynapse()</Code>: mostly nearby positions means only the
            slab borders produce traffic; anywhere in the space means most signals cross and the
            network link becomes the limit. The calculator below shows both.
          </li>
        </ul>
        <H3>Staying in sync: a barrier after every tick</H3>
        <P>
          An instance may start the neuron phase of tick <i>t + 1</i> only when every signal of tick{' '}
          <i>t</i> addressed to it has been delivered. So after its synapse phase, each instance
          tells the others "I have sent everything for tick <i>t</i>" and waits for the same from
          all of them. A slow instance makes the others wait; it can never make them wrong.
        </P>
        <Figure
          caption={
            <>
              At a barrier every instance has all input for the next tick and the same tick number.
              That is the only moment at which a checkpoint or a stop is allowed.
            </>
          }>
          <svg
            viewBox="0 0 920 260"
            role="img"
            aria-label="Timeline of two ticks on three instances">
            <text x="20" y="80">
              instance 0
            </text>
            <text x="20" y="130">
              instance 1
            </text>
            <text x="20" y="180">
              instance 2
            </text>
            <text className="t-mid t-soft" x="305" y="42">
              tick t
            </text>
            <text className="t-mid t-soft" x="700" y="42">
              tick t + 1
            </text>
            <g>
              <rect className="acc" x="115" y="62" width="80" height="28" rx="4" />
              <rect className="warm" x="195" y="62" width="170" height="28" rx="4" />
              <rect className="wait" x="365" y="62" width="130" height="28" rx="4" />
              <rect className="acc" x="115" y="112" width="110" height="28" rx="4" />
              <rect className="warm" x="225" y="112" width="260" height="28" rx="4" />
              <rect className="wait" x="485" y="112" width="10" height="28" rx="4" />
              <rect className="acc" x="115" y="162" width="90" height="28" rx="4" />
              <rect className="warm" x="205" y="162" width="200" height="28" rx="4" />
              <rect className="wait" x="405" y="162" width="90" height="28" rx="4" />
            </g>
            <g transform="translate(395 0)">
              <rect className="acc" x="115" y="62" width="80" height="28" rx="4" />
              <rect className="warm" x="195" y="62" width="190" height="28" rx="4" />
              <rect className="wait" x="385" y="62" width="110" height="28" rx="4" />
              <rect className="acc" x="115" y="112" width="110" height="28" rx="4" />
              <rect className="warm" x="225" y="112" width="250" height="28" rx="4" />
              <rect className="wait" x="475" y="112" width="20" height="28" rx="4" />
              <rect className="acc" x="115" y="162" width="90" height="28" rx="4" />
              <rect className="warm" x="205" y="162" width="180" height="28" rx="4" />
              <rect className="wait" x="385" y="162" width="110" height="28" rx="4" />
            </g>
            <path className="barrier" d="M502 50L502 200" />
            <path className="barrier" d="M897 50L897 200" />
            <text className="t-mid t-vio" x="502" y="22">
              barrier
            </text>
            <text className="t-mid t-vio" x="880" y="22">
              barrier
            </text>
            <rect className="acc" x="115" y="222" width="22" height="16" rx="3" />
            <text x="144" y="235">
              neuron phase
            </text>
            <rect className="warm" x="270" y="222" width="22" height="16" rx="3" />
            <text x="299" y="235">
              synapse phase, send and deliver
            </text>
            <rect className="wait" x="540" y="222" width="22" height="16" rx="3" />
            <text x="569" y="235">
              wait for the others
            </text>
          </svg>
        </Figure>
        <H3>Protocol sketch</H3>
        <DataTable
          head={[<>Message</>, <>Carries</>, <>Purpose</>]}
          rows={[
            [
              <Code>HELLO</Code>,
              <>
                graph ID, dimensions, EDGES, CHANNELS, model hash, <Code>k</Code> of <Code>K</Code>,
                own range, tick number
              </>,
              <>
                Refuse to start if the shards don't belong together, run different models, or
                stopped at different ticks.
              </>,
            ],
            [
              <Code>SIGNALS</Code>,
              <>tick number, a batch of (target position, channel, amount)</>,
              <>The whole data exchange. Many per tick, sent as chunks finish.</>,
            ],
            [
              <Code>TICK_DONE</Code>,
              <>tick number, total signals sent to this peer</>,
              <>The barrier. The count lets the receiver check nothing was lost.</>,
            ],
            [
              <Code>STOP</Code>,
              <>tick number to stop at</>,
              <>
                Ctrl-C on one instance stops all of them at the same barrier, so the files stay
                consistent.
              </>,
            ],
            [
              <Code>ABORT</Code>,
              <>reason</>,
              <>An instance failed; the others stop and report instead of waiting forever.</>,
            ],
          ]}
        />
        <ul>
          <li>
            <b>Topology:</b> for a few instances, a full mesh of TCP connections from a static peer
            list. Instance <i>k</i> connects to every instance with a lower ID. No separate
            coordinator process.
          </li>
          <li>
            <b>CLI sketch:</b>{' '}
            <Code>
              spikke run net.1of3.bin --ticks 1000 --model m.wesl --listen :7001 --peers
              hostA:7000,hostB:7002
            </Code>
            . The ID and range come from the shard file's header, so they cannot be mistyped.
          </li>
          <li>
            <b>Unequal machines:</b> ranges don't have to be equal. A slab's size can follow the
            instance's capacity.
          </li>
          <li>
            <b>Crash of one instance:</b> first version stops everything and resumes from the last
            checkpoint all shards share. No automatic recovery.
          </li>
        </ul>
      </Section>
      <Section id="s8" title="8. Size calculator">
        <SizeCalc />
      </Section>
      <Section id="s9" title="9. Build order">
        <ol className="steps">
          <li>
            <b>
              The API and one instance in the <Code>gpu</Code> tier
            </b>
            <span>
              <Code>api.wesl</Code>, the built-in example model, the entry points{' '}
              <Code>create</Code>, <Code>neurons</Code> and <Code>synapses</Code>, format v3,{' '}
              <Code>spikke new</Code> / <Code>spikke run --ticks</Code>, and the closed-form test
              models.
            </span>
          </li>
          <li>
            <b>Models from a file</b>
            <span>
              <Code>--model</Code>: compile at start-up, shader errors pointing into the user's
              file, the model hash in the header.
            </span>
          </li>
          <li>
            <b>
              <Code>ram</Code> and <Code>file</Code> tiers
            </b>
            <span>
              Two chunk plans, inboxes and outputs resident on the GPU, skipping synapse chunks
              without outputs, neurons and synapses in different tiers.
            </span>
          </li>
          <li>
            <b>Inputs and recording</b>
            <span>
              The <Code>deliver</Code> entry point fed from an input file; recording the outputs of
              a region.
            </span>
          </li>
          <li>
            <b>Shards and the exchange</b>
            <span>
              Shard files, the outbox, the protocol and the barrier. Test: K instances on localhost
              produce byte-identical results to one instance.
            </span>
          </li>
          <li>
            <b>Later, when a model needs it</b>
            <span>
              See the open API questions below: writable synapses, signal delays, other ways to
              combine signals. Also reader and writer threads for the <Code>file</Code> tier.
            </span>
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
                Should <Code>synapse()</Code> be able to <b>change its own info bytes</b>{' '}
                (learning)? If so, what does it need to know about the target?
              </>,
              <>
                Synapses become writable (more I/O per tick). A source-owned synapse can't see its
                target, so learning rules that need the target's activity would need a second kind
                of signal going backwards.
              </>,
            ],
            [
              <>2</>,
              <>
                Is <b>adding integers</b> enough to combine signals, or do your models need
                something else per channel (maximum, bitwise OR)?
              </>,
              <>
                These three are also order-independent and exist as GPU atomics, so they can be
                offered per channel. Anything order-dependent cannot.
              </>,
            ],
            [
              <>3</>,
              <>
                Should a signal be able to arrive <b>later than the next tick</b> (a delay chosen by{' '}
                <Code>synapse()</Code>)?
              </>,
              <>One inbox per neuron or a ring of D inboxes; memory on the GPU grows D times.</>,
            ],
            [
              <>4</>,
              <>
                Is a model written in <b>WESL/WGSL</b> acceptable as the user-facing language?
              </>,
              <>
                It is what runs on the GPU, so it needs no translation layer. A Rust or config-based
                front end would be a separate, larger project.
              </>,
            ],
            [
              <>5</>,
              <>
                Are 16 neuron info bytes and 5 synapse info bytes <b>enough for every model</b>, or
                should the sizes be set per model?
              </>,
              <>
                Fixed sizes keep the file format and all offsets simple. Per-model sizes make the
                format and the word-ownership rule (4 neurons = 17 words) depend on the model.
              </>,
            ],
            [
              <>6</>,
              <>
                Where do <b>inputs</b> come from (a prepared file, or live data while it runs), and
                where do the instances run (one machine, a LAN, further apart)?
              </>,
              <>The shape of step 4, and whether plain TCP after every tick is enough.</>,
            ],
          ]}
        />
      </Section>
    </>
  );
}
