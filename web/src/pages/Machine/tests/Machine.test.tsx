import { renderWithProviders } from '@testing';
import { fireEvent, screen, within } from '@testing-library/react';
import { Machine } from '../Machine.page';

describe('Machine page', () => {
  it('lists the replicas of the example data with their peers', async () => {
    renderWithProviders(<Machine />);
    expect(await screen.findByText('net.0of2.bin')).toBeInTheDocument();
    expect(screen.getAllByText('old.bin')).toHaveLength(2);
    expect(await screen.findByText('Peers of 0a')).toBeInTheDocument();
    expect(await screen.findByText('0b')).toBeInTheDocument();
  });

  it('shows every machine and whether it answers', async () => {
    renderWithProviders(<Machine />);
    expect(await screen.findByText('iad.example.net:7701')).toBeInTheDocument();
    expect(screen.getByText('this machine')).toBeInTheDocument();
    expect(screen.getByText('sgp.example.net:7701: connection refused')).toBeInTheDocument();
  });

  it('puts the parts on different machines together as networks', async () => {
    renderWithProviders(<Machine />);
    // Two parts on two machines make the whole running network.
    const whole = (await screen.findByText('a11c')).closest('tr') as HTMLElement;
    expect(within(whole).getByText('fra, iad')).toBeInTheDocument();
    expect(within(whole).getByText('all 2')).toBeInTheDocument();
    // The middle part of the other network is on the machine that doesn't answer.
    const partial = screen.getByText('c027e8').closest('tr') as HTMLElement;
    expect(within(partial).getByText('2 of 3 · missing 1')).toBeInTheDocument();
    // Picking a network picks its first part.
    fireEvent.click(screen.getByText('c027e8'));
    expect(await screen.findByText('Peers of cortex.0of3.bin')).toBeInTheDocument();
  });

  it('shows what happened in the chosen run and its traffic by the minute', async () => {
    renderWithProviders(<Machine />);
    expect(await screen.findByText('Events of 0a')).toBeInTheDocument();
    expect(await screen.findByText('wrote net.0of2.bin at tick 8192')).toBeInTheDocument();
    expect(screen.getAllByText('warning')).toHaveLength(2);
    expect(await screen.findByText('The last 3 h, a point a minute')).toBeInTheDocument();
    // A file nobody runs has neither.
    fireEvent.click(screen.getAllByText('old.bin')[0]);
    expect(await screen.findByText(/No events/)).toBeInTheDocument();
    expect(await screen.findByText(/No history yet/)).toBeInTheDocument();
  });
});
