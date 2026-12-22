import { Code, DataTable, H3, Note, P, Pre, Section, Soft } from '../../../components';
import { HeaderLab } from '../labs/HeaderLab';
import { RecordLab } from '../labs/RecordLab';
import { ShardLab } from '../labs/ShardLab';
import { SpaceLab } from '../labs/SpaceLab';
import { title } from './nav';
import { Ref } from './Ref';

/** The sections under "The data" in the list on the left. */
export function Data() {
  return (
    <>
      <Section id="space" title={title('space')} tags={['data']}>
        <P>
          A network's neurons live in a space of <b>as many dimensions as you want</b>, each of size
          1 to 65 536. There is exactly one neuron at every point. You give the space as sizes
          joined by <Code>x</Code>, one for each dimension: <Code>1000</Code> is a line,{' '}
          <Code>64x64</Code> a sheet, <Code>64x64x16</Code> a block, <Code>4x4x4x4x4x4x4</Code> a
          space of 7 dimensions.
        </P>
        <P>
          The number of dimensions has no limit of its own. What bounds a space is its neurons: a
          network has <b>fewer than 2^64</b>, the largest index a file can count. Since a dimension
          worth the name has at least 2 points, that allows up to 63 of them (<Code>2x2x…x2</Code>,
          63 times, is 2^63 neurons); a header has room for 64 sizes. Each dimension costs 2 bytes
          in every synapse (<Ref to="records" />
          ).
        </P>
        <P>
          Neurons are numbered. The number and the position are two ways to write the same thing:
          the position is the number's digits in <b>mixed radix</b>, like an odometer whose wheels
          have different sizes. Dimension 0 is the fastest wheel. Because of this,{' '}
          <b>no neuron stores its position</b>: it follows from where the record is.
        </P>
        <SpaceLab />
        <H3>The rules, exactly</H3>
        <ul>
          <li>
            <b>Index to position</b> (<Code>Dimensions::position</Code> in{' '}
            <Code>domain/format/</Code>): take the index, and for each dimension from 0 up, the
            coordinate is <Code>index % size</Code>, then <Code>index /= size</Code>.
          </li>
          <li>
            <b>Position to index</b>: <Code>x0 + size0·(x1 + size1·(x2 + size2·(x3 + …)))</Code>,
            for as many dimensions as the space has.
          </li>
          <li>
            <b>Moving forward on the GPU</b> (<Code>positionAfter</Code> in{' '}
            <Code>navigate.wesl</Code>): add the steps to dimension 0 and carry into the next
            wheels. A chunk gets the position of its first neuron from the host and steps from
            there, so the shader never needs 64-bit numbers.
          </li>
          <li>
            <b>Limits</b>: a size of 0 or above 65 536 is refused (coordinates are stored as 16-bit
            numbers); so is a space of 2<sup>64</sup> neurons or more.
          </li>
        </ul>
      </Section>
      <Section id="records" title={title('records')} tags={['data']}>
        <P>
          There are two kinds of record. Both start with a <b>version byte</b>: which kind of neuron
          or synapse the record is. It is yours: 0 in a new file unless a set-up file gave it
          another value, read by the model, and never written by a tick (
          <Ref to="setup" />
          ).
        </P>
        <DataTable
          head={[<>Record</>, <>Bytes</>, <>Field</>, <>Meaning</>]}
          rows={[
            [
              <>
                <b>Neuron</b>, 17 bytes
              </>,
              <>0</>,
              <>version</>,
              <>
                Which kind of neuron it is: 0, or what a set-up file gave it. Ticks don't write it.
              </>,
            ],
            [
              '',
              <>1..17</>,
              <>info</>,
              <>
                16 bytes for the model: what its <Code>neuron</Code> function returns (
                <Ref to="shader" />
                ).
              </>,
            ],
            [
              <>
                <b>Synapse</b>, 6 + 2·D bytes
              </>,
              <>0</>,
              <>version</>,
              <>
                Which kind of synapse it is: 0, or what a set-up file gave it. Ticks don't write it,
                and neither do edits.
              </>,
            ],
            [
              '',
              <>1..1+2·D</>,
              <>to</>,
              <>
                The position of the neuron it leads to: one coordinate for each dimension of the
                space, each a little-endian 16-bit number (2 bytes).
              </>,
            ],
            ['', <>the last 5</>, <>info</>, <>5 bytes for the model (a weight, a delay, …).</>],
          ]}
        />
        <P>
          <b>D</b> is the number of dimensions of the space, so a synapse only pays for the
          coordinates it needs:
        </P>
        <DataTable
          head={[<>SPACE</>, <>D</>, <>"to"</>, <>Synapse record</>]}
          numeric={[1, 2, 3]}
          rows={[
            [
              <>
                <Code>1000</Code> (a line)
              </>,
              <>1</>,
              <>2 bytes</>,
              <>8 bytes</>,
            ],
            [
              <>
                <Code>64x64</Code> (a sheet)
              </>,
              <>2</>,
              <>4 bytes</>,
              <>10 bytes</>,
            ],
            [
              <>
                <Code>64x64x16</Code> (a block)
              </>,
              <>3</>,
              <>6 bytes</>,
              <>12 bytes</>,
            ],
            [<Code>8x8x8x8</Code>, <>4</>, <>8 bytes</>, <>14 bytes</>],
            [<Code>8x8x8x8x8</Code>, <>5</>, <>10 bytes</>, <>16 bytes</>],
            [<Code>4x4x4x4x4x4x4</Code>, <>7</>, <>14 bytes</>, <>20 bytes</>],
            [
              <>
                <Code>2x2x…x2</Code> (10 times)
              </>,
              <>10</>,
              <>20 bytes</>,
              <>26 bytes</>,
            ],
          ]}
        />
        <Soft>
          A trailing dimension of size 1 doesn't count: <Code>64x64x1</Code> is the sheet{' '}
          <Code>64x64</Code>. The record size is written in the header, and a file whose size
          doesn't fit its dimensions is refused.
        </Soft>
        <P>
          A synapse stores where it goes (<b>to</b>) but not where it comes from. Synapse{' '}
          <Code>j</Code> of neuron <Code>i</Code> is record <Code>i·EDGES + j</Code> of the synapse
          section, so its source is <Code>record ÷ EDGES</Code>. Every neuron has the same number of
          synapses, <Code>EDGES</Code>, chosen when the file is created.
        </P>
        <RecordLab />
        <Note tone="warning" title="Records and words">
          The GPU sees 32-bit words. A neuron is 17 bytes, which is not a whole number of words, so
          neighbouring neurons share words; so do synapses of 10 and 14 bytes. What that costs, and
          how the shader pays it, is in <Ref to="words" />.
        </Note>
      </Section>
      <Section id="file" title={title('file')} tags={['data']}>
        <P>
          One file holds everything: a <b>360-byte header</b>, then all neuron records, all synapse
          records, and the <b>inboxes</b>: for every neuron, one little-endian <Code>i32</Code> for
          each channel of the model, holding what the neuron was sent in the last tick and reads in
          the next, and last the <b>synapseTarget</b> section: for every neuron, the list of the
          synapses that lead to it, which a new file already holds (<Ref to="targets" />
          ). Back to back with no padding. All numbers are little-endian. The format version is{' '}
          <b>9</b>; a file of another version is refused instead of misread.
        </P>
        <HeaderLab />
        <DataTable
          head={[<>Offset</>, <>Size</>, <>Field</>, <>Value</>]}
          numeric={[0, 1]}
          rows={[
            [
              <>0</>,
              <>8</>,
              <>magic</>,
              <>
                ASCII <Code>SPIKKEGR</Code>. Anything else: "not a spikke graph file".
              </>,
            ],
            [<>8</>, <>4</>, <>version</>, <Code>9</Code>],
            [
              <>12</>,
              <>4</>,
              <>status</>,
              <>
                <Code>0</Code> complete, <Code>1</Code> being written (<Ref to="safety" />
                ).
              </>,
            ],
            [
              <>16</>,
              <>8</>,
              <>node count</>,
              <>
                Neurons <i>in this file</i>: the shard's part of the space.
              </>,
            ],
            [<>24</>, <>8</>, <>edges per node</>, <>At least 1.</>],
            [
              <>32</>,
              <>4</>,
              <>node record size</>,
              <>
                <Code>17</Code>. Checked, so a build with another layout refuses the file.
              </>,
            ],
            [
              <>36</>,
              <>4</>,
              <>edge record size</>,
              <>
                <Code>6 + 2·D</Code>: 8 in a line, 12 in a block, 26 in 10 dimensions
              </>,
            ],
            [
              <>40</>,
              <>4</>,
              <>dimension count</>,
              <>
                <Code>D</Code>: how many dimensions the space uses. It must agree with the sizes at
                byte 104 and with the edge record size.
              </>,
            ],
            [
              <>44</>,
              <>8</>,
              <>set-up hash</>,
              <>
                A hash of the set-up files the file was created with, in their order; 0 without any
                (<Ref to="setup" />
                ).
              </>,
            ],
            [
              <>52</>,
              <>8</>,
              <>synapseTarget length</>,
              <>
                The length of the last section, <Code>L</Code>: <Code>8 + 8·neurons</Code> bytes
                (the free pointer and a head for each neuron) and then whole entries of{' '}
                <Code>12 + 2·D</Code> bytes, holes included. It changes when the lists grow or
                compact; any length that isn't heads and whole entries, or that the section's free
                pointer doesn't repeat, is refused.
              </>,
            ],
            [<>60</>, <>4</>, <>shard index</>, <>Which part this file is, from 0.</>],
            [
              <>64</>,
              <>4</>,
              <>shard count</>,
              <>How many parts the network has; 1 means this file is all of it.</>,
            ],
            [
              <>68</>,
              <>4</>,
              <>channels</>,
              <>
                Inbox values per neuron, 1 to 16: the model's <Code>CHANNELS</Code>.
              </>,
            ],
            [<>72</>, <>8</>, <>network id</>, <>The same in every part of one network.</>],
            [<>80</>, <>8</>, <>tick</>, <>Ticks the network has been through; 0 in a new file.</>],
            [
              <>88</>,
              <>8</>,
              <>first neuron</>,
              <>
                The index in the space of this file's first neuron: 0 in the first shard. A file
                whose shard could not hold that run of neurons is refused.
              </>,
            ],
            [
              <>96</>,
              <>8</>,
              <>model</>,
              <>A hash of the model's source. A file runs only with the model that created it.</>,
            ],
            [
              <>104</>,
              <>256</>,
              <>dimension sizes</>,
              <>
                64 × u32: the size of each of the <Code>D</Code> dimensions of the <i>whole</i>{' '}
                space, dimension 0 first, then 1 for the rest of the room.
              </>,
            ],
          ]}
        />
        <DataTable
          head={[<>Section</>, <>Starts at</>, <>Length</>, <>Record r is at</>]}
          rows={[
            [<>Header</>, <>0</>, <>360</>, <>—</>],
            [
              <>Neurons</>,
              <>360</>,
              <>
                <Code>17 · N</Code>
              </>,
              <>
                <Code>360 + 17 · r</Code>
              </>,
            ],
            [
              <>Synapses</>,
              <>
                <Code>360 + 17 · N</Code>
              </>,
              <>
                <Code>S · N · E</Code>
              </>,
              <>
                synapse <Code>j</Code> of neuron record <Code>r</Code>: start +{' '}
                <Code>S · (r · E + j)</Code>
              </>,
            ],
            [
              <>Inboxes</>,
              <>after the synapses</>,
              <>
                <Code>4 · C · N</Code>
              </>,
              <>
                start + <Code>4 · C · r</Code>: <Code>C</Code> values of 4 bytes; zeros in a new
                file
              </>,
            ],
            [
              <>synapseTarget</>,
              <>after the inboxes</>,
              <>
                <Code>L</Code> (bytes 52..60)
              </>,
              <>
                the head of record <Code>r</Code> at start + <Code>8 + 8 · r</Code>, then the
                entries of the lists (<Ref to="targets" />)
              </>,
            ],
          ]}
        />
        <Soft>
          <Code>N</Code> is the neurons in the file, <Code>E</Code> the synapses per neuron,{' '}
          <Code>S = 6 + 2·D</Code> the synapse record size, <Code>C</Code> the channels,{' '}
          <Code>L</Code> the synapseTarget length. The file is exactly{' '}
          <Code>360 + 17·N + S·N·E + 4·C·N + L</Code> bytes long.
        </Soft>
        <P>
          Opening a file checks, in this order: magic, version, status value, counts, dimensions,
          record sizes, shard, the run of neurons it holds, channels, and finally that the file's
          length is exactly what the header implies. A file that fails is refused with the reason (
          <Ref to="errors" />
          ).
        </P>
      </Section>
      <Section id="shards" title={title('shards')} tags={['data']}>
        <P>
          A network can be split into <b>shards</b>: N files, each holding a run of consecutive
          neurons. The parts cover the space in shard order with no gaps and no overlap, and every
          file says in its header which neuron it starts at and how many it holds, so a shard can be
          of <b>any size</b> from one neuron up. Each shard can run on a machine of its own, so a
          fast machine can be given more neurons than a slow one.
        </P>
        <P>
          Inside a shard's file, records count from 0 again:{' '}
          <b>
            record <Code>r</Code> is neuron <Code>first + r</Code>
          </b>
          . The header still records the whole space, so positions are computed correctly, and a
          synapse's "to" can point anywhere in the space, also into another shard.
        </P>
        <DataTable
          head={[<>Sizes said with</>, <>The shards</>, <>The network id</>]}
          rows={[
            [
              <>
                <Code>--shard K/N</Code>, when creating with flags
              </>,
              <>
                The <b>equal split</b>: shard <Code>K</Code> of <Code>N</Code> holds neurons{' '}
                <Code>total·K/N</Code> up to <Code>total·(K+1)/N</Code> (rounded down), parts that
                differ in size by at most one neuron. A file that holds everything is simply shard 0
                of 1.
              </>,
              <>
                Random, unless you pass <Code>--network</Code>: creating the first part prints it,
                and the other parts are created with it.
              </>,
            ],
            [
              <>
                <Code>shards</Code> in a network file (<Ref to="netfile" />)
              </>,
              <>
                A count, which is the equal split again, or a list with the neurons of every shard:{' '}
                <b>any sizes</b> that add up to the space.
              </>,
              <>
                Follows from the file, so machines that create their shards from the same file make
                parts of one network without passing an id around.
              </>,
            ],
          ]}
        />
        <ShardLab />
        <Pre lang="shell">{`# with flags: two equal halves
spikke 64x64x16 3 net.0of2.bin --shard 0/2                    # prints: network 5eed…
spikke 64x64x16 3 net.1of2.bin --shard 1/2 --network 5eed…    # the other half, here or on another machine
spikke net.0of2.bin net.1of2.bin --ticks 100                  # run both parts together

# with a network file: shards of the sizes it gives
spikke create net.yaml               # every shard: net.0of3.bin, net.1of3.bin, net.2of3.bin
spikke create net.yaml --shard 1     # or only one, on the machine that will run it`}</Pre>
        <P>
          Parts can be run in three ways: all together in one process (<Ref to="together" />
          ), each in a process of its own as replicas (<Ref to="replicas" />
          ), or one alone, which loses what it sends the others.
        </P>
        <P>
          The <b>network id</b> is what says "these files are parts of one network": 16 hex digits
          in every header. Two files with the same id but a different space, synapse count or shard
          count are not put together. Nor are parts that don't follow each other: files named
          together must start at neuron 0, each start where the one before ends, and end where the
          space ends. Parts of two different splits of one network are refused, with the two files
          and the neurons they hold.
        </P>
      </Section>
      <Section id="netfile" title={title('netfile')} tags={['data', 'run']}>
        <P>
          One YAML file describes a whole network and its run: the space, the synapses per neuron,
          the model, the neurons of every shard, and the replicas that compute them. It is{' '}
          <b>the same file on every machine</b>, so a machine needs the file and one word on which
          shard is its own (<Code>--shard 1</Code>): everything else is known from the file. A
          network made and run with flags needs none; a run of replicas (<Ref to="replicas" />)
          always has one. A file that lists no replicas is run with every shard in one process, and
          its <Code>inputs</Code>, <Code>outputs</Code> and <Code>socket</Code> open a WebSocket for
          live signals (<Ref to="socket" />
          ).
        </P>
        <Pre lang="yaml">{`network: 5f3a9c0e11d2b7a4    # optional: the network's id, up to 16 hex digits
space: 64x64x16              # as SPACE on the command line
edges: 3                     # as EDGES: synapses of every neuron
model: lif.wesl              # optional: the model; the built-in one if left out
setup: [kinds.wesl]          # optional: one set-up file or a list, applied in order

shards:                      # optional: a count, or a list; 1 if left out
  - neurons: 40000           # this shard's size
    quorum: 2                # optional: a quorum of its own
  - neurons: 20000
  - {}                       # no number: it takes what is left, 5 536 here

quorum: 1                    # equal results that commit a tick; 1 if left out
checkpoint: 100              # ticks between writes of the files; only at the end if left out
retries: 2                   # times a tick without a quorum is computed again; 0 if left out, at most 8
log: 4                       # ticks whose votes and batches are kept; 4 if left out
from: 70                     # only in a .next file: the tick it holds from

inputs: [0..64, 100]         # only without replicas: neurons a client may send signals to
outputs: 4000..4096          # neurons whose outputs go to the clients after every tick
socket: 127.0.0.1:9100       # where the WebSocket listens; this default if left out

replicas:                    # not needed to create; required to run and sync
  - name: 0a
    shard: 0
    address: 10.0.0.1:7701
    key: ed25519:…           # its public key, as \`spikke key show\` prints it
    # This machine's own settings, all optional:
    file: /data/p0.bin       # its shard file
    identity: keys/0a.key    # the file of its key pair
    listen: 0.0.0.0:7701     # where it listens, when that isn't its address
    adapter: nvidia          # as --adapter
    ram-budget: 48G          # as --ram-budget
    gpu-budget: 8G           # as --gpu-budget`}</Pre>
        <H3>The shards</H3>
        <ul>
          <li>
            <Code>shards: 3</Code> is three shards of equal size, by the rule of{' '}
            <Code>--shard K/N</Code> (<Ref to="shards" />
            ); a count goes up to 65 536.
          </li>
          <li>
            A list has one entry for each shard, in shard order, and <Code>neurons</Code> is the
            shard's size. When every entry gives one, they must add up to the space exactly; the
            refusal says the sum and the space's count.
          </li>
          <li>
            Entries without <Code>neurons</Code> (<Code>{'{}'}</Code>) share what the others leave,
            equally and in their order. A list of entries that are all empty is therefore the same
            as a count.
          </li>
          <li>
            No shard is empty, and a shard's quorum can't be more than the replicas it has. A quorum
            of its own needs the list form: <Code>{'shards: [{quorum: 2}, {}, {}]'}</Code> is three
            equal shards, the first with a quorum of 2.
          </li>
        </ul>
        <H3>How the file is read</H3>
        <ul>
          <li>
            Every value is taken as the text written, and the key decides what it is, never YAML's
            guess: <Code>network: 1e5</Code> and <Code>network: 0010</Code> are hex ids, and{' '}
            <Code>name: 01</Code> is the name <Code>01</Code>.
          </li>
          <li>
            A key the format doesn't know is refused, with its line and the keys it could have been.
            So is a key given twice. Anchors, aliases, tags and more than one document in the file
            are refused too: a network file is plain keys, lists and values.
          </li>
          <li>
            Every refusal names the line, so a file written in any editor is corrected where it is
            wrong.
          </li>
          <li>
            Paths in the file (<Code>model</Code>, <Code>setup</Code>, <Code>file</Code>,{' '}
            <Code>identity</Code>) are relative to the folder the network file is in, so the
            commands give the same result from any working folder.
          </li>
          <li>
            Replicas follow the rules of a run: every shard has at least one when any is listed, and
            no two share a name, an address or a key.
          </li>
        </ul>
        <H3>The network id</H3>
        <P>
          When <Code>network</Code> is left out, the id follows from the file: the first eight bytes
          of a SHA-256 of the space's sizes, the synapses per neuron and every shard's neuron count.
          The same description gives the same id on every machine, and another split of the same
          space gives another. Two networks of the same shape that must be told apart each get a{' '}
          <Code>network</Code> line. Written or derived, it is the id <Code>create</Code> puts in
          the headers, the id votes are signed for, and the id a replica's file must have.
        </P>
        <H3>The commands</H3>
        <Pre lang="shell">{`spikke create net.yaml                         # the file of every shard, beside net.yaml
spikke create net.yaml --shard 1               # only shard 1
spikke create net.yaml --replica 1a            # the shard of replica 1a, where its entry says
spikke run net.yaml --shard 1 --ticks 1000     # run this machine's replica of shard 1
spikke sync net.yaml --shard 1                 # bring its file to where a run under way is`}</Pre>
        <ul>
          <li>
            <Code>create</Code> makes a shard's file as the model and the set-up files of the
            network file make it. Without <Code>--shard</Code> and <Code>--replica</Code> it makes
            the file of every shard, one after the other, each under its default name. It refuses a
            file that exists, and checks that for every file before it creates any. It needs no{' '}
            <Code>replicas</Code> in the file.
          </li>
          <li>
            <Code>run</Code> runs this machine's replica and <Code>sync</Code> catches its file up (
            <Ref to="replicas" />
            ). The model is the file's <Code>model</Code>; <Code>setup</Code> only matters to{' '}
            <Code>create</Code>.
          </li>
          <li>
            Beside a network file <Code>--shard</Code> takes a bare number, since the file knows the
            count, and <Code>--model</Code>, <Code>--setup</Code> and <Code>--network</Code> are
            refused: the file says those.
          </li>
        </ul>
        <H3>Which replica this machine is</H3>
        <P>
          <Code>run</Code> and <Code>sync</Code> need to know, and <Code>create</Code> uses it to
          find a replica's settings:
        </P>
        <ol>
          <li>
            <Code>--identity FILE</Code>: the replica whose <Code>key</Code> is that file's public
            key.
          </li>
          <li>
            Else <Code>--replica NAME</Code>: that replica.
          </li>
          <li>
            Else <Code>--shard K</Code>: the only replica of shard <Code>K</Code>. When the shard
            has several, <Code>run</Code> and <Code>sync</Code> list their names and ask for{' '}
            <Code>--replica</Code> or <Code>--identity</Code>; <Code>create</Code> makes the shard's
            file under its default name, with no replica's settings.
          </li>
          <li>
            Else <Code>run</Code> and <Code>sync</Code> ask for one of the three.
          </li>
        </ol>
        <P>
          What is given more than once must agree. The key pair is the file <Code>--identity</Code>{' '}
          names, or else the replica's <Code>identity</Code>, and its public key must be the
          replica's <Code>key</Code>.
        </P>
        <H3>A machine's own settings</H3>
        <P>
          <Code>file</Code>, <Code>identity</Code>, <Code>listen</Code>, <Code>adapter</Code>,{' '}
          <Code>ram-budget</Code> and <Code>gpu-budget</Code> in a replica's entry are for the
          machine that runs it. A flag on the command line wins over the setting of the same name.
          The <b>shard file</b> is the <Code>FILE</Code> or <Code>OUT</Code> of the command when
          given, else the replica's <Code>file</Code>, else the default name: the network file's
          name without its extension, then <Code>.KofN.bin</Code> (<Code>.bin</Code> for one shard),
          in the network file's folder. So <Code>net.yaml</Code> gives <Code>net.1of3.bin</Code>,
          and a network file with no <Code>file</Code> lines works from one folder.
        </P>
        <P>
          Replicas compare a hash of the file's contents when they meet, and refuse each other when
          it differs. It covers the id, the space, the synapses per neuron, every shard's neuron
          count and quorum, <Code>checkpoint</Code>, <Code>retries</Code>, <Code>log</Code>,{' '}
          <Code>from</Code>, and each replica's name, shard, address and key. It does not cover{' '}
          <Code>model</Code> and <Code>setup</Code> (they are paths, and every file's header holds
          the hashes of their contents), nor a machine's own settings, nor <Code>inputs</Code>,{' '}
          <Code>outputs</Code> and <Code>socket</Code> (a file that lists replicas has none), nor
          comments, order and quotes: the same file with other paths on another machine is the same
          run.
        </P>
      </Section>
    </>
  );
}
