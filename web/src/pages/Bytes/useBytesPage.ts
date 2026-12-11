import { useAppDispatch, useAppSelector } from '@core';
import { partHolding } from '@domain/network';
import { recordBytes, recordFields, Section, splitRecords } from '@domain/record';
import { type Replica, replicaKey } from '@domain/replica';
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
import { errorMessage } from '@shared/utils';
import { useMemo } from 'react';

/** What the records on the page are read from: the file, and the part of the network it is. */
function titleOf(replica: Replica): string {
  if (replica.shardCount <= 1) return replica.name;
  const end = replica.firstNode + replica.nodeCount;
  return `${replica.name} on ${replica.machine} · shard ${replica.shard} of ${replica.shardCount}, neurons ${replica.firstNode}–${end - 1}`;
}

export function useBytesPage() {
  const dispatch = useAppDispatch();
  const { section, first, count, selected } = useAppSelector(selectByteInspector);
  const { replica, network, select } = useSelectedReplica();
  const channels = replica?.channels ?? 1;
  // A synapse stores a coordinate for each dimension of the space, so its size follows from them.
  const dimensions = replica?.sizes.length ?? 1;
  const size = recordBytes(section, channels, dimensions);

  const {
    currentData: bytes = [],
    isFetching,
    error,
  } = useGetBytesQuery(
    { machine: replica?.machine ?? '', replicaName: replica?.name ?? '', section, first, count },
    { skip: !replica },
  );
  const records = useMemo(() => splitRecords(bytes, size), [bytes, size]);
  const fields = useMemo(
    () => recordFields(section, channels, dimensions),
    [section, channels, dimensions],
  );

  const selectedRecord = selected === null ? undefined : records[selected - first];
  const rows =
    replica && selected !== null && selectedRecord
      ? describeRecord(replica, section, selected, selectedRecord)
      : [];

  return {
    replica,
    title: replica ? titleOf(replica) : '',
    section,
    first,
    count,
    selected,
    records,
    fields,
    rows,
    size,
    isFetching,
    // A file that can't be read at all, or this request refused (a file has no outputs).
    problem: replica?.error ?? errorMessage(error),
    onSection: (next: Section) => dispatch(setSection(next)),
    onRange: (range: { first: number; count: number }) => dispatch(setRange(range)),
    onSelect: (index: number) => dispatch(selectRecord(index)),
    // A neuron is named by its place in the whole network: it is opened in the part that holds
    // it, which may be another file on another machine. A neuron nobody holds can't be opened.
    onOpenNeuron: (neuron: number) => {
      const part = network ? partHolding(network, neuron) : replica;
      if (!part) return;
      if (replica && replicaKey(part) !== replicaKey(replica)) select(replicaKey(part));
      dispatch(openRecord({ section: Section.Neurons, index: neuron - part.firstNode }));
    },
  };
}
