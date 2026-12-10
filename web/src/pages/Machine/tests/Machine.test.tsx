import { renderWithProviders } from '@testing';
import { screen } from '@testing-library/react';
import { Machine } from '../Machine.page';

describe('Machine page', () => {
  it('lists the replicas of the example data with their peers', async () => {
    renderWithProviders(<Machine />);
    expect(await screen.findByText('net.0of2.bin')).toBeInTheDocument();
    expect(screen.getAllByText('old.bin')).toHaveLength(2);
    expect(await screen.findByText('Peers of 0a')).toBeInTheDocument();
    expect(await screen.findByText('0b')).toBeInTheDocument();
  });
});
