import { Button, Table, type TableColumn } from '@ds';
import type { FC } from 'react';
import type { DescriptionRow } from '../../utils/describeRecord';

export type RecordDetailProps = {
  rows: DescriptionRow[];
  onOpenNode: (index: number) => void;
};

/** The decoded fields of one record; rows that name a node can be followed. */
export const RecordDetail: FC<RecordDetailProps> = ({ rows, onOpenNode }) => {
  const columns: TableColumn<DescriptionRow>[] = [
    { key: 'label', title: 'Field' },
    {
      key: 'value',
      title: 'Value',
      render: row => {
        const node = row.nodeIndex;
        if (node === undefined) return row.value;
        return (
          <Button size="small" variant="ghost" type="highlight" onClick={() => onOpenNode(node)}>
            {row.value}
          </Button>
        );
      },
    },
  ];
  return <Table columns={columns} data={rows} rowKey={row => row.label} />;
};
