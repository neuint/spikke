import { Button, Table, type TableColumn } from '@ds';
import type { FC } from 'react';
import type { DescriptionRow } from '../../utils/describeRecord';

export type RecordDetailProps = {
  rows: DescriptionRow[];
  onOpenNeuron: (index: number) => void;
};

/** The decoded fields of one record; rows that name a neuron can be followed. */
export const RecordDetail: FC<RecordDetailProps> = ({ rows, onOpenNeuron }) => {
  const columns: TableColumn<DescriptionRow>[] = [
    { key: 'label', title: 'Field' },
    {
      key: 'value',
      title: 'Value',
      render: row => {
        const neuron = row.neuronIndex;
        if (neuron === undefined) return row.value;
        return (
          <Button
            size="small"
            variant="ghost"
            type="highlight"
            onClick={() => onOpenNeuron(neuron)}>
            {row.value}
          </Button>
        );
      },
    },
  ];
  return <Table columns={columns} data={rows} rowKey={row => row.label} />;
};
