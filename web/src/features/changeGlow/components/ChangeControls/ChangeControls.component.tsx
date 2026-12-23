import { Button, ButtonGroup, Checkbox, Text } from '@ds';
import type { FC } from 'react';
import { EDGE_INFO_BYTES_SHOWN, NODE_INFO_BYTES_SHOWN } from '../../constants';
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
 * Which changes glow in the space: info bytes of the nodes (green dots), of the edges (cyan
 * lines), and edges that lead somewhere else (yellow lines).
 */
export const ChangeControls: FC<ChangeControlsProps> = ({
  state,
  status,
  onNodeByte,
  onEdgeByte,
  onNodeBytes,
  onEdgeBytes,
  onTo,
}) => (
  <div className={styles.controls}>
    <div className={styles.row}>
      <ByteRow
        title="Node info"
        tone="primary"
        count={NODE_INFO_BYTES_SHOWN}
        on={state.nodeBytes}
        onByte={onNodeByte}
        onBytes={onNodeBytes}
      />
    </div>
    <div className={styles.row}>
      <ByteRow
        title="Edge info"
        tone="highlight"
        count={EDGE_INFO_BYTES_SHOWN}
        on={state.edgeBytes}
        onByte={onEdgeByte}
        onBytes={onEdgeBytes}
      />
      <Checkbox type="warning" checked={state.to} onChange={onTo} aria-label="Edge to">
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
