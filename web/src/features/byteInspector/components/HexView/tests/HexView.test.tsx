import { FieldKind } from '@domain/record';
import { fireEvent, render, screen } from '@testing-library/react';
import { HexView } from '../HexView.component';

const FIELDS = [
  { kind: FieldKind.Version, from: 0, to: 1 },
  { kind: FieldKind.Info, from: 1, to: 3 },
];

describe('HexView', () => {
  it('prints each field of each record as hex and reports clicks by record index', () => {
    const onSelect = vi.fn();
    render(
      <HexView
        records={[
          [1, 0xab, 0xcd],
          [2, 0, 0xff],
        ]}
        first={40}
        fields={FIELDS}
        selected={40}
        onSelect={onSelect}
      />,
    );
    expect(screen.getByText('ab cd')).toBeInTheDocument();
    expect(screen.getByText('00 ff')).toBeInTheDocument();
    fireEvent.click(screen.getByText('000041'));
    expect(onSelect).toHaveBeenCalledWith(41);
  });
});
