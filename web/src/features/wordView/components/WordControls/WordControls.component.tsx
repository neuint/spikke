import { Section } from '@domain/record';
import { Button, Input, Tabs } from '@ds';
import { type FC, useState } from 'react';
import { SECTION_LABELS } from '../../constants';
import * as styles from './WordControls.css';

export type WordControlsProps = {
  section: Section;
  /** Neurons in the network: the largest that can be gone to is one less. */
  neurons: number;
  onSection: (section: Section) => void;
  /** Asks for the list to start at the first word of neuron `neuron`. */
  onNeuron: (neuron: number) => void;
};

const SECTIONS = Object.values(Section).map(section => ({
  id: section,
  label: SECTION_LABELS[section],
}));

/** Which section the words are of, and a neuron to go to in it. */
export const WordControls: FC<WordControlsProps> = ({ section, neurons, onSection, onNeuron }) => {
  const [neuron, setNeuron] = useState('0');
  const wanted = Number(neuron);
  const valid = neuron.trim() !== '' && Number.isInteger(wanted) && wanted >= 0 && wanted < neurons;
  return (
    <div className={styles.controls}>
      <Tabs
        items={SECTIONS}
        value={section}
        onChange={id => onSection(id as Section)}
        aria-label="Section"
      />
      <form
        className={styles.jump}
        onSubmit={event => {
          event.preventDefault();
          if (valid) onNeuron(wanted);
        }}>
        <Input
          className={styles.number}
          size="small"
          label="Neuron"
          inputType="number"
          min={0}
          max={Math.max(0, neurons - 1)}
          value={neuron}
          onChange={setNeuron}
        />
        <Button size="small" variant="bordered" disabled={!valid} onClick={() => onNeuron(wanted)}>
          Go to its words
        </Button>
      </form>
    </div>
  );
};
