import {
  decodeEdge,
  decodeNode,
  edgeFileOffset,
  edgeFrom,
  INBOX_CHANNEL_BYTES,
  nodeFileOffset,
  readI32,
  readU32,
  Section,
} from '@domain/record';
import type { Replica } from '@domain/replica';
import { formatPosition, indexOf, isInside, positionOf } from '@domain/space';
import { toHex } from '@shared/utils';
import { SECTION_SOURCES } from '../constants';

export type DescriptionRow = {
  label: string;
  value: string;
  /** Set when the row names a node that can be opened. */
  nodeIndex?: number;
};

/**
 * Everything that can be said about one record: what is stored and what follows from its index.
 * `index` counts within the replica's own section; the replica holds a part of the network, so
 * the node a record belongs to is further into the space by the part's first node.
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
  const nodeRow = (label: string, node: number): DescriptionRow => ({
    label,
    value: `node ${node} at ${formatPosition(sizes, positionOf(sizes, node))}`,
    nodeIndex: node,
  });
  switch (section) {
    case Section.Nodes: {
      const node = decodeNode(record);
      rows.push(
        { label: 'Node index', value: String(firstNode + index) },
        ...shardRows,
        {
          label: 'Position (from the index)',
          value: formatPosition(sizes, positionOf(sizes, firstNode + index)),
        },
        { label: 'File offset', value: String(nodeFileOffset(index)) },
        { label: 'Version', value: String(node.version) },
        {
          label: 'Info as 4 × u32',
          value: [0, 4, 8, 12].map(at => readU32(node.info, at)).join(', '),
        },
      );
      break;
    }
    case Section.Edges: {
      const edge = decodeEdge(record);
      rows.push(
        { label: 'Edge index', value: String(firstNode * edgesPerNode + index) },
        ...shardRows,
        nodeRow(`From (index ÷ ${edgesPerNode})`, firstNode + edgeFrom(index, edgesPerNode)),
        { label: 'Number within the node', value: String(index % edgesPerNode) },
        {
          label: 'File offset',
          value: String(edgeFileOffset(replica.nodeCount, index, sizes.length)),
        },
        { label: 'Version', value: String(edge.version) },
      );
      rows.push(
        isInside(sizes, edge.to)
          ? nodeRow('To', indexOf(sizes, edge.to))
          : { label: 'To', value: `(${edge.to.join(', ')}) is outside the space` },
      );
      rows.push({ label: 'Info', value: edge.info.map(toHex).join(' ') });
      break;
    }
    case Section.Inboxes: {
      rows.push(nodeRow('Inbox of', firstNode + index));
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
        nodeRow('Output of', firstNode + index),
        { label: 'Output (u32)', value: String(output) },
        { label: 'Sends signals this tick', value: output === 0 ? 'no' : 'yes' },
      );
      break;
    }
  }
  rows.push({ label: 'Read from', value: SECTION_SOURCES[section] });
  return rows;
}
