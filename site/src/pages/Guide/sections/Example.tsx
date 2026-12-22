import {
  Code,
  DataTable,
  H3,
  Highlight,
  Note,
  P,
  Pre,
  Section,
  Signature,
  Soft,
  withCode,
} from '../../../components';
import { Link } from '../../../ds';
import { NeuronLab } from '../labs/NeuronLab';
import {
  CHANNELS,
  IMPORTS,
  INIT_NEURON,
  INIT_SYNAPSE,
  NEURON,
  type Step,
  SYNAPSE,
  THRESHOLD,
} from './example/steps';
import { MODEL } from './functions/model';
import { title } from './nav';
import { Ref } from './Ref';

const SOURCE = 'https://github.com/neuint/spikke/blob/main/rust/shaders/model.wesl';

/** The lines a step adds, then each of them with what it does and why it is there. */
function Lines({ step }: { step: Step }) {
  return (
    <>
      <Pre lang="wesl">{step.code}</Pre>
      <div className="lines">
        <DataTable
          head={[<>The line</>, <>What it does</>, <>Why</>]}
          rows={step.lines.map((line, index) => [
            step.declares && index === 0 ? (
              <Signature of={MODEL[step.declares]} />
            ) : (
              <code className="line">
                <Highlight code={line.show ?? line.code} lang="wesl" />
              </code>
            ),
            withCode(line.does),
            withCode(line.why),
          ])}
        />
      </div>
    </>
  );
}

/** The section that writes the built-in model from an empty file. */
export function Example() {
  return (
    <Section id="example" title={title('example')} tags={['model']}>
      <P>
        This section writes a model from an empty file to one that runs. The model is the one spikke
        has built in, <Code>shaders/model.wesl</Code>: <b>leaky integrate-and-fire</b> neurons wired
        at random. Every step shows the lines it adds, and for each line what it does and why it is
        there. What the lines are written with (the functions, the types, the helpers) is in{' '}
        <Ref to="model" />; in a function's declaration below, click a parameter to read what it is.
        A smaller model, whole and with the commands that run it, is in the <Ref to="quick" named />
        .
      </P>
      <H3>Step 1 · Say what a neuron and a synapse do</H3>
      <P>
        Before any code, the model in words. Everything after this step only writes these five
        sentences down:
      </P>
      <ul>
        <li>
          A neuron collects what it is sent in one number, its <b>potential</b>.
        </li>
        <li>
          In every tick a part of the potential <b>leaks</b> away, so what arrived long ago counts
          for less than what arrived now.
        </li>
        <li>
          At its <b>threshold</b> the neuron <b>fires</b>: it tells its synapses, and its potential
          starts again from 0.
        </li>
        <li>
          A synapse has a <b>weight</b>. When its neuron fires, it sends the weight to the neuron it
          leads to: a positive weight pushes that neuron towards firing, a negative one holds it
          back.
        </li>
        <li>
          A neuron has a <b>drive</b>: what it gains in every tick by itself, so that the network
          does something without being fed.
        </li>
      </ul>
      <P>
        Why this model: it is about the smallest one in which neurons act on each other over time,
        and all of it is adding, subtracting and dividing whole numbers, which every GPU does the
        same way. That matters more than it seems: a model must give the same bytes on every machine
        (<Ref to="tick" />
        ).
      </P>
      <H3>Step 2 · Choose what the records hold</H3>
      <P>
        A model keeps nothing between two ticks but the records: 16 info bytes for a neuron and 5
        for a synapse (<Ref to="records" />
        ). So the first decision is which of those bytes hold what. spikke gives them no meaning; it
        only stores them.
      </P>
      <DataTable
        head={[<>Bytes</>, <>Hold</>, <>Set when created</>, <>Why there</>]}
        rows={[
          [
            <>Neuron info 0..4</>,
            <>
              The potential, an <Code>i32</Code>.
            </>,
            <>A random 0 to 63.</>,
            <>
              It changes in every tick, so it must be in the record. Signed and 32 bits wide,
              because the inbox it is added to is an <Code>i32</Code> and inhibition can take it
              below 0.
            </>,
          ],
          [
            <>Neuron info 4..8</>,
            <>The threshold.</>,
            <>64.</>,
            <>
              The same for every neuron, and still in the record: <Code>neuron</Code> reads it from
              there, so a set-up file (<Ref to="setup" />) can give some neurons another one.
            </>,
          ],
          [
            <>Neuron info 8..12</>,
            <>The drive.</>,
            <>A random 0 to 23.</>,
            <>It differs from neuron to neuron and never changes after the file is created.</>,
          ],
          [
            <>Neuron info 12..16</>,
            <>Nothing.</>,
            <>0.</>,
            <>Unused bytes cost no work, and the model has room to grow.</>,
          ],
          [
            <>Synapse info 0..2</>,
            <>
              The weight, an <Code>i16</Code>.
            </>,
            <>A random −8 to 23.</>,
            <>
              A synapse has only 5 info bytes. A weight this small fits in two, signed so that it
              can inhibit.
            </>,
          ],
          [<>Synapse info 2..5</>, <>Nothing.</>, <>0.</>, <>Room for a model that learns.</>],
          [
            <>Synapse "to"</>,
            <>The neuron it leads to.</>,
            <>Anywhere in the space, at random.</>,
            <>
              Not info: spikke keeps it in the synapse record itself, and the model only chooses it.
            </>,
          ],
        ]}
      />
      <Soft>
        Write the layout down as a comment at the top of the file, as <Code>model.wesl</Code> does:
        the four functions below must agree on it, and nothing checks that they do.
      </Soft>
      <H3>Step 3 · Import the types and the helpers</H3>
      <P>
        A model is one WESL file: WGSL, the shader language of WebGPU, plus <Code>import</Code>. The
        file starts by naming what it uses of spikke's own modules.
      </P>
      <Lines step={IMPORTS} />
      <H3>Step 4 · Say how many channels a neuron listens on</H3>
      <P>
        Every model declares <Code>CHANNELS</Code>: how many separate sums a neuron's inbox holds (
        <Ref to="tick" />
        ).
      </P>
      <Lines step={CHANNELS} />
      <H3>Step 5 · Name the threshold</H3>
      <P>A constant of the model's own, used once, in the next step.</P>
      <Lines step={THRESHOLD} />
      <H3>
        Step 6 · <Code>initNeuron</Code>: what a new neuron holds
      </H3>
      <P>
        The first of the four functions every model has. It runs once for every neuron when the file
        is created, on the GPU, and returns the neuron's 16 info bytes: here it fills in the layout
        of step 2.
      </P>
      <Lines step={INIT_NEURON} />
      <H3>
        Step 7 · <Code>initSynapse</Code>: where a new synapse leads
      </H3>
      <P>
        It runs once for every synapse of every neuron, also when the file is created, and decides
        the two things a synapse is: the neuron it leads to and its 5 info bytes.
      </P>
      <Lines step={INIT_SYNAPSE} />
      <H3>
        Step 8 · <Code>neuron</Code>: one tick of a neuron
      </H3>
      <P>
        From here on the functions run in every tick. <Code>neuron</Code> is the first three
        sentences of step 1: collect, leak, fire. It is given what the tick before left and returns
        what this tick leaves.
      </P>
      <Lines step={NEURON} />
      <P>
        The lab runs that function for one neuron. With nothing sent to it, a drive of 15 comes to
        rest at 60 and a drive of 16 fires; a little input moves the border.
      </P>
      <NeuronLab />
      <H3>
        Step 9 · <Code>synapse</Code>: what a synapse sends
      </H3>
      <P>
        The last function, and the fourth sentence of step 1. It runs for every synapse in every
        tick, right after its neuron, whether the neuron fired or not: it is where a signal is sent,
        and where a synapse could change (<Ref to="change" />
        ). This one only sends.
      </P>
      <Lines step={SYNAPSE} />
      <H3>Step 10 · Run it</H3>
      <P>
        Steps 3 to 9, in that order, are the whole file. Saved as <Code>my.wesl</Code>, it creates a
        network and runs it:
      </P>
      <Pre lang="shell">{`spikke 64x64x16 8 net.bin --model my.wesl      # create: initNeuron and initSynapse, once each
spikke net.bin --ticks 100 --model my.wesl     # run: neuron and synapse, 100 times each
spikke monitor net.bin                         # look at the potentials in a browser`}</Pre>
      <ul>
        <li>
          Without <Code>--model</Code> spikke runs the same lines:{' '}
          <Link href={SOURCE}>
            <Code>rust/shaders/model.wesl</Code>
          </Link>{' '}
          is this file, with its comments.
        </li>
        <li>
          A mistake stops the command with the compiler's message, before anything is written.
        </li>
        <li>
          A file runs only with the model that created it: its header keeps a hash of the model's
          source, and a changed comment is another hash (<Ref to="model" />
          ).
        </li>
      </ul>
      <Note tone="highlight" title="Where to go from here">
        Make the synapses learn by returning other info from <Code>synapse</Code>, or let neurons
        edit synapses with <Code>change</Code> (<Ref to="change" />
        ). Read who leads to a neuron, or add synapses during a run with <Code>connect</Code> (
        <Ref to="targets" />
        ). Make several kinds of neuron with version bytes and a set-up file (<Ref to="setup" />
        ).
      </Note>
      <Soft>
        More models to read, all in <Code>rust/tests/models/</Code> and all used by the tests:{' '}
        <Code>pulse.wesl</Code> is the model of the <Ref to="quick" named />, <Code>ring.wesl</Code>{' '}
        is a model whose results can be worked out by hand (every neuron leads to the ones after it
        and sends in every tick), and <Code>still.wesl</Code> one where a neuron only counts its
        ticks. <Code>hebb.wesl</Code>, <Code>hop.wesl</Code> and <Code>nudge.wesl</Code> are worked
        out by hand too: synapses that change their own info, a synapse that changes where it leads,
        and neurons that edit synapses with <Code>change</Code> (<Ref to="change" />
        ). <Code>incoming.wesl</Code> reads the lists of who leads to a neuron,{' '}
        <Code>drift.wesl</Code> moves every synapse in every tick, and <Code>grow.wesl</Code> adds a
        synapse to every neuron in every tick (<Ref to="targets" />
        ).
      </Soft>
    </Section>
  );
}
