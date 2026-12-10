import { renderWithProviders } from '@testing';
import { fireEvent, screen } from '@testing-library/react';
import { Bytes } from '../Bytes.page';

describe('Bytes page', () => {
  it('shows neuron records and decodes the selected one', async () => {
    renderWithProviders(<Bytes />);
    expect(await screen.findByText(/32 records × 17 bytes/)).toBeInTheDocument();
    expect(screen.getByText('Position (from the index)')).toBeInTheDocument();
    expect(screen.getByText('(0, 0, 0, 0, 0)')).toBeInTheDocument();
  });

  it('switches to synapses and follows "to" to a neuron', async () => {
    renderWithProviders(<Bytes />);
    await screen.findByText(/32 records × 17 bytes/);
    fireEvent.click(screen.getByRole('tab', { name: 'Synapses' }));
    expect(await screen.findByText(/32 records × 16 bytes/)).toBeInTheDocument();
    const to = screen.getByText('To').closest('tr')?.querySelector('button');
    expect(to).toBeTruthy();
    fireEvent.click(to as HTMLButtonElement);
    expect(await screen.findByText(/records × 17 bytes/)).toBeInTheDocument();
    expect(screen.getByText('Neuron index')).toBeInTheDocument();
  });
});
