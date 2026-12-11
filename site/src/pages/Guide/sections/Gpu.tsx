import { Code, DataTable, H3, More, Note, P, Pre, Section } from '../../../components';
import { ByteLab } from '../labs/ByteLab';
import { DispatchLab } from '../labs/DispatchLab';
import { ShaderLab } from '../labs/ShaderLab';
import { WordsLab } from '../labs/WordsLab';
import { title } from './nav';
import { Ref } from './Ref';

/** The sections under "The GPU" in the list on the left. */
export function Gpu() {
  return (
    <>
      <Section id="host" title={title('host')} tags={['GPU']}>
        <P>
          spikke talks to the GPU through WebGPU (<Code>wgpu</Code>): Metal on macOS, Vulkan
          elsewhere. <Code>gpu.rs</Code> picks the adapter and builds the pipeline;{' '}
          <Code>chunk_processor.rs</Code> runs one chunk. The buffers are created once, sized for
          the largest chunk, and reused.
        </P>
        <H3>The thirteen buffers</H3>
        <P>
          Every buffer has a fixed binding number. A step (an entry point of the shader) is given
          only the ones it uses.
        </P>
        <DataTable
          head={[<>#</>, <>Name</>, <>Kind</>, <>Holds</>, <>Used by</>]}
          numeric={[0]}
          rows={[
            [
              <>0</>,
              <Code>nodes</Code>,
              <>storage, read-write</>,
              <>The chunk's neuron records, 17 bytes each, packed into words.</>,
              <>create, tick</>,
            ],
            [
              <>1</>,
              <Code>edges</Code>,
              <>storage, read-write</>,
              <>
                The chunk's synapse records, <Code>6 + 2·D</Code> bytes each (<Ref to="records" />
                ).
              </>,
              <>create, tick</>,
            ],
            [
              <>2</>,
              <Code>params</Code>,
              <>uniform struct</>,
              <>The scalars of the step: see the next table.</>,
              <>all</>,
            ],
            [
              <>3</>,
              <Code>dimensions</Code>,
              <>storage, read, D × u32</>,
              <>The size of each dimension. Uploaded once.</>,
              <>create, tick</>,
            ],
            [
              <>4</>,
              <Code>firstPosition</Code>,
              <>storage, read, D × u32</>,
              <>The position of the chunk's first neuron in the whole space.</>,
              <>create, tick</>,
            ],
            [
              <>5</>,
              <Code>inbox</Code>,
              <>storage, read, i32</>,
              <>
                What every neuron of the <i>file</i> was sent in the last tick: CHANNELS values
                each, in the file's neuron order.
              </>,
              <>tick</>,
            ],
            [
              <>6</>,
              <Code>nextInbox</Code>,
              <>storage, atomic i32</>,
              <>
                What the neurons are sent in this tick, laid out like <Code>inbox</Code>.
              </>,
              <>tick, deliver, seal</>,
            ],
            [
              <>7</>,
              <Code>shardBounds</Code>,
              <>storage, read, 2·D × u32</>,
              <>The positions of the first and the last neuron of the file.</>,
              <>tick</>,
            ],
            [
              <>8</>,
              <Code>outbox</Code>,
              <>storage, atomic u32</>,
              <>
                Signals to neurons of other shards: word 0 counts them, then a record of{' '}
                <Code>D + 2</Code> words each (the receiver's position, the channel, the amount).
                Only in a file that is a part (<Ref to="together" />
                ).
              </>,
              <>tick</>,
            ],
            [
              <>9</>,
              <Code>incoming</Code>,
              <>storage, read</>,
              <>Signals from other shards: neuron, channel, amount.</>,
              <>deliver</>,
            ],
            [
              <>10</>,
              <Code>digest</Code>,
              <>storage, atomic u32</>,
              <>
                Sums over the tick's result, 4 words for every block of 1024 neurons (
                <Ref to="shader" />
                ).
              </>,
              <>tick, seal</>,
            ],
            [
              <>11</>,
              <Code>outputs</Code>,
              <>storage, read-write u32</>,
              <>
                What <Code>neuron</Code> returned for each neuron of the chunk in this tick, a word
                each. Nothing in a tick reads it: the host does, for a recording or the monitor (
                <Ref to="feeds" />
                ).
              </>,
              <>tick</>,
            ],
            [
              <>12</>,
              <Code>ran</Code>,
              <>storage, atomic u32</>,
              <>
                One word: the neurons the dispatch ran the tick for. Every invocation adds its own;
                the host sets it to 0 before the dispatch and reads it after.
              </>,
              <>tick</>,
            ],
          ]}
        />
        <DataTable
          head={[<>Field of params</>, <>Holds</>]}
          rows={[
            [<Code>nodeCount</Code>, <>Neurons in the chunk.</>],
            [<Code>edgesPerNode</Code>, <>Synapses per neuron.</>],
            [
              <Code>dimensionCount</Code>,
              <>
                Dimensions the space uses, <Code>D</Code>: a synapse stores a coordinate for each.
              </>,
            ],
            [<Code>firstNode</Code>, <>The index within the file of the chunk's first neuron.</>],
            [<Code>shardNodes</Code>, <>Neurons in the file: the size of the inboxes.</>],
            [<Code>tick</Code>, <>The tick being run (its low 32 bits).</>],
            [
              <>
                <Code>networkLow</Code>, <Code>networkHigh</Code>
              </>,
              <>The network id, which seeds every neuron's and synapse's random numbers.</>,
            ],
            [
              <Code>outboxCapacity</Code>,
              <>Signals the outbox has room for; 0 when the file is the whole network.</>,
            ],
            [
              <Code>incomingCount</Code>,
              <>
                Records of <Code>incoming</Code> to deliver.
              </>,
            ],
          ]}
        />
        <H3>One chunk of a tick</H3>
        <ol>
          <li>
            <b>Remember</b> every version byte of the chunk.
          </li>
          <li>
            <b>Upload</b> the chunk's neuron and synapse bytes, the first position, and the params.
            Buffers are created and filled inside error scopes, so a failed allocation is an error
            message, not a crash.
          </li>
          <li>
            <b>Dispatch</b> <Code>tick</Code> and wait for it. The GPU time is measured with
            timestamp queries; a device without them (Intel and AMD GPUs on macOS) falls back to the
            wall-clock time of the dispatch, which includes the cost of submitting it.
          </li>
          <li>
            <b>Read back</b> the neuron records into the same host memory. Synapses aren't read
            back: a tick doesn't change them.
          </li>
          <li>
            <b>Check</b> that the shader reached every neuron: the count it left in <Code>ran</Code>{' '}
            must be the chunk's neuron count.
          </li>
          <li>
            <b>Drain the outbox</b>, in a file that is a part of a network.
          </li>
        </ol>
        <P>
          After the last chunk of a tick the host swaps the two inbox buffers and clears the new{' '}
          <Code>nextInbox</Code> and the digest. A graph that is one chunk (the <Code>gpu</Code>{' '}
          tier) is uploaded once and stays on the GPU from the first tick of a run to the last;
          steps 1, 2, 4 and 5 then happen once per run, not once per tick. Creating a file runs{' '}
          <Code>create</Code> the same way and reads both buffers back.
        </P>
        <Note tone="warning" title="Everything in the shader is chunk-local">
          Neuron 0 in the shader is the first neuron of the chunk. The position of the chunk's first
          neuron is <Code>first neuron of the shard + first neuron of the chunk</Code>, turned into
          a position on the host. From there the shader can find any neuron's position and tell
          whether a position is in the chunk (<Code>getLocalNeuronIndex</Code>).
        </Note>
        <P>
          The device is opened with the adapter's own limits, not WebGPU's portable defaults,
          because the buffers grow with the graph. Sizes are checked against those limits before
          anything is created. Constants known at build time (<Code>WORKGROUP_SIZE</Code>) are
          passed as WGSL <Code>override</Code> constants when the pipeline is made.
        </P>
      </Section>
      <Section id="words" title={title('words')} tags={['GPU']}>
        <P>
          A WGSL storage array is made of 32-bit words; there are no byte arrays. So the records are
          bytes <i>inside</i> words: byte <Code>b</Code> of a buffer is in word <Code>b / 4</Code>,
          at bit <Code>8 · (b % 4)</Code>.
        </P>
        <ByteLab />
        <P>
          Writing a byte is therefore <b>read the word, change 8 bits, write the word</b>. If two
          GPU threads do that to the same word at the same time, one of the writes is lost. Neurons
          are 17 bytes: neighbours share a word. Synapses of a space with an odd number of
          dimensions (8, 12, 16 bytes, …) are whole words; those of an even number (10, 14, 18, …)
          share words with their neighbours too. What saves both: the records of{' '}
          <b>four consecutive neurons</b>, and all their synapses, always fill whole words.
        </P>
        <WordsLab />
        <P>
          Four neurons are 68 bytes: exactly 17 words. So an invocation that takes <b>4 neurons</b>{' '}
          owns whole words, and so does every chunk that starts at a multiple of 4 neurons. That is
          why <Code>NEURONS_PER_INVOCATION</Code> is 4, why chunks are multiples of 4, and why no
          atomics are needed. Any multiple of 4 works; 1, 2 and 3 do not.
        </P>
        <P>
          A 16-bit coordinate can straddle two words (<Code>getNodesU16</Code>,{' '}
          <Code>getEdgesU16</Code>): it is read as two bytes, low byte first, never as half a word.
          A record's info bytes are handed to the model four to a word (<Ref to="model" />
          ), and such a word starts at any byte of a storage word (<Code>getNodesU32</Code>,{' '}
          <Code>getEdgesU32</Code>): it is one storage word when it starts at byte 0 of one, and
          otherwise the high part of one joined to the low part of the next.
        </P>
      </Section>
      <Section id="dispatch" title={title('dispatch')} tags={['GPU']}>
        <P>
          A compute shader runs as many <b>invocations</b> (threads) at once as the GPU can. They
          come in <b>workgroups</b> of <Code>WORKGROUP_SIZE</Code> = 256. The host asks for enough
          workgroups to cover the chunk; the last one usually has invocations with nothing to do, so
          the shader starts with a guard.
        </P>
        <DispatchLab />
        <P>
          A GPU allows at most 65 535 workgroups in one dimension. Past that,{' '}
          <Code>Gpu::dispatch</Code> spreads them over a 2D grid of <Code>x × y</Code> workgroups.
          The shader turns its 2D id back into one number:
        </P>
        <Pre>{`let invocation = gid.x + gid.y * groups.x * WORKGROUP_SIZE;   // the flat index
if (invocation >= invocations) { return; }                   // padding: nothing to do`}</Pre>
        <P>
          The grid may hold up to one row of extra workgroups, and the last workgroup extra
          invocations; the guard covers both. More than 65 535² workgroups is refused before
          dispatch.
        </P>
      </Section>
      <Section id="shader" title={title('shader')} tags={['GPU']}>
        <P>
          The shader is written in WESL: WGSL plus <Code>import</Code>. When a run starts, spikke
          compiles <Code>graph.wesl</Code>, the modules it imports and the <b>model</b> (the
          built-in one, or the file given with <Code>--model</Code>) into one WGSL module.{' '}
          <Code>build.rs</Code> compiles them too, so a mistake in the built-in shaders stops the
          build.
        </P>
        <P>
          The module is compiled <b>for the space of the file</b>: the number of dimensions,{' '}
          <Code>D</Code>, is a constant in it (<Code>DIMENSIONS_COUNT</Code> in{' '}
          <Code>constants.wesl</Code>, which <Code>Model::wgsl_for</Code> sets before the pipelines
          are built). A <Code>Position</Code> is an array of <Code>D</Code> coordinates, the buffers
          above hold <Code>D</Code> words, and every loop over dimensions runs <Code>D</Code> times,
          so a line pays for one coordinate and a space of 20 dimensions for twenty.{' '}
          <Code>build.rs</Code> and the shader tests compile it with 5.
        </P>
        <DataTable
          head={[<>File</>, <>Holds</>]}
          rows={[
            [
              <Code>shaders/graph.wesl</Code>,
              <>
                The entry points <Code>create</Code>, <Code>tick</Code>, <Code>deliver</Code> and{' '}
                <Code>seal</Code>.
              </>,
            ],
            [
              <Code>shaders/bindings.wesl</Code>,
              <>The thirteen buffers, declared once and imported everywhere.</>,
            ],
            [
              <Code>shaders/api.wesl</Code>,
              <>What a model is written with: byte helpers for info and seeded random numbers.</>,
            ],
            [
              <Code>shaders/model.wesl</Code>,
              <>
                The built-in model: leaky integrate-and-fire neurons wired at random. A{' '}
                <Code>--model</Code> file takes its place.
              </>,
            ],
            [
              <Code>shaders/learning.wesl</Code>,
              <>
                A <Code>learn</Code> that changes nothing and <Code>LEARNS = false</Code>, so the
                compiler drops the learning code. For a model with a <Code>learn</Code> function,{' '}
                <Code>model.rs</Code> puts a module in its place that passes the model's on.
              </>,
            ],
            [
              <Code>shaders/setup.wesl</Code>,
              <>
                A <Code>setupNeuron</Code> and a <Code>setupSynapse</Code> that change nothing. For
                a file created with <Code>--setup</Code>, <Code>model.rs</Code> puts a module in its
                place that calls those of the set-up files in order (<Ref to="setup" />
                ).
              </>,
            ],
            [
              <Code>shaders/constants.wesl</Code>,
              <>
                The record layout. Must match <Code>format.rs</Code>; a GPU test checks that it
                does.
              </>,
            ],
            [
              <Code>shaders/navigate.wesl</Code>,
              <>Reading and writing records, and moving through the space.</>,
            ],
            [
              <Code>shaders/navigate_test.wesl</Code>,
              <>
                Test entry points; <Code>shader_tests.rs</Code> runs each and compares with the
                host.
              </>,
            ],
          ]}
        />
        <Pre>{`@compute @workgroup_size(WORKGROUP_SIZE)
fn tick(@builtin(global_invocation_id) gid: vec3<u32>,
        @builtin(num_workgroups) groups: vec3<u32>) {
    let invocation  = gid.x + gid.y * groups.x * WORKGROUP_SIZE;
    let invocations = (params.nodeCount + 3u) / 4u;             // 4 neurons each
    if (invocation >= invocations) { return; }

    let first = invocation * 4u;
    let end   = min(first + 4u, params.nodeCount);
    atomicAdd(&ran[0], end - first);                             // the host checks the total
    for (var n = first; n < end; n++) {
        let position = getNeuronPosition(n);
        var received: array<i32, CHANNELS>;                      // what it was sent last tick
        for (var c = 0u; c < CHANNELS; c++) {
            received[c] = inbox[(params.firstNode + n) * CHANNELS + c];
        }
        let result = neuron(getNeuronInfo(n), received, context);   // the model
        setNeuronInfo(n, result.info);                           // the version byte stays
        outputs[n] = result.output;                              // kept for the host
        if (result.output == 0u) { continue; }                   // nothing to send
        for (var i = 0u; i < params.edgesPerNode; i++) {
            let s = getSynapseIndex(n, i);                       // n·EDGES + i
            let signal = synapse(getSynapseInfo(s), result.output, context);   // the model
            // a model that learns: setSynapseInfo(s, learn(…)) here, for every neuron
            let receiver = getShardNeuronIndex(getSynapseTo(s)); // where its inbox is
            if (receiver != NOT_IN_SHARD) {
                atomicAdd(&nextInbox[receiver * CHANNELS + signal.channel], signal.amount);
            }
        }
    }
}`}</Pre>
        <P>
          What a tick means is in <Ref to="tick" />; this is how one invocation carries it out. The
          model's two functions are called in the middle of it, and everything around them is
          spikke's. <Code>inbox</Code> is only read and <Code>nextInbox</Code> only added to (with{' '}
          <Code>atomicAdd</Code>, since synapses of different invocations lead to the same neuron),
          so no invocation depends on another.
        </P>
        <DataTable
          head={[<>Entry point</>, <>Run</>, <>Does</>]}
          rows={[
            [
              <Code>create</Code>,
              <>Once per chunk, when a file is created.</>,
              <>
                Asks the model's <Code>initNeuron</Code> and <Code>initSynapse</Code> for every
                record of the chunk, passes each through <Code>setupNeuron</Code> and{' '}
                <Code>setupSynapse</Code> (<Ref to="setup" />) and writes the version and the info
                they return. Four neurons and their synapses per invocation.
              </>,
            ],
            [
              <Code>tick</Code>,
              <>Once per chunk, in every tick.</>,
              <>
                The code above. In a file that is a part of a network, a signal to a neuron of
                another part goes to the <Code>outbox</Code> in place of the <Code>atomicAdd</Code>.
                Also adds each neuron's new record to the digest. If the model has a{' '}
                <Code>learn</Code> function, the loop over the synapses runs for every neuron,
                writes each synapse's new info, and adds it with the synapse's version to the
                digest.
              </>,
            ],
            [
              <Code>deliver</Code>,
              <>At the barrier, when parts run together or as replicas.</>,
              <>
                Adds what the other parts sent to <Code>nextInbox</Code>. One invocation per signal.
              </>,
            ],
            [
              <Code>seal</Code>,
              <>
                Once per tick, after the last chunk and before <Code>deliver</Code>.
              </>,
              <>
                Adds what the file's own synapses sent every neuron to the digest. One invocation
                per neuron of the file.
              </>,
            ],
          ]}
        />
        <H3>The digest of a tick</H3>
        <P>
          A tick leaves a <b>digest</b> of its result on the GPU, for replicas to vote on (
          <Ref to="replicas" />
          ). The <Code>digest</Code> buffer holds four words for every block of 1024 neurons, three
          times: first the blocks of the neuron records, then the blocks of the inboxes, then the
          blocks of the synapse records.
        </P>
        <ul>
          <li>
            <Code>tick</Code> mixes each neuron's index in the file, its version and its 16 info
            bytes into one hash and adds it to the four words of its block.
          </li>
          <li>
            <Code>seal</Code> does the same with every neuron's <Code>nextInbox</Code> values, as
            they are before anything from other shards is delivered.
          </li>
          <li>
            When the model learns, <Code>tick</Code> also mixes a neuron's index with, for each of
            its synapses, where it leads, its version and its 5 info bytes, and adds that to the
            neuron's block of the third family. Otherwise those blocks stay zeros: the synapses are
            what they were.
          </li>
          <li>
            The words are <b>sums</b>, so they are the same for any chunk size and any order of
            invocations. <Code>digest.rs</Code> computes the same words on the host from a file's
            bytes, and a test compares the two after every tick.
          </li>
          <li>
            The host reads back a few kilobytes in place of the whole state. The words catch faults;
            they are not a cryptographic hash, which is why the host hashes them, and the signals to
            other shards, with SHA-256 before anything is signed.
          </li>
        </ul>
        <P>
          The model's side of the shader (its four functions, the contexts and the helpers of{' '}
          <Code>api.wesl</Code>) is in <Ref to="model" />. The animation shows why the order of
          invocations doesn't matter.
        </P>
        <ShaderLab />
        <H3>
          The helpers in <Code>navigate.wesl</Code>
        </H3>
        <DataTable
          head={[<>Helper</>, <>What it does</>]}
          rows={[
            [
              <>
                <Code>getNodesByte</Code>, <Code>getEdgesByte</Code>
              </>,
              <>One byte out of the word it is in.</>,
            ],
            [
              <>
                <Code>setNodesByte</Code>, <Code>setEdgesByte</Code>
              </>,
              <>
                Read the word, replace 8 bits (<Code>withByte</Code>), write it. The caller must own
                the word.
              </>,
            ],
            [
              <>
                <Code>getNodesU32</Code>, <Code>getEdgesU32</Code>, <Code>setNodesU32</Code>,{' '}
                <Code>setEdgesU32</Code>
              </>,
              <>
                Four bytes at any byte, as one little-endian number: one word, or parts of two. The
                setters keep the other bytes of those words, which the caller must own.
              </>,
            ],
            [
              <>
                <Code>getNeuronVersion</Code>, <Code>setNeuronVersion</Code>,{' '}
                <Code>getNeuronInfo</Code>, <Code>setNeuronInfo</Code>
              </>,
              <>
                Fields of chunk-local neuron <Code>n</Code>; the info as four words.
              </>,
            ],
            [
              <Code>getNeuronPosition(n)</Code>,
              <>
                <Code>positionAfter(firstPosition, n)</Code>: the position is computed, never read.
              </>,
            ],
            [
              <>
                <Code>getSynapseIndex(n, i)</Code>, <Code>getSynapseNeuron(s)</Code>,{' '}
                <Code>getSynapseFrom(s)</Code>
              </>,
              <>From a neuron to its synapses and back; "from" is computed.</>,
            ],
            [
              <>
                <Code>getSynapseVersion</Code>, <Code>setSynapseVersion</Code>, the "to" and info
                readers and setters
              </>,
              <>
                Fields of synapse <Code>s</Code>; the info as two words, of which the second holds
                only the fifth byte.
              </>,
            ],
            [
              <Code>positionAfter(start, steps)</Code>,
              <>
                Odometer addition with carries (<Ref to="space" />
                ).
              </>,
            ],
            [
              <Code>isAtOrBefore(a, b)</Code>,
              <>Compares two positions in neuron order: the highest dimension decides first.</>,
            ],
            [
              <Code>getNeuronIndex(position)</Code>,
              <>The index in the whole network of the neuron at a position.</>,
            ],
            [
              <Code>getLocalNeuronIndex(position)</Code>,
              <>
                The chunk-local index of the neuron at a position, or <Code>NOT_IN_CHUNK</Code>.
              </>,
            ],
            [
              <Code>getShardNeuronIndex(position)</Code>,
              <>
                Its index in the file, which is where its inbox is, or <Code>NOT_IN_SHARD</Code>.
              </>,
            ],
          ]}
        />
        <More title="Things WGSL and the backends make you do">
          <ul>
            <li>
              Bindings are declared once (<Code>bindings.wesl</Code>) and imported.
            </li>
            <li>
              naga's Metal backend can't pass a storage array where a function expects an array
              value, so <Code>getFirstPosition</Code> copies it element by element.
            </li>
            <li>
              <Code>target</Code> is a reserved word; the field is called "to".
            </li>
            <li>
              A pipeline's layout holds only the bindings its entry point uses (the "Used by" column
              in <Ref to="host" />
              ).
            </li>
            <li>
              The host must know <Code>CHANNELS</Code> before the shader runs, so a model writes it
              as a plain number.
            </li>
            <li>
              Workgroup barriers, when the model needs them, must be reached by every invocation.
            </li>
          </ul>
        </More>
      </Section>
    </>
  );
}
