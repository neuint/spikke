import {
  decodeNeuron,
  decodeSynapse,
  INBOX_CHANNEL_BYTES,
  neuronFileOffset,
  readI32,
  readU32,
  Section,
  synapseFileOffset,
  synapseFrom,
} from '@domain/record';
import type { Replica } from '@domain/replica';
import { formatPosition, indexOf, isInside, positionOf } from '@domain/space';
import { toHex } from '@shared/utils';
import { SECTION_SOURCES } from '../constants';

export type DescriptionRow = {
  label: string;
  value: string;
  /** Set when the row names a neuron that can be opened. */
  neuronIndex?: number;
};

/**
 * Everything that can be said about one record: what is stored and what follows from its index.
 * `index` counts within the replica's own section; the replica holds a part of the network, so
 * the neuron a record belongs to is further into the space by the part's first neuron.
 */
export function describeRecord(
  replica: Replica,
  section: Section,
  index: number,
  record: number[],
): DescriptionRow[] {
  const { sizes, edgesPerNode, firstNode } = replica;
  const shardRows: DescriptionRow[] =
    replica.shardCount > 1
      ? [
          {
            label: 'Record in this part',
            value: `${index} of shard ${replica.shard} on ${replica.machine}`,
          },
        ]
      : [];
  const rows: DescriptionRow[] = [];
  const neuronRow = (label: string, neuron: number): DescriptionRow => ({
    label,
    value: `neuron ${neuron} at ${formatPosition(sizes, positionOf(sizes, neuron))}`,
    neuronIndex: neuron,
  });
  switch (section) {
    case Section.Neurons: {
      const neuron = decodeNeuron(record);
      rows.push(
        { label: 'Neuron index', value: String(firstNode + index) },
        ...shardRows,
        {
          label: 'Position (from the index)',
          value: formatPosition(sizes, positionOf(sizes, firstNode + index)),
        },
        { label: 'File offset', value: String(neuronFileOffset(index)) },
        { label: 'Version', value: String(neuron.version) },
        {
          label: 'Info as 4 × u32',
          value: [0, 4, 8, 12].map(at => readU32(neuron.info, at)).join(', '),
        },
      );
      break;
    }
    case Section.Synapses: {
      const synapse = decodeSynapse(record);
      rows.push(
        { label: 'Synapse index', value: String(firstNode * edgesPerNode + index) },
        ...shardRows,
        neuronRow(`From (index ÷ ${edgesPerNode})`, firstNode + synapseFrom(index, edgesPerNode)),
        { label: 'Number within the neuron', value: String(index % edgesPerNode) },
        {
          label: 'File offset',
          value: String(synapseFileOffset(replica.nodeCount, index, sizes.length)),
        },
        { label: 'Version', value: String(synapse.version) },
      );
      rows.push(
        isInside(sizes, synapse.to)
          ? neuronRow('To', indexOf(sizes, synapse.to))
          : { label: 'To', value: `(${synapse.to.join(', ')}) is outside the space` },
      );
      rows.push({ label: 'Info', value: synapse.info.map(toHex).join(' ') });
      break;
    }
    case Section.Inboxes: {
      rows.push(neuronRow('Inbox of', firstNode + index));
      for (let at = 0; at < record.length; at += INBOX_CHANNEL_BYTES) {
        rows.push({
          label: `Channel ${at / INBOX_CHANNEL_BYTES} (i32)`,
          value: String(readI32(record, at)),
        });
      }
      break;
    }
    case Section.Outputs: {
      const output = readU32(record, 0);
      rows.push(
        neuronRow('Output of', firstNode + index),
        { label: 'Output (u32)', value: String(output) },
        { label: 'Sends signals this tick', value: output === 0 ? 'no' : 'yes' },
      );
      break;
    }
  }
  rows.push({ label: 'Read from', value: SECTION_SOURCES[section] });
  return rows;
}
