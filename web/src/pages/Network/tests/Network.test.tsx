import { setReplicaName } from '@core/store';
import { renderWithProviders } from '@testing';
import { act, fireEvent, screen, waitFor } from '@testing-library/react';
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

  it('shows the network as its words, only those in view, and follows the scroll bar', async () => {
    renderWithProviders(<Network />);
    fireEvent.click(await screen.findByRole('button', { name: 'As words' }));
    // 900 neurons of 17 bytes are 3825 words; the list draws the 21 that fit.
    expect(
      await screen.findByText(/^3,825 words of 4 bytes: the neurons of 900 neurons/),
    ).toBeInTheDocument();
    expect(await screen.findByText('neurons 0–1')).toBeInTheDocument();
    const list = screen.getByTestId('word-list');
    expect(list.querySelectorAll('button')).toHaveLength(21);
    expect(screen.getByText('000000')).toBeInTheDocument();
    expect(screen.queryByText('000030')).not.toBeInTheDocument();

    // Scrolled to row 1000: other rows, read from another range of records.
    list.scrollTop = 24 * 1000;
    fireEvent.scroll(list);
    expect(await screen.findByText('001000')).toBeInTheDocument();
    expect(screen.queryByText('000000')).not.toBeInTheDocument();
    // Word 1000 is bytes 4000..4004: the end of neuron 235.
    await waitFor(() => expect(screen.getAllByText('neuron 235').length).toBeGreaterThan(0));
    expect(list.querySelectorAll('button')).toHaveLength(21);

    // A click on a word selects its neuron; another section starts at that neuron's words.
    fireEvent.click(screen.getAllByText('neuron 235')[0]);
    fireEvent.click(screen.getByRole('tab', { name: 'Synapses' }));
    // Synapse 0 of neuron 235 is record 705 of 18 bytes: word 3172.
    expect(await screen.findByText('003172')).toBeInTheDocument();
    await waitFor(() => expect(screen.getAllByText(/of neuron 235/).length).toBeGreaterThan(0));

    // And back to the space.
    fireEvent.click(screen.getByRole('button', { name: 'In its space' }));
    expect(screen.queryByTestId('word-list')).not.toBeInTheDocument();
    expect(screen.getByText(/^Neuron 235 at/)).toBeInTheDocument();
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
