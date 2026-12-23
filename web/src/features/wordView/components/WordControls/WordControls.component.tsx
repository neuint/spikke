import { Section } from '@domain/record';
import { Button, Input, Tabs } from '@ds';
import { type FC, useState } from 'react';
import { SECTION_LABELS } from '../../constants';
import * as styles from './WordControls.css';

export type WordControlsProps = {
  section: Section;
  /** Nodes in the network: the largest that can be gone to is one less. */
  nodes: number;
  onSection: (section: Section) => void;
  /** Asks for the list to start at the first word of node `node`. */
  onNode: (node: number) => void;
};

const SECTIONS = Object.values(Section).map(section => ({
  id: section,
  label: SECTION_LABELS[section],
}));

/** Which section the words are of, and a node to go to in it. */
export const WordControls: FC<WordControlsProps> = ({ section, nodes, onSection, onNode }) => {
  const [node, setNode] = useState('0');
  const wanted = Number(node);
  const valid = node.trim() !== '' && Number.isInteger(wanted) && wanted >= 0 && wanted < nodes;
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
          if (valid) onNode(wanted);
        }}>
        <Input
          className={styles.number}
          size="small"
          label="Node"
          inputType="number"
          min={0}
          max={Math.max(0, nodes - 1)}
          value={node}
          onChange={setNode}
        />
        <Button size="small" variant="bordered" disabled={!valid} onClick={() => onNode(wanted)}>
          Go to its words
        </Button>
      </form>
    </div>
  );
};
