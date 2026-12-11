import { type Replica, ReplicaState } from '@domain/replica';
import { fireEvent, render, screen } from '@testing-library/react';
import { ReplicaTable } from '../ReplicaTable.component';

const REPLICA: Replica = {
  name: '0a',
  machine: 'fra',
  network: '00000000000000ab',
  shard: 0,
  shardCount: 2,
  firstNode: 0,
  nodeCount: 500,
  file: 'net.0of2.bin',
  tier: 'gpu',
  adapter: 'test adapter',
  tick: 1234,
  state: ReplicaState.AtBarrier,
  running: true,
  sizes: [7, 11, 13],
  edgesPerNode: 3,
  channels: 1,
  error: null,
};

describe('ReplicaTable', () => {
  it('shows a replica and reports the one that is picked', () => {
    const onSelect = vi.fn();
    render(<ReplicaTable replicas={[REPLICA]} onSelect={onSelect} />);
    expect(screen.getByText('net.0of2.bin')).toBeInTheDocument();
    expect(screen.getByText('7 × 11 × 13')).toBeInTheDocument();
    expect(screen.getByText('at the barrier')).toBeInTheDocument();
    fireEvent.click(screen.getByText('0a'));
    expect(screen.getByText('fra')).toBeInTheDocument();
    expect(screen.getByText('ab · 0 of 2')).toBeInTheDocument();
    expect(onSelect).toHaveBeenCalledWith('fra/0a');
  });

  it('shows why a file cannot be read instead of its state', () => {
    const broken = {
      ...REPLICA,
      sizes: [],
      shardCount: 0,
      error: 'g.bin: the last write was interrupted',
    };
    render(<ReplicaTable replicas={[broken]} onSelect={vi.fn()} />);
    expect(screen.getByText('g.bin: the last write was interrupted')).toBeInTheDocument();
    expect(screen.queryByText('at the barrier')).not.toBeInTheDocument();
  });
});
