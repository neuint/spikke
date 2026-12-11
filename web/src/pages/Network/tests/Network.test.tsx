import { setReplicaName } from '@core/store';
import { renderWithProviders } from '@testing';
import { act, screen } from '@testing-library/react';
import { Network } from '../Network.page';

describe('Network page', () => {
  // jsdom has no canvas; the page is tested for what it says, not what it draws.
  beforeEach(() => {
    vi.spyOn(HTMLCanvasElement.prototype, 'getContext').mockReturnValue(null);
  });
  afterEach(() => {
    vi.restoreAllMocks();
  });

  it('shows the whole network of the chosen part, from every machine that holds some', async () => {
    renderWithProviders(<Network />);
    const title = 'network a11c · 5 × 5 × 3 × 3 × 2 × 2 space · 2 of 2 shards, on fra, iad';
    expect(await screen.findByText(title)).toBeInTheDocument();
    expect(screen.getByText(/900 neurons, all drawn/)).toBeInTheDocument();
    expect(screen.queryByText(/can't be reached/)).not.toBeInTheDocument();
  });

  it('says which shard is missing when a machine does not answer', async () => {
    const { store } = renderWithProviders(<Network />);
    act(() => {
      store.dispatch(setReplicaName('iad/cortex.2of3.bin'));
    });
    const title = 'network c027e8 · 8 × 8 × 6 space · 2 of 3 shards, on fra, iad';
    expect(await screen.findByText(title)).toBeInTheDocument();
    expect(screen.getByText("Part of this network can't be reached")).toBeInTheDocument();
    expect(screen.getByText(/No reachable machine holds shard 1 of 3/)).toBeInTheDocument();
  });
});
