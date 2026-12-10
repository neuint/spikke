import { useAppDispatch, useAppSelector } from '@core';
import { recordBytes, recordFields, Section, splitRecords } from '@domain/record';
import {
  describeRecord,
  openRecord,
  selectByteInspector,
  selectRecord,
  setRange,
  setSection,
} from '@features/byteInspector';
import { useSelectedReplica } from '@features/listReplicas';
import { useGetBytesQuery } from '@features/readBytes';
import { useMemo } from 'react';

export function useBytesPage() {
  const dispatch = useAppDispatch();
  const { section, first, count, selected } = useAppSelector(selectByteInspector);
  const { replica } = useSelectedReplica();
  const channels = replica?.channels ?? 1;
  const size = recordBytes(section, channels);

  const { data: bytes = [], isFetching } = useGetBytesQuery(
    { replicaName: replica?.name ?? '', section, first, count },
    { skip: !replica },
  );
  const records = useMemo(() => splitRecords(bytes, size), [bytes, size]);
  const fields = useMemo(() => recordFields(section, channels), [section, channels]);

  const selectedRecord = selected === null ? undefined : records[selected - first];
  const rows =
    replica && selected !== null && selectedRecord
      ? describeRecord(replica, section, selected, selectedRecord)
      : [];

  return {
    replica,
    section,
    first,
    count,
    selected,
    records,
    fields,
    rows,
    size,
    isFetching,
    onSection: (next: Section) => dispatch(setSection(next)),
    onRange: (range: { first: number; count: number }) => dispatch(setRange(range)),
    onSelect: (index: number) => dispatch(selectRecord(index)),
    onOpenNeuron: (index: number) => dispatch(openRecord({ section: Section.Neurons, index })),
  };
}
