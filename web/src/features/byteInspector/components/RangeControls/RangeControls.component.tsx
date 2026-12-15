import { Section } from '@domain/record';
import { Input, Tabs } from '@ds';
import type { FC } from 'react';
import { SECTION_LABELS } from '../../constants';
import * as styles from './RangeControls.css';

export type RangeControlsProps = {
  section: Section;
  first: number;
  count: number;
  onSection: (section: Section) => void;
  onRange: (range: { first: number; count: number }) => void;
};

const SECTIONS = Object.values(Section).map(section => ({
  id: section,
  label: SECTION_LABELS[section],
}));

/** Which section and which records to show. */
export const RangeControls: FC<RangeControlsProps> = ({
  section,
  first,
  count,
  onSection,
  onRange,
}) => (
  <div className={styles.controls}>
    <Tabs
      items={SECTIONS}
      value={section}
      onChange={id => onSection(id as Section)}
      aria-label="Section"
    />
    <div className={styles.range}>
      <Input
        className={styles.number}
        size="small"
        label="First record"
        inputType="number"
        min={0}
        value={String(first)}
        onChange={value => onRange({ first: Number(value), count })}
      />
      <Input
        className={styles.number}
        size="small"
        label="Records"
        inputType="number"
        min={1}
        value={String(count)}
        onChange={value => onRange({ first, count: Number(value) })}
      />
    </div>
  </div>
);
