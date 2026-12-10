import type { Field } from '@domain/record';
import { toHex } from '@shared/utils';
import type { FC } from 'react';
import * as styles from './HexView.css';

export type HexViewProps = {
  /** One entry per record. */
  records: number[][];
  /** Index of `records[0]` in its section. */
  first: number;
  fields: Field[];
  selected: number | null;
  onSelect: (index: number) => void;
};

/** Records as hex, one per line, each field in its own colour. */
export const HexView: FC<HexViewProps> = ({ records, first, fields, selected, onSelect }) => (
  <div className={styles.view}>
    {records.map((record, offset) => {
      const index = first + offset;
      return (
        <button
          key={index}
          type="button"
          className={styles.row}
          data-selected={index === selected}
          onClick={() => onSelect(index)}>
          <span className={styles.address}>{String(index).padStart(6, '0')}</span>
          {fields.map(field => (
            <span key={field.from} className={styles.fieldKind[field.kind]}>
              {record.slice(field.from, field.to).map(toHex).join(' ')}
            </span>
          ))}
        </button>
      );
    })}
  </div>
);
