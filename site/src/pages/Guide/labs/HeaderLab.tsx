import { useRef, useState } from 'react';
import { attempt, Controls, Field, Lab, Out } from '../../../components';
import { Select } from '../../../ds';
import { encodeHeader, HEADER_FIELDS, type Header } from '../../../model/header';
import { hex2, human, num, whole } from '../../../model/sizes';
import {
  HEADER_BYTES,
  INBOX_VALUE_BYTES,
  NODE_BYTES,
  parseSpace,
  positionOf,
  shardRange,
} from '../../../model/space';

/** Where a neuron and one of its synapses are in the file, or which shard holds the neuron. */
function locate(header: Header, neuronText: string, synapseText: string): string {
  const neuron = BigInt(whole(neuronText, 0, Number.MAX_SAFE_INTEGER));
  const synapse = BigInt(whole(synapseText, 0, Number.MAX_SAFE_INTEGER));
  const { space, edges, first, end, nodes, k, n } = header;
  if (neuron >= space.total) {
    throw new Error(`neuron ${num(neuron)} is outside a space of ${num(space.total)} neurons`);
  }
  if (synapse >= edges) throw new Error(`a neuron has synapses 0 to ${edges - 1n}`);
  const position = positionOf(space.sizes, neuron).slice(0, space.used).join(', ');
  if (neuron < first || neuron >= end) {
    const holder = Array.from({ length: n }, (_, shard) => shard).find(shard => {
      const [from, to] = shardRange(space.total, shard, n);
      return neuron >= from && neuron < to;
    });
    return `neuron ${num(neuron)} at (${position}) is not in this file: shard ${k}/${n} holds neurons ${num(first)}..${num(end)}. Shard ${holder}/${n} holds it.`;
  }
  const record = neuron - first;
  const synapseRecord = record * edges + synapse;
  const offset = HEADER_BYTES + nodes * NODE_BYTES + synapseRecord * space.edge;
  return [
    `neuron ${num(neuron)} at (${position})`,
    `  record ${num(record)} of this file   → byte 360 + ${num(record)}·17 = ${num(HEADER_BYTES + record * NODE_BYTES)}`,
    `  its synapse ${synapse} is record ${num(record)}·${edges} + ${synapse} = ${num(synapseRecord)}   → byte 360 + ${num(nodes)}·17 + ${num(synapseRecord)}·${space.edge} = ${num(offset)}`,
  ].join('\n');
}

/** The 360 bytes at the start of a file, live, and where records are after them. */
export function HeaderLab() {
  const [space, setSpace] = useState('7x11x13');
  const [edges, setEdges] = useState('3');
  const [k, setK] = useState('0');
  const [n, setN] = useState('1');
  const [network, setNetwork] = useState('3fa9c2e17b04d6a8');
  const [status, setStatus] = useState('0');
  const [tick, setTick] = useState('0');
  const [channels, setChannels] = useState('1');
  const [find, setFind] = useState('500');
  const [synapse, setSynapse] = useState('0');
  const [picked, setPicked] = useState<number | null>(null);
  const [hovered, setHovered] = useState<number | null>(null);
  const lastGood = useRef<Header | null>(null);

  const encoded = attempt(() =>
    encodeHeader(
      parseSpace(space),
      BigInt(whole(edges, 0, Number.MAX_SAFE_INTEGER)),
      whole(k, 0, 1e9),
      whole(n, 0, 1e9),
      network.trim(),
      Number(status),
      BigInt(whole(tick, 0, Number.MAX_SAFE_INTEGER)),
      whole(channels, 0, 1e9),
    ),
  );
  if (encoded.value) lastGood.current = encoded.value;
  const header = lastGood.current;
  if (!header) return null;

  const nodeBytes = header.nodes * NODE_BYTES;
  const edgeBytes = header.nodes * header.edges * header.space.edge;
  const inboxBytes = header.nodes * BigInt(header.channels) * INBOX_VALUE_BYTES;
  const total = HEADER_BYTES + nodeBytes + edgeBytes + inboxBytes + header.targets;
  const grow = (bytes: bigint) => Math.max(1, Math.log2(Number(bytes) + 1));
  const shown = picked ?? hovered;
  const field = shown === null ? null : HEADER_FIELDS[shown];
  const found = attempt(() => locate(header, find, synapse));
  return (
    <Lab title="Try it: a live header">
      <Controls>
        <Field label="SPACE" value={space} onChange={setSpace} />
        <Field label="EDGES" width="s" value={edges} onChange={setEdges} />
        <Field label="shard K" width="s" value={k} onChange={setK} />
        <Field label="of N" width="s" value={n} onChange={setN} />
        <Field label="network id (hex)" value={network} onChange={setNetwork} />
        <Field label="tick" width="s" value={tick} onChange={setTick} />
        <Field label="channels" width="s" value={channels} onChange={setChannels} />
        <Select
          className="w-m"
          size="small"
          label="status"
          value={status}
          onChange={setStatus}
          options={[
            { value: '0', label: 'complete' },
            { value: '1', label: 'being written' },
          ]}
        />
      </Controls>
      {encoded.error && <Out error={encoded.error} />}
      <div className="bar">
        <div className="t1" style={{ flexGrow: grow(HEADER_BYTES) }}>
          header · 360 B
        </div>
        <div className="t2" style={{ flexGrow: grow(nodeBytes) }}>
          neurons · {num(header.nodes)} × 17 = {human(nodeBytes)}
        </div>
        <div className="t3" style={{ flexGrow: grow(edgeBytes) }}>
          synapses · {num(header.nodes * header.edges)} × {String(header.space.edge)} ={' '}
          {human(edgeBytes)}
        </div>
        <div className="t4" style={{ flexGrow: grow(inboxBytes) }}>
          inboxes · {num(header.nodes)} × {4 * header.channels} = {human(inboxBytes)}
        </div>
        <div className="t5" style={{ flexGrow: grow(header.targets) }}>
          synapseTarget · 8 + {num(header.nodes)} × 8 + {num(header.nodes * header.edges)} ×{' '}
          {String(header.space.edge + 6n)} = {human(header.targets)}
        </div>
      </div>
      <div className="bytes">
        {HEADER_FIELDS.map((item, at) => (
          <button
            key={item.name}
            type="button"
            className={`t${item.tone}${picked === at ? ' hot' : ''}`}
            aria-pressed={picked === at}
            onClick={() => setPicked(picked === at ? null : at)}>
            {item.name}
          </button>
        ))}
      </div>
      {/* biome-ignore lint/a11y/noStaticElementInteractions: pointing only previews what the field buttons above select. */}
      <div className="bytes rows" onMouseLeave={() => setHovered(null)}>
        {header.bytes.map((byte, at) => {
          const index = HEADER_FIELDS.findIndex(item => at >= item.from && at < item.to);
          const state = picked === null ? '' : picked === index ? ' hot' : ' dim';
          return (
            // biome-ignore lint/a11y/noStaticElementInteractions: as above.
            <span
              key={at}
              className={`t${HEADER_FIELDS[index].tone}${state}`}
              title={`byte ${at}: ${HEADER_FIELDS[index].name}`}
              onMouseEnter={() => setHovered(index)}>
              {hex2(byte)}
            </span>
          );
        })}
      </div>
      <Out>
        {field ? (
          <>
            <b>
              {field.name} · bytes {field.from}..{field.to}:
            </b>{' '}
            {field.about}
          </>
        ) : (
          <span className="soft">
            The whole file is {num(total)} bytes ({human(total)}). Point at a byte, or pick a field.
          </span>
        )}
      </Out>
      <div style={{ marginTop: 14 }}>
        <Controls>
          <Field
            label="Find neuron (index in the whole space)"
            width="l"
            value={find}
            onChange={setFind}
          />
          <Field label="synapse number" width="s" value={synapse} onChange={setSynapse} />
        </Controls>
      </div>
      <Out error={found.error}>{found.value}</Out>
    </Lab>
  );
}
