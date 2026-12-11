import { Section } from '@domain/record';
import { type Replica, ReplicaState } from '@domain/replica';
import { describeRecord } from '../describeRecord';

const REPLICA: Replica = {
  name: '0a',
  machine: 'fra',
  network: '00000000000000ab',
  shard: 0,
  shardCount: 1,
  firstNode: 0,
  nodeCount: 10,
  file: 'g.bin',
  tier: 'gpu',
  adapter: '',
  tick: 0,
  state: ReplicaState.Computing,
  running: true,
  sizes: [5, 2],
  edgesPerNode: 3,
  channels: 2,
  error: null,
};

const value = (rows: ReturnType<typeof describeRecord>, label: string) =>
  rows.find(row => row.label === label)?.value;

describe('describeRecord', () => {
  it("derives a neuron's position and file offset from its index", () => {
    const rows = describeRecord(REPLICA, Section.Neurons, 7, [3, ...new Array(16).fill(0)]);
    expect(value(rows, 'Position (from the index)')).toBe('(2, 1)');
    expect(value(rows, 'File offset')).toBe(String(80 + 7 * 17));
    expect(value(rows, 'Version')).toBe('3');
  });

  it('derives a synapse\'s "from" and decodes its "to"', () => {
    // to = (4, 1) = neuron 9
    const record = [1, 4, 0, 1, 0, 0, 0, 0, 0, 0, 0, 1, 2, 3, 4, 5];
    const rows = describeRecord(REPLICA, Section.Synapses, 11, record);
    const from = rows.find(row => row.label.startsWith('From'));
    expect(from?.neuronIndex).toBe(3);
    const to = rows.find(row => row.label === 'To');
    expect(to?.neuronIndex).toBe(9);
    expect(value(rows, 'File offset')).toBe(String(80 + 10 * 17 + 11 * 16));
  });

  it('reports a target outside the space instead of a wrong neuron', () => {
    const record = [1, 9, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0];
    const rows = describeRecord(REPLICA, Section.Synapses, 0, record);
    expect(value(rows, 'To')).toContain('outside the space');
  });

  it('reads inbox channels as signed integers', () => {
    const rows = describeRecord(REPLICA, Section.Inboxes, 1, [5, 0, 0, 0, 0xfd, 0xff, 0xff, 0xff]);
    expect(value(rows, 'Channel 0 (i32)')).toBe('5');
    expect(value(rows, 'Channel 1 (i32)')).toBe('-3');
  });

  it('counts the neurons of a shard from where the shard starts in the space', () => {
    // The second half of the 5 × 2 space: record 2 of the part is neuron 7.
    const part: Replica = { ...REPLICA, shard: 1, shardCount: 2, firstNode: 5, nodeCount: 5 };
    const rows = describeRecord(part, Section.Neurons, 2, [3, ...new Array(16).fill(0)]);
    expect(value(rows, 'Neuron index')).toBe('7');
    expect(value(rows, 'Record in this part')).toBe('2 of shard 1 on fra');
    expect(value(rows, 'Position (from the index)')).toBe('(2, 1)');
    // The file holds only the part: offsets count its own records.
    expect(value(rows, 'File offset')).toBe(String(80 + 2 * 17));

    // Record 4 of the part's synapses is synapse 1 of its neuron 1, which is neuron 6.
    const record = [1, 4, 0, 1, 0, 0, 0, 0, 0, 0, 0, 1, 2, 3, 4, 5];
    const synapse = describeRecord(part, Section.Synapses, 4, record);
    expect(value(synapse, 'Synapse index')).toBe('19');
    expect(synapse.find(row => row.label.startsWith('From'))?.neuronIndex).toBe(6);
    expect(value(synapse, 'File offset')).toBe(String(80 + 5 * 17 + 4 * 16));
  });
});
