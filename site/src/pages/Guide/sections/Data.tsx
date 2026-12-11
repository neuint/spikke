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
            <b>Index to position</b> (<Code>Dimensions::position</Code> in <Code>format.rs</Code>):
            take the index, and for each dimension from 0 up, the coordinate is{' '}
            <Code>index % size</Code>, then <Code>index /= size</Code>.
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
                also when the model learns.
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
          the next. Back to back with no padding. All numbers are little-endian. The format version
          is <b>7</b>; a file of another version is refused instead of misread.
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
            [<>8</>, <>4</>, <>version</>, <Code>7</Code>],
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
            [<>52</>, <>8</>, <>reserved</>, <>Zeros.</>],
            [<>60</>, <>4</>, <>shard index</>, <>Which part this file is, from 0.</>],
            [
              <>64</>,
              <>4</>,
              <>shard count</>,
              <>How many parts the network has; 1 means this file is all of it.</>,
            ],
            [<>68</>, <>4</>, <>reserved</>, <>Zeros.</>],
            [<>72</>, <>8</>, <>network id</>, <>The same in every part of one network.</>],
            [<>80</>, <>8</>, <>tick</>, <>Ticks the network has been through; 0 in a new file.</>],
            [
              <>88</>,
              <>4</>,
              <>channels</>,
              <>
                Inbox values per neuron, 1 to 16: the model's <Code>CHANNELS</Code>.
              </>,
            ],
            [<>92</>, <>4</>, <>reserved</>, <>Zeros.</>],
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
          ]}
        />
        <Soft>
          <Code>N</Code> is the neurons in the file, <Code>E</Code> the synapses per neuron,{' '}
          <Code>S = 6 + 2·D</Code> the synapse record size, <Code>C</Code> the channels. The file is
          exactly <Code>360 + 17·N + S·N·E + 4·C·N</Code> bytes long.
        </Soft>
        <P>
          Opening a file checks, in this order: magic, version, status value, counts, dimensions,
          record sizes, shard, channels, and finally that the file's length is exactly what the
          header implies. A file that fails is refused with the reason (<Ref to="errors" />
          ).
        </P>
      </Section>
      <Section id="shards" title={title('shards')} tags={['data']}>
        <P>
          A network can be split into <b>shards</b>: N files, each holding a run of consecutive
          neurons. Shard <Code>K</Code> of <Code>N</Code> holds neurons <Code>total·K/N</Code> up to{' '}
          <Code>total·(K+1)/N</Code> (rounded down). The parts cover the space with no gaps and no
          overlap, and differ in size by at most one neuron. A file that holds everything is simply
          shard 0 of 1.
        </P>
        <P>
          Inside a shard's file, records count from 0 again:{' '}
          <b>
            record <Code>r</Code> is neuron <Code>first + r</Code>
          </b>
          . The header still records the whole space, so positions are computed correctly, and a
          synapse's "to" can point anywhere in the space, also into another shard.
        </P>
        <ShardLab />
        <Pre>{`spikke 64x64x16 3 net.0of2.bin --shard 0/2                    # prints: network 5eed…
spikke 64x64x16 3 net.1of2.bin --shard 1/2 --network 5eed…    # the other half, here or on another machine
spikke net.0of2.bin net.1of2.bin --ticks 100                  # run both parts together`}</Pre>
        <P>
          Parts can be run in three ways: all together in one process (<Ref to="together" />
          ), each in a process of its own as replicas (<Ref to="replicas" />
          ), or one alone, which loses what it sends the others.
        </P>
        <P>
          The <b>network id</b> is what says "these files are parts of one network". Creating a file
          prints it: 16 hex digits, random unless you pass <Code>--network</Code>. The other parts
          are created with that id. Two files with the same id but a different space, synapse count
          or shard count are not put together.
        </P>
      </Section>
    </>
  );
}
