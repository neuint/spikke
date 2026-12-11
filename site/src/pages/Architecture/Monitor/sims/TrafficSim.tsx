import { useState } from 'react';
import { Code, Lab, Soft, useInterval } from '../../../../components';
import { Badge, Table, type TableColumn } from '../../../../ds';

type Replica = {
  name: string;
  file: string;
  tier: string;
  tick: number;
  state: string;
  running: boolean;
  /** Typical traffic, MiB/s. */
  base: number;
  in: number[];
  out: number[];
};
type Peer = { name: string; where: string; share: number; lag: number };

const HISTORY = 30;
const PEERS: Peer[] = [
  { name: '0b', where: 'Virginia', share: 0.34, lag: 0.09 },
  { name: '0c', where: 'Singapore · partner', share: 0.22, lag: 0.31 },
  { name: '1a', where: 'this machine', share: 0.2, lag: 0.0 },
  { name: '1b', where: 'Virginia', share: 0.14, lag: 0.1 },
  { name: '1c', where: 'Singapore · partner', share: 0.1, lag: 0.33 },
];
const wave = () => 0.75 + 0.5 * Math.random();
const rate = (value: number) => (value < 0.005 ? '0' : `${value.toFixed(2)} MiB/s`);

function start(): Replica[] {
  const replica = (
    name: string,
    file: string,
    tier: string,
    tick: number,
    running: boolean,
    base: number,
  ) => ({
    name,
    file,
    tier,
    tick,
    state: running ? 'computing' : 'not running',
    running,
    base,
    in: Array.from({ length: HISTORY }, () => base * wave()),
    out: Array.from({ length: HISTORY }, () => base * 0.9 * wave()),
  });
  return [
    replica('0a', 'net.0of2.bin', 'gpu · Apple M2 Max', 18233, true, 4.2),
    replica('1a', 'net.1of2.bin', 'file · Apple M2 Max', 18233, true, 2.7),
    replica('—', 'old.bin', '—', 9000, false, 0),
  ];
}

/** One more second of made-up numbers. */
function sample(replicas: Replica[]): Replica[] {
  return replicas.map(replica => ({
    ...replica,
    in: [...replica.in.slice(1), replica.base * wave()],
    out: [...replica.out.slice(1), replica.base * 0.9 * wave()],
    tick: replica.running ? replica.tick + 3 : replica.tick,
    state: !replica.running
      ? replica.state
      : Math.random() < 0.6
        ? 'computing'
        : Math.random() < 0.7
          ? 'voted'
          : 'stopped · catching up',
  }));
}

function Spark({ replica }: { replica: Replica }) {
  const max = Math.max(0.1, replica.base * 1.4);
  const points = (values: number[]) =>
    values
      .map(
        (v, i) => `${((i * 120) / (HISTORY - 1)).toFixed(1)},${(24 - (22 * v) / max).toFixed(1)}`,
      )
      .join(' ');
  return (
    <svg
      className="spark"
      viewBox="0 0 120 26"
      role="img"
      aria-label="Traffic of the last 30 seconds">
      <polyline className="in" points={points(replica.in)} />
      <polyline className="out" points={points(replica.out)} />
    </svg>
  );
}

/** A prototype of the machine screen: replicas with made-up traffic, and the peers of one. */
export function TrafficSim() {
  const [replicas, setReplicas] = useState(start);
  const [selected, setSelected] = useState('0a');
  useInterval(() => setReplicas(sample), 1000, true);
  const chosen = replicas.find(replica => replica.name === selected) ?? replicas[0];
  const last = HISTORY - 1;

  const columns: TableColumn<Replica>[] = [
    { key: 'name', title: 'Replica', render: row => <b>{row.name}</b> },
    { key: 'file', title: 'File', render: row => <Code>{row.file}</Code> },
    { key: 'tier', title: 'Tier · adapter' },
    { key: 'tick', title: 'Tick', align: 'right', render: row => row.tick.toLocaleString('en') },
    {
      key: 'state',
      title: 'State',
      render: row => <Badge type={row.running ? 'primary' : 'secondary'}>{row.state}</Badge>,
    },
    {
      key: 'in',
      title: 'In',
      align: 'right',
      render: row => <span className="c-in">{rate(row.in[last])}</span>,
    },
    {
      key: 'out',
      title: 'Out',
      align: 'right',
      render: row => <span className="c-out">{rate(row.out[last])}</span>,
    },
    { key: 'history', title: 'Last 30 s', render: row => <Spark replica={row} /> },
  ];
  const sameGroup = (peer: Peer) => peer.name[0] === chosen.name[0];
  const peerColumns: TableColumn<Peer>[] = [
    { key: 'name', title: 'Peer', render: row => <b>{row.name}</b> },
    { key: 'where', title: 'Where' },
    {
      key: 'in',
      title: 'In',
      align: 'right',
      render: row => <span className="c-in">{rate(chosen.in[last] * row.share)}</span>,
    },
    {
      key: 'out',
      title: 'Out',
      align: 'right',
      render: row => <span className="c-out">{rate(chosen.out[last] * row.share)}</span>,
    },
    { key: 'vote', title: 'VOTE', align: 'right', render: row => (sameGroup(row) ? '1 %' : '2 %') },
    {
      key: 'batch',
      title: 'BATCH',
      align: 'right',
      render: row => (sameGroup(row) ? '0 %' : '98 %'),
    },
    {
      key: 'delta',
      title: 'DELTA',
      align: 'right',
      render: row => (sameGroup(row) ? '99 %' : '0 %'),
    },
    {
      key: 'heard',
      title: 'Last heard',
      align: 'right',
      render: row => `${(row.lag + Math.random() * 0.05).toFixed(2)} s ago`,
    },
  ];
  return (
    <Lab title="Try it: the machine screen">
      <Table
        columns={columns}
        data={replicas}
        rowKey={row => row.file}
        onRowClick={row => setSelected(row.name)}
        selectedKey={chosen.file}
        type="secondary"
      />
      <Soft>
        {chosen.running
          ? `Peers of ${chosen.name}. In is green, out is yellow. Message columns show the split of this replica's traffic with the peer.`
          : `${chosen.file} is not held by a replica: no traffic. Its neurons and synapses can still be opened on the other two screens.`}
      </Soft>
      {chosen.running && (
        <Table
          columns={peerColumns}
          data={PEERS.filter(peer => peer.name !== chosen.name)}
          rowKey={row => row.name}
          type="secondary"
        />
      )}
    </Lab>
  );
}
