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
          elsewhere. <Code>platform/gpu/</Code> picks the adapter and builds the pipeline;{' '}
          <Code>engine/chunk_processor/</Code> runs one chunk. The buffers are created once, sized
          for the largest chunk, and reused.
        </P>
        <H3>The nineteen buffers</H3>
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
              <>create, tick, gather</>,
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
              <>create, destinations, tick</>,
            ],
            [
              <>4</>,
              <Code>firstPosition</Code>,
              <>storage, read, D × u32</>,
              <>The position of the chunk's first neuron in the whole space.</>,
              <>create, destinations, tick</>,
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
            [
              <>13</>,
              <Code>changed</Code>,
              <>storage, atomic u32</>,
              <>
                The synapses the dispatch wrote because their info or where they lead changed: word
                0 counts them, then the index in the chunk of each, in no defined order. Room for
                every synapse of the chunk (<Ref to="change" />
                ).
              </>,
              <>tick, gather</>,
            ],
            [
              <>14</>,
              <Code>packed</Code>,
              <>storage, read-write u32</>,
              <>
                The staging buffer: the records <Code>changed</Code> names, a batch at a time, each
                starting a word. At most 16 MiB, and at least one record.
              </>,
              <>gather</>,
            ],
            [
              <>15</>,
              <Code>edits</Code>,
              <>storage, atomic u32</>,
              <>
                The edit outbox: the edits of synapses the neurons asked for (<Code>change</Code>):
                word 0 counts them, then <Code>2·D + 6</Code> words each. Room for{' '}
                <Code>CHANGES</Code> per neuron of the chunk, at least one.
              </>,
              <>tick</>,
            ],
            [
              <>16</>,
              <Code>synapseTarget</Code>,
              <>storage, read u32</>,
              <>
                The view of the chunk's lists of incoming synapses: the layout of the file's
                synapseTarget section, made by the host for the chunk's neurons alone, with no hole.
                Never written by the GPU (<Ref to="targets" />
                ).
              </>,
              <>tick</>,
            ],
            [
              <>17</>,
              <Code>connects</Code>,
              <>storage, atomic u32</>,
              <>
                The connect outbox: the synapses the neurons asked to add (<Code>connect</Code>):
                word 0 counts them, then <Code>D + 1</Code> words each (the destination's position,
                the neuron that asked). Room for one per neuron of the chunk, at least one.
              </>,
              <>tick</>,
            ],
            [
              <>18</>,
              <Code>destinationWords</Code>,
              <>storage, read-write u32</>,
              <>
                Where the synapses of a range of the space lead, <Code>D</Code> words each, from
                which the host builds a new file's lists. Only when a file is created.
              </>,
              <>destinations</>,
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
            [
              <>
                <Code>changedFirst</Code>, <Code>changedCount</Code>
              </>,
              <>
                The entries of <Code>changed</Code> one <Code>gather</Code> dispatch copies.
              </>,
            ],
            [
              <Code>editCapacity</Code>,
              <>
                Edits the edit outbox has room for: <Code>CHANGES</Code> for each neuron of the
                chunk.
              </>,
            ],
            [
              <Code>connectCapacity</Code>,
              <>
                Synapses the connect outbox has room for: one for each neuron of the chunk, 0 for a
                model without <Code>connect</Code>.
              </>,
            ],
          ]}
        />
        <H3>One chunk of a tick</H3>
        <ol>
          <li>
            <b>Upload</b> the chunk's neuron and synapse bytes, the view of its lists, the first
            position, and the params. Buffers are created and filled inside error scopes, so a
            failed allocation is an error message, not a crash.
          </li>
          <li>
            <b>Dispatch</b> <Code>tick</Code> and wait for it. The GPU time is measured with
            timestamp queries; a device without them (Intel and AMD GPUs on macOS) falls back to the
            wall-clock time of the dispatch, which includes the cost of submitting it.
          </li>
          <li>
            <b>Check</b> that the shader reached every neuron: the count it left in <Code>ran</Code>{' '}
            must be the chunk's neuron count.
          </li>
          <li>
            <b>Drain the outboxes</b>: the signals to other shards, in a file that is a part of a
            network, the edits, of a model with <Code>change</Code>, and the synapses to add, of a
            model with <Code>connect</Code>.
          </li>
          <li>
            <b>Gather</b> the synapses the tick changed: read the count in <Code>changed</Code>, and
            if it isn't 0 dispatch <Code>gather</Code> a batch at a time, read each batch of records
            back from <Code>packed</Code> and put them in their place in host memory. Nothing else
            of the synapses comes back.
          </li>
          <li>
            <b>Read back</b> the neuron records into the same host memory.
          </li>
        </ol>
        <P>
          After the last chunk of a tick the host applies the edits (<Ref to="change" />
          ), changes the lists (<Ref to="targets" />
          ), swaps the two inbox buffers and clears the new <Code>nextInbox</Code> and the digest. A
          graph that is one chunk (the <Code>gpu</Code> tier) is uploaded once and stays on the GPU
          from the first tick of a run to the last: step 1 happens once per run, step 6 when the
          host needs the neuron records, and steps 2 to 5 in every tick, so the host's copy of the
          synapses is always current. An edit the host applies there is put on the GPU too, only the
          words of the records it changed, and the view of the lists is made and uploaded again
          after a barrier that changed one. Creating a file runs <Code>create</Code> the same way
          and reads both buffers back, then <Code>destinations</Code> over the whole space, a range
          at a time, for the lists.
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
        <P>
          <Code>shaders/model.wesl</Code> is the built-in model, and <Code>shaders/core/</Code>{' '}
          holds everything else the shader is made of. A module's path is its file's under{' '}
          <Code>shaders/</Code>: a model imports <Code>package::core::structs</Code> and{' '}
          <Code>package::core::api</Code>. A file kept the hash of its model's source as if it read{' '}
          <Code>package::</Code> for <Code>package::core::</Code>, so files created while the
          framework was imported as <Code>package::structs</Code> still run with their model once
          its imports name <Code>core</Code>.
        </P>
        <DataTable
          head={[<>File</>, <>Holds</>]}
          rows={[
            [
              <Code>shaders/core/graph.wesl</Code>,
              <>
                The entry points <Code>create</Code>, <Code>destinations</Code>, <Code>tick</Code>,{' '}
                <Code>gather</Code>, <Code>deliver</Code> and <Code>seal</Code>.
              </>,
            ],
            [
              <Code>shaders/core/bindings.wesl</Code>,
              <>The nineteen buffers, declared once and imported everywhere.</>,
            ],
            [
              <Code>shaders/core/api.wesl</Code>,
              <>
                What a model is written with: byte helpers for info, seeded random numbers, and the
                walk of the list of incoming synapses.
              </>,
            ],
            [
              <Code>shaders/core/structs.wesl</Code>,
              <>
                The types a model sees and returns (<Code>SynapseResult</Code>,{' '}
                <Code>SynapseChange</Code>, <Code>Connection</Code>, …) and the params.
              </>,
            ],
            [
              <Code>shaders/model.wesl</Code>,
              <>
                The built-in model: leaky integrate-and-fire neurons wired at random. A{' '}
                <Code>--model</Code> file takes its place.
              </>,
            ],
            [
              <Code>shaders/core/changing.wesl</Code>,
              <>
                <Code>CHANGES = 0</Code> and a <Code>change</Code> that asks for nothing, so the
                loop over the edits is never run. For a model with a <Code>change</Code> function,{' '}
                <Code>domain/model/</Code> puts a module in its place with the model's{' '}
                <Code>CHANGES</Code> that passes the call on.
              </>,
            ],
            [
              <Code>shaders/core/connecting.wesl</Code>,
              <>
                <Code>CONNECTS = false</Code> and a <Code>connect</Code> that asks for nothing. For
                a model with a <Code>connect</Code> function, <Code>domain/model/</Code> puts a
                module in its place that passes the call on (<Ref to="targets" />
                ).
              </>,
            ],
            [
              <Code>shaders/core/setup.wesl</Code>,
              <>
                A <Code>setupNeuron</Code> and a <Code>setupSynapse</Code> that change nothing. For
                a file created with <Code>--setup</Code>, <Code>domain/model/</Code> puts a module
                in its place that calls those of the set-up files in order (<Ref to="setup" />
                ).
              </>,
            ],
            [
              <Code>shaders/core/constants.wesl</Code>,
              <>
                The record layout. Must match <Code>domain/format/</Code>; a GPU test checks that it
                does.
              </>,
            ],
            [
              <Code>shaders/core/navigate.wesl</Code>,
              <>Reading and writing records, and moving through the space.</>,
            ],
            [
              <Code>shaders/core/navigate_test.wesl</Code>,
              <>
                Test entry points; <Code>engine/shader_tests/</Code> runs each and compares with the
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
        let context = NeuronContext(position, seed, params.tick, version,
                                    getIncomingHead(params.firstNode + n));   // its list in the view
        let result = neuron(getNeuronInfo(n), received, context);   // the model
        setNeuronInfo(n, result.info);                           // the version byte stays
        outputs[n] = result.output;                              // kept for the host
        for (var k = 0u; k < CHANGES; k++) {                     // 0 times without change
            let edit = change(result.info, result.output, context, k);   // the model
            if (edit.wanted) { addEdit(edit, params.firstNode + n, k); } // to the edit outbox
        }
        if (CONNECTS) {                                          // false without connect
            let asked = connect(result.info, result.output, context);    // the model
            if (asked.wanted) { addConnect(asked, params.firstNode + n); }  // to the connect outbox
        }
        for (var i = 0u; i < params.edgesPerNode; i++) {         // every synapse, fired or not
            let s = getSynapseIndex(n, i);                       // n·EDGES + i
            let ledTo = getSynapseTo(s);                         // as the tick began
            let made = synapse(getSynapseInfo(s), result.info, result.output, synapseContext);
            if (changes(made, s)) {                              // info or destination differ
                setSynapseTo(s, made.destination % dimensions);
                setSynapseInfo(s, made.info);
                changed[1 + atomicAdd(&changed[0], 1u)] = s;     // for gather
            }
            let receiver = getShardNeuronIndex(ledTo);           // where its inbox is
            if (made.signal.amount != 0 && receiver != NOT_IN_SHARD) {
                atomicAdd(&nextInbox[receiver * CHANNELS + made.signal.channel], made.signal.amount);
            }
        }
    }
}`}</Pre>
        <P>
          What a tick means is in <Ref to="tick" />; this is how one invocation carries it out,
          shortened (the digest and the outbox are left out). The model's functions are called in
          the middle of it, and everything around them is spikke's. A synapse's record is written
          only by the invocation that owns its neuron, and only when it changed; edits of other
          synapses go to the edit outbox (<Ref to="change" />
          ), and synapses to add to the connect outbox (<Ref to="targets" />
          ). <Code>inbox</Code> and the view of the lists are only read and <Code>nextInbox</Code>{' '}
          only added to (with <Code>atomicAdd</Code>, since synapses of different invocations lead
          to the same neuron), so no invocation depends on another.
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
              <Code>destinations</Code>,
              <>When a file is created, over the whole space, a range at a time.</>,
              <>
                Asks the model's <Code>initSynapse</Code> again, only for where each synapse leads,
                and writes it to <Code>destinationWords</Code>; the host appends each synapse that
                leads into the file to its target's list (<Ref to="targets" />
                ). One invocation per neuron.
              </>,
            ],
            [
              <Code>tick</Code>,
              <>Once per chunk, in every tick.</>,
              <>
                The code above. In a file that is a part of a network, a signal to a neuron of
                another part goes to the <Code>outbox</Code> in place of the <Code>atomicAdd</Code>.
                Also adds each neuron's new record, and each neuron's synapses as they leave the
                tick, to the digest, and writes the edits the neurons ask for to the edit outbox and
                the synapses they ask to add to the connect outbox.
              </>,
            ],
            [
              <Code>gather</Code>,
              <>After a chunk's tick, a batch at a time, when it changed a synapse.</>,
              <>
                Copies the records <Code>changed</Code> names to <Code>packed</Code>, one invocation
                per record, each starting a word, for the host to read back.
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
            <Code>tick</Code> also mixes a neuron's index with, for each of its synapses, where it
            leads, its version and its 5 info bytes as the synapse's own result left them, and adds
            that to the neuron's block of the third family. It does so for every synapse in every
            tick, of every model. The edits applied at the barrier come later and aren't in these
            words: replicas vote on them in the batches (<Ref to="replicas" />
            ).
          </li>
          <li>
            The lists of incoming synapses aren't in these words: the GPU holds only a chunk's view
            of them, so the host computes theirs (<Ref to="targets" />
            ).
          </li>
          <li>
            The words are <b>sums</b>, so they are the same for any chunk size and any order of
            invocations. <Code>domain/digest.rs</Code> computes the same words on the host from a
            file's bytes, and a test compares the two after every tick.
          </li>
          <li>
            The host reads back a few kilobytes in place of the whole state. The words catch faults;
            they are not a cryptographic hash, which is why the host hashes them, and the batches to
            every shard, with SHA-256 before anything is signed.
          </li>
        </ul>
        <P>
          The model's side of the shader (its functions, the contexts and the helpers of{' '}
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
              ). <Code>tick</Code> uses 15 storage buffers, more than WebGPU's portable default of
              8, so the adapter's own limit is checked before anything is built (
              <Code>TICK_STORAGE_BUFFERS</Code>), and a GPU that allows fewer is refused with a
              message.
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
