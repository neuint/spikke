import { type Replica, ReplicaState } from '@domain/replica';
import { fireEvent, render, screen } from '@testing-library/react';
import { ReplicaTable } from '../ReplicaTable.component';

const REPLICA: Replica = {
  name: '0a',
  shard: 0,
  file: 'net.0of2.bin',
  tier: 'gpu',
  adapter: 'test adapter',
  tick: 1234,
  state: ReplicaState.Voted,
  running: true,
  sizes: [7, 11, 13],
  edgesPerNode: 3,
  channels: 1,
};

describe('ReplicaTable', () => {
  it('shows a replica and reports the one that is picked', () => {
    const onSelect = vi.fn();
    render(<ReplicaTable replicas={[REPLICA]} onSelect={onSelect} />);
    expect(screen.getByText('net.0of2.bin')).toBeInTheDocument();
    expect(screen.getByText('7 × 11 × 13')).toBeInTheDocument();
    expect(screen.getByText('voted')).toBeInTheDocument();
    fireEvent.click(screen.getByText('0a'));
    expect(onSelect).toHaveBeenCalledWith('0a');
  });
});
