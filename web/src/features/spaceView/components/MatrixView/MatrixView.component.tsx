import type { ProjectionMatrix } from '@domain/space';
import { Text } from '@ds';
import type { FC } from 'react';

export type MatrixViewProps = {
  matrix: ProjectionMatrix;
  dimensions: number;
};

/** The projection matrix as numbers, so a picture can be read back to coordinates. */
export const MatrixView: FC<MatrixViewProps> = ({ matrix, dimensions }) => {
  const columns = Math.max(3, dimensions);
  const rows = matrix.map(row =>
    row
      .slice(0, columns)
      .map(value => value.toFixed(2).padStart(6))
      .join(''),
  );
  return (
    <Text as="pre" variant="code" type="secondary" typing={false}>
      {`P =\n${rows.join('\n')}`}
    </Text>
  );
};
