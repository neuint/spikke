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
import { NodeLab } from '../labs/NodeLab';
import {
  CHANNELS,
  EDGE,
  IMPORTS,
  INIT_EDGE,
  INIT_NODE,
  NODE,
  type Step,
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
        has built in, <Code>shaders/model.wesl</Code>: <b>leaky integrate-and-fire</b> nodes wired
        at random. Every step shows the lines it adds, and for each line what it does and why it is
        there. What the lines are written with (the functions, the types, the helpers) is in{' '}
        <Ref to="model" />; in a function's declaration below, click a parameter to read what it is.
        A smaller model, whole and with the commands that run it, is in the <Ref to="quick" named />
        .
      </P>
      <H3>Step 1 · Say what a node and an edge do</H3>
      <P>
        Before any code, the model in words. Everything after this step only writes these five
        sentences down:
      </P>
      <ul>
        <li>
          A node collects what it is sent in one number, its <b>potential</b>.
        </li>
        <li>
          In every tick a part of the potential <b>leaks</b> away, so what arrived long ago counts
          for less than what arrived now.
        </li>
        <li>
          At its <b>threshold</b> the node <b>fires</b>: it tells its edges, and its potential
          starts again from 0.
        </li>
        <li>
          An edge has a <b>weight</b>. When its node fires, it sends the weight to the node it leads
          to: a positive weight pushes that node towards firing, a negative one holds it back.
        </li>
        <li>
          A node has a <b>drive</b>: what it gains in every tick by itself, so that the network does
          something without being fed.
        </li>
      </ul>
      <P>
        Why this model: it is about the smallest one in which nodes act on each other over time, and
        all of it is adding, subtracting and dividing whole numbers, which every GPU does the same
        way. That matters more than it seems: a model must give the same bytes on every machine (
        <Ref to="tick" />
        ).
      </P>
      <H3>Step 2 · Choose what the records hold</H3>
      <P>
        A model keeps nothing between two ticks but the records: 16 info bytes for a node and 5 for
        an edge (<Ref to="records" />
        ). So the first decision is which of those bytes hold what. spikke gives them no meaning; it
        only stores them.
      </P>
      <DataTable
        head={[<>Bytes</>, <>Hold</>, <>Set when created</>, <>Why there</>]}
        rows={[
          [
            <>Node info 0..4</>,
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
            <>Node info 4..8</>,
            <>The threshold.</>,
            <>64.</>,
            <>
              The same for every node, and still in the record: <Code>node</Code> reads it from
              there, so a set-up file (<Ref to="setup" />) can give some nodes another one.
            </>,
          ],
          [
            <>Node info 8..12</>,
            <>The drive.</>,
            <>A random 0 to 23.</>,
            <>It differs from node to node and never changes after the file is created.</>,
          ],
          [
            <>Node info 12..16</>,
            <>Nothing.</>,
            <>0.</>,
            <>Unused bytes cost no work, and the model has room to grow.</>,
          ],
          [
            <>Edge info 0..2</>,
            <>
              The weight, an <Code>i16</Code>.
            </>,
            <>A random −8 to 23.</>,
            <>
              An edge has only 5 info bytes. A weight this small fits in two, signed so that it can
              inhibit.
            </>,
          ],
          [<>Edge info 2..5</>, <>Nothing.</>, <>0.</>, <>Room for a model that learns.</>],
          [
            <>Edge "to"</>,
            <>The node it leads to.</>,
            <>Anywhere in the space, at random.</>,
            <>
              Not info: spikke keeps it in the edge record itself, and the model only chooses it.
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
      <H3>Step 4 · Say how many channels a node listens on</H3>
      <P>
        Every model declares <Code>CHANNELS</Code>: how many separate sums a node's inbox holds (
        <Ref to="tick" />
        ).
      </P>
      <Lines step={CHANNELS} />
      <H3>Step 5 · Name the threshold</H3>
      <P>A constant of the model's own, used once, in the next step.</P>
      <Lines step={THRESHOLD} />
      <H3>
        Step 6 · <Code>initNode</Code>: what a new node holds
      </H3>
      <P>
        The first of the four functions every model has. It runs once for every node when the file
        is created, on the GPU, and returns the node's 16 info bytes: here it fills in the layout of
        step 2.
      </P>
      <Lines step={INIT_NODE} />
      <H3>
        Step 7 · <Code>initEdge</Code>: where a new edge leads
      </H3>
      <P>
        It runs once for every edge of every node, also when the file is created, and decides the
        two things an edge is: the node it leads to and its 5 info bytes.
      </P>
      <Lines step={INIT_EDGE} />
      <H3>
        Step 8 · <Code>node</Code>: one tick of a node
      </H3>
      <P>
        From here on the functions run in every tick. <Code>node</Code> is the first three sentences
        of step 1: collect, leak, fire. It is given what the tick before left and returns what this
        tick leaves.
      </P>
      <Lines step={NODE} />
      <P>
        The lab runs that function for one node. With nothing sent to it, a drive of 15 comes to
        rest at 60 and a drive of 16 fires; a little input moves the border.
      </P>
      <NodeLab />
      <H3>
        Step 9 · <Code>edge</Code>: what an edge sends
      </H3>
      <P>
        The last function, and the fourth sentence of step 1. It runs for every edge in every tick,
        right after its node, whether the node fired or not: it is where a signal is sent, and where
        an edge could change (<Ref to="change" />
        ). This one only sends.
      </P>
      <Lines step={EDGE} />
      <H3>Step 10 · Run it</H3>
      <P>
        Steps 3 to 9, in that order, are the whole file. Saved as <Code>my.wesl</Code>, it creates a
        network and runs it:
      </P>
      <Pre lang="shell">{`spikke 64x64x16 8 net.bin --model my.wesl      # create: initNode and initEdge, once each
spikke net.bin --ticks 100 --model my.wesl     # run: node and edge, 100 times each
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
        Make the edges learn by returning other info from <Code>edge</Code>, or let nodes edit edges
        with <Code>change</Code> (<Ref to="change" />
        ). Read who leads to a node, or add edges during a run with <Code>connect</Code> (
        <Ref to="targets" />
        ). Make several kinds of node with version bytes and a set-up file (<Ref to="setup" />
        ).
      </Note>
      <Soft>
        More models to read, all in <Code>rust/tests/models/</Code> and all used by the tests:{' '}
        <Code>pulse.wesl</Code> is the model of the <Ref to="quick" named />, <Code>ring.wesl</Code>{' '}
        is a model whose results can be worked out by hand (every node leads to the ones after it
        and sends in every tick), and <Code>still.wesl</Code> one where a node only counts its
        ticks. <Code>hebb.wesl</Code>, <Code>hop.wesl</Code> and <Code>nudge.wesl</Code> are worked
        out by hand too: edges that change their own info, an edge that changes where it leads, and
        nodes that edit edges with <Code>change</Code> (<Ref to="change" />
        ). <Code>incoming.wesl</Code> reads the lists of who leads to a node,{' '}
        <Code>drift.wesl</Code> moves every edge in every tick, and <Code>grow.wesl</Code> adds an
        edge to every node in every tick (<Ref to="targets" />
        ).
      </Soft>
    </Section>
  );
}
