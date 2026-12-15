import { renderWithProviders } from '@testing';
import { fireEvent, screen } from '@testing-library/react';
import { Bytes } from '../Bytes.page';

describe('Bytes page', () => {
  it('shows neuron records and decodes the selected one', async () => {
    renderWithProviders(<Bytes />);
    expect(await screen.findByText(/32 records × 17 bytes/)).toBeInTheDocument();
    expect(screen.getByText('Position (from the index)')).toBeInTheDocument();
    expect(screen.getByText('(0, 0, 0, 0, 0, 0)')).toBeInTheDocument();
  });

  it('switches to synapses and follows "to" to a neuron', async () => {
    renderWithProviders(<Bytes />);
    await screen.findByText(/32 records × 17 bytes/);
    fireEvent.click(screen.getByRole('tab', { name: 'Synapses' }));
    expect(await screen.findByText(/32 records × 18 bytes/)).toBeInTheDocument();
    const to = screen.getByText('To').closest('tr')?.querySelector('button');
    expect(to).toBeTruthy();
    fireEvent.click(to as HTMLButtonElement);
    expect(await screen.findByText(/records × 17 bytes/)).toBeInTheDocument();
    expect(await screen.findByText('Neuron index')).toBeInTheDocument();
  });

  it('opens a neuron of another part in the file on the machine that holds it', async () => {
    const { store } = renderWithProviders(<Bytes />);
    // The example network is in parts of different sizes: the first (0a on fra) holds neurons
    // 0–599, the second the 300 that are left.
    expect(await screen.findByText(/0a on fra · shard 0 of 2, neurons 0–599/)).toBeInTheDocument();
    fireEvent.click(screen.getByRole('tab', { name: 'Synapses' }));
    await screen.findByText(/32 records × 18 bytes/);
    // Find a synapse that leads into the other part, and follow it.
    let followed: number | null = null;
    const rows = screen.getAllByRole('button').filter(row => /^\d{6}/.test(row.textContent ?? ''));
    for (const row of rows) {
      fireEvent.click(row);
      const to = screen.getByText('To').closest('tr');
      const target = Number(/neuron (\d+)/.exec(to?.textContent ?? '')?.[1] ?? -1);
      if (target >= 600) {
        followed = target;
        fireEvent.click(to?.querySelector('button') as HTMLButtonElement);
        break;
      }
    }
    expect(followed).not.toBeNull();
    expect(
      await screen.findByText(/1a on iad · shard 1 of 2, neurons 600–899/),
    ).toBeInTheDocument();
    expect(store.getState().selection.replicaName).toBe('iad/1a');
    // The neuron keeps its number in the network; in the part it is a record further down.
    expect(await screen.findByText(String(followed))).toBeInTheDocument();
    const within = `${(followed ?? 0) - 600} of shard 1 on iad`;
    expect(await screen.findByText(within)).toBeInTheDocument();
  });
});
