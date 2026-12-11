import { useState } from 'react';
import { Choice, Controls, Lab, Soft } from '../../../../components';
import { Badge } from '../../../../ds';
import { hex2 } from '../../../../model/sizes';

// A made-up graph: a 5 × 2 space, so a synapse's "to" is two coordinates and a record 10 bytes.
const SIZES = [5, 2];
const NODES = 10;
const EDGES = 3;
const CHANNELS = 2;
const HEADER = 80;
const NODE_BYTES = 17;
const EDGE_BYTES = 6 + 2 * SIZES.length;

type Section = 'neurons' | 'synapses' | 'inboxes' | 'outputs';
type Field = { kind: string; from: number; to: number };
type Layout = { size: number; fields: Field[]; where: string };

const LAYOUT: Record<Section, Layout> = {
  neurons: {
    size: NODE_BYTES,
    fields: [
      { kind: 'f-ver', from: 0, to: 1 },
      { kind: 'f-info', from: 1, to: 17 },
    ],
    where: 'file, node section',
  },
  synapses: {
    size: EDGE_BYTES,
    fields: [
      { kind: 'f-ver', from: 0, to: 1 },
      { kind: 'f-to', from: 1, to: 5 },
      { kind: 'f-info', from: 5, to: 10 },
    ],
    where: 'file, edge section',
  },
  inboxes: {
    size: 4 * CHANNELS,
    fields: [
      { kind: 'f-info', from: 0, to: 4 },
      { kind: 'f-info', from: 4, to: 8 },
    ],
    where: 'GPU buffer, read at a barrier (version 3)',
  },
  outputs: {
    size: 4,
    fields: [{ kind: 'f-info', from: 0, to: 4 }],
    where: 'GPU buffer, read at a barrier (version 3)',
  },
};

const position = (neuron: number) => [neuron % SIZES[0], Math.floor(neuron / SIZES[0])];
const shown = (at: number[]) => `(${at.join(', ')})`;
const u32 = (bytes: number[], at: number) =>
  (bytes[at] | (bytes[at + 1] << 8) | (bytes[at + 2] << 16) | (bytes[at + 3] << 24)) >>> 0;

/** The same made-up records on every visit: a small generator with a fixed seed. */
function generate(): Record<Section, number[][]> {
  let seed = 20261210;
  const byte = () => {
    seed = (seed + 0x6d2b79f5) | 0;
    let t = Math.imul(seed ^ (seed >>> 15), 1 | seed);
    t = (t + Math.imul(t ^ (t >>> 7), 61 | t)) ^ t;
    return ((t ^ (t >>> 14)) >>> 0) & 255;
  };
  const data: Record<Section, number[][]> = { neurons: [], synapses: [], inboxes: [], outputs: [] };
  for (let neuron = 0; neuron < NODES; neuron++) {
    data.neurons.push([4, ...Array.from({ length: 16 }, byte)]);
    data.inboxes.push(
      Array.from({ length: 4 * CHANNELS }, (_, at) => (at % 4 === 0 ? byte() % 40 : 0)),
    );
    data.outputs.push([byte() % 3 === 0 ? 1 + (byte() % 9) : 0, 0, 0, 0]);
    for (let edge = 0; edge < EDGES; edge++) {
      const to = position(byte() % NODES);
      data.synapses.push([
        4,
        ...to.flatMap(c => [c & 255, c >> 8]),
        ...Array.from({ length: 5 }, byte),
      ]);
    }
  }
  return data;
}
const DATA = generate();

/** What the bytes of one record mean. */
function decode(section: Section, index: number): [string, string | number][] {
  const record = DATA[section][index];
  const at = `${index} at ${shown(position(index))}`;
  const rows: [string, string | number][] = [];
  if (section === 'neurons') {
    rows.push(
      ['Neuron index', index],
      ['Position (from the index)', shown(position(index))],
      ['File offset', HEADER + index * NODE_BYTES],
      ['Version', record[0]],
      ['Info as 4 × u32', [1, 5, 9, 13].map(from => u32(record, from)).join(', ')],
    );
  } else if (section === 'synapses') {
    const to = SIZES.map((_, d) => record[1 + 2 * d] | (record[2 + 2 * d] << 8));
    const from = Math.floor(index / EDGES);
    rows.push(
      ['Synapse index', index],
      [`From (index ÷ ${EDGES})`, `neuron ${from} at ${shown(position(from))}`],
      ['Number within the neuron', index % EDGES],
      ['File offset', HEADER + NODES * NODE_BYTES + index * EDGE_BYTES],
      ['Version', record[0]],
      ['To', `${shown(to)} = neuron ${to[0] + to[1] * SIZES[0]}`],
      ['Info', record.slice(5).map(hex2).join(' ')],
    );
  } else if (section === 'inboxes') {
    rows.push(
      ['Neuron', at],
      ['Channel 0 (i32)', u32(record, 0) | 0],
      ['Channel 1 (i32)', u32(record, 4) | 0],
    );
  } else {
    rows.push(
      ['Neuron', at],
      ['Output (u32)', u32(record, 0)],
      ['Fired', u32(record, 0) !== 0 ? 'yes' : 'no'],
    );
  }
  rows.push(['Read from', LAYOUT[section].where]);
  return rows;
}

/** A prototype of the bytes screen: any record of a small graph as hex, and what it means. */
export function BytesSim() {
  const [section, setSection] = useState<Section>('neurons');
  const [selected, setSelected] = useState(0);
  const layout = LAYOUT[section];
  return (
    <Lab title="Try it: the bytes screen">
      <Controls>
        <Choice
          label="Section"
          value={section}
          onChange={next => {
            setSection(next);
            setSelected(0);
          }}
          options={[
            { value: 'neurons', label: 'Neurons' },
            { value: 'synapses', label: 'Synapses' },
            { value: 'inboxes', label: 'Inboxes (inputs)' },
            { value: 'outputs', label: 'Outputs' },
          ]}
        />
        <Soft>
          {DATA[section].length} records × {layout.size} bytes
        </Soft>
      </Controls>
      <div className="split">
        <div className="hex">
          {DATA[section].map((record, index) => (
            <button
              key={index}
              type="button"
              className={index === selected ? 'sel' : undefined}
              aria-pressed={index === selected}
              onClick={() => setSelected(index)}>
              <span className="addr">{String(index).padStart(3, '0')}</span>
              {layout.fields.map(field => (
                <span key={field.from} className={field.kind}>
                  {record.slice(field.from, field.to).map(hex2).join(' ')}
                </span>
              ))}
            </button>
          ))}
        </div>
        <dl className="decoded">
          {decode(section, selected).map(([name, value]) => (
            <div key={name}>
              <dt>{name}</dt>
              <dd>{value}</dd>
            </div>
          ))}
        </dl>
      </div>
      <div className="legend">
        <Badge type="warning">version</Badge>
        <Badge type="secondary">to: a u16 for each dimension, little-endian</Badge>
        <Badge type="primary">info / value</Badge>
      </div>
    </Lab>
  );
}
