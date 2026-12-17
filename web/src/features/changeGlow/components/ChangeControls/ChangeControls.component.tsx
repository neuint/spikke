import { Button, ButtonGroup, Checkbox, Text } from '@ds';
import type { FC } from 'react';
import { NEURON_INFO_BYTES_SHOWN, SYNAPSE_INFO_BYTES_SHOWN } from '../../constants';
import * as styles from './ChangeControls.css';
import type { ChangeControlsProps } from './ChangeControls.props';

const range = (count: number) => Array.from({ length: count }, (_, byte) => byte);

type Tone = 'primary' | 'highlight';

type ByteRowProps = {
  title: string;
  /** The colour the row's changes glow in, which its boxes are drawn in too. */
  tone: Tone;
  count: number;
  on: number[];
  onByte: (byte: number) => void;
  onBytes: (bytes: number[]) => void;
};

const ByteRow: FC<ByteRowProps> = ({ title, tone, count, on, onByte, onBytes }) => (
  <>
    <Text as="span" typing={false} className={styles.label}>
      {title}
    </Text>
    <ButtonGroup>
      <Button size="small" variant="ghost" onClick={() => onBytes(range(count))}>
        All
      </Button>
      <Button size="small" variant="ghost" onClick={() => onBytes([])}>
        None
      </Button>
    </ButtonGroup>
    {range(count).map(byte => (
      <Checkbox
        key={byte}
        type={tone}
        checked={on.includes(byte)}
        onChange={() => onByte(byte)}
        aria-label={`${title} byte ${byte}`}>
        {byte}
      </Checkbox>
    ))}
  </>
);

/**
 * Which changes glow in the space: info bytes of the neurons (green dots), of the synapses (cyan
 * lines), and synapses that lead somewhere else (yellow lines).
 */
export const ChangeControls: FC<ChangeControlsProps> = ({
  state,
  status,
  onNeuronByte,
  onSynapseByte,
  onNeuronBytes,
  onSynapseBytes,
  onTo,
}) => (
  <div className={styles.controls}>
    <div className={styles.row}>
      <ByteRow
        title="Neuron info"
        tone="primary"
        count={NEURON_INFO_BYTES_SHOWN}
        on={state.neuronBytes}
        onByte={onNeuronByte}
        onBytes={onNeuronBytes}
      />
    </div>
    <div className={styles.row}>
      <ByteRow
        title="Synapse info"
        tone="highlight"
        count={SYNAPSE_INFO_BYTES_SHOWN}
        on={state.synapseBytes}
        onByte={onSynapseByte}
        onBytes={onSynapseBytes}
      />
      <Checkbox type="warning" checked={state.to} onChange={onTo} aria-label="Synapse to">
        to
      </Checkbox>
    </div>
    {status && (
      <Text as="p" typing={false} className={styles.status}>
        {status}
      </Text>
    )}
  </div>
);
