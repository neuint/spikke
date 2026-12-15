import {
  type Connect,
  type DestinationChange,
  headsBytes,
  NO_INDEX,
  SynapseTargets,
} from '../../../model/targets';
import type { TargetsDetail } from '../catalogue';
import type { Phase } from './animate';
import { Caption, type Drawn, plural } from './parts';

// The lists of the synapses that lead to each neuron (synapseTarget). Six neurons in a line, each
// with one synapse to the next; under each neuron its list, and under them the section of each
// file being run, byte for byte to scale: the heads, the entries, the holes moves leave, and the
// room the run keeps for the lists. The states are those of the guide's model of the section
// (model/targets.ts), so what is drawn is what the bytes would be: appends at create, a walk of
// the lists, a move, synapses added with connect, a compaction, lists that outgrow their room,
// and the view of a chunk the GPU holds.

const NODES = 6;
const SIZES = [NODES];
const X0 = 20;
const BAR_W = 860;
const nodeX = (index: number) => 95 + index * 140;

interface State {
  /** The tick the state is at, 0 for none run. */
  tick: number;
  /** The sections of the files being run, in their order. */
  files: SynapseTargets[];
  /** The room each file's run keeps for its section. */
  rooms: number[];
  /** Synapses (`source:index`) the state changed or reads. */
  hot: Set<string>;
  note: string;
  /** Neurons whose chunk's view the GPU holds, when it shows one. */
  chunk?: [first: number, count: number];
  /** The room the GPU keeps for the view of a chunk. */
  viewRoom?: number;
  stopped?: boolean;
}

const key = (source: number, index: number) => `${source}:${index}`;
const copy = (files: SynapseTargets[]) => files.map(file => file.clone());

/** The files a test runs: the whole network, two halves together, or the first half alone. */
function filesOf(detail: TargetsDetail): SynapseTargets[] {
  if (!detail.parts) return [new SynapseTargets(SIZES, NODES)];
  const halves = [new SynapseTargets(SIZES, 3, 0), new SynapseTargets(SIZES, 3, 3)];
  return detail.parts === 'alone' ? halves.slice(0, 1) : halves;
}

const holds = (file: SynapseTargets, neuron: number) =>
  neuron >= file.firstNode && neuron < file.firstNode + file.nodes;

/** Every file's lists as create builds them: each goes over the whole space by source. */
function built(detail: TargetsDetail, states?: State[]): SynapseTargets[] {
  const files = filesOf(detail);
  for (let source = 0; source < NODES; source++) {
    const to = (source + 1) % NODES;
    const file = files.find(one => holds(one, to));
    if (!file) continue;
    file.append(to - file.firstNode, source, 0);
    states?.push({
      tick: 0,
      files: copy(files),
      rooms: [],
      hot: new Set([key(source, 0)]),
      note: `create: synapse 0 of neuron ${source} leads to neuron ${to}, so the file that holds neuron ${to} appends it to its list.`,
    });
  }
  return files;
}

/** A barrier in every file being run: the moves each may apply, and the connects into it. */
function barrier(
  files: SynapseTargets[],
  detail: TargetsDetail,
  changes: DestinationChange[],
  connects: Connect[],
) {
  // A part run alone applies the changes of its own synapses only, and drops connects elsewhere.
  const ownOnly = detail.parts === 'alone';
  return files.map(file =>
    file.applyBarrier(
      changes.filter(change => !ownOnly || holds(file, change.source)),
      connects.filter(connect => holds(file, connect.to)),
    ),
  );
}

function history(detail: TargetsDetail): State[] {
  const states: State[] = [];
  const ticks = Math.max(2, Math.min(4, detail.ticks));
  if (detail.lists === 'built') {
    built(detail, states);
    return states;
  }
  const files = built(detail);
  const roomOf = (file: SynapseTargets) => 2 * file.used();
  let rooms = files.map(roomOf);
  const push = (state: Omit<State, 'files' | 'rooms'>) =>
    states.push({ ...state, files: copy(files), rooms: [...rooms] });
  if (detail.lists === 'read' || detail.lists === 'views') {
    for (let neuron = 0; neuron < NODES; neuron++) {
      const file = files.find(one => holds(one, neuron));
      if (!file) continue;
      const entries = file.entries(neuron - file.firstNode);
      const chunk: [number, number] | undefined =
        detail.lists === 'views' ? [neuron < 3 ? 0 : 3, 3] : undefined;
      push({
        tick: 1,
        hot: new Set(entries.map(entry => key(entry.source, entry.index))),
        chunk,
        note: `Neuron ${neuron} walks its list from firstIncoming: ${entries.length} entr${entries.length === 1 ? 'y' : 'ies'}${chunk ? `, in the view of neurons ${chunk[0]}–${chunk[0] + 2} the GPU holds for its chunk` : ''}.`,
      });
    }
    return states;
  }
  if (detail.lists === 'moved') {
    const moves: [number, number, string][] = [
      [0, 2, 'Synapse 0 of neuron 0 moves from neuron 1 to neuron 2'],
      [4, 1, 'Synapse 0 of neuron 4 moves from neuron 5 to neuron 1'],
    ];
    moves.forEach(([source, destination, what], k) => {
      barrier(files, detail, [{ source, index: 0, destination }], []);
      const dropped = detail.parts === 'alone' && source >= 3;
      push({
        tick: k + 1,
        hot: new Set([key(source, 0)]),
        note: dropped
          ? `${what}: a synapse of the other part, so the part run alone drops the change.`
          : `${what}: it leaves the old list, a hole, and is appended to the end of the new one.`,
      });
    });
    return states;
  }
  if (detail.lists === 'compacted') {
    for (let tick = 1; tick <= ticks; tick++) {
      const changes: DestinationChange[] = [];
      for (let source = 0; source < NODES; source++) {
        changes.push({ source, index: 0, destination: (source + tick + 1) % NODES });
      }
      const applied = barrier(files, detail, changes, []);
      const compacted = applied.some(one => one.compacted);
      push({
        tick,
        hot: new Set(changes.map(change => key(change.source, 0))),
        note: compacted
          ? `Every synapse moved again: the holes outweigh the entries, so the barrier compacts ${files.length > 1 ? 'each part on its own' : 'the lists'}, back to the length create gave.`
          : 'Every synapse moves one neuron on: a hole and an append each. The holes equal the entries: no compaction yet.',
      });
    }
    return states;
  }
  // Lists that grow: every neuron of a file run asks for a synapse in every tick (connect).
  const view = detail.lists === 'view outgrown';
  if (view) {
    // Holes as many as the entries, so no barrier compacts: the view, compact, outgrows first.
    for (const file of files) {
      for (let record = 0; record < file.nodes; record++) {
        for (const entry of file.entries(record)) {
          file.remove(record, entry.source, entry.index);
          file.append(record, entry.source, entry.index);
        }
      }
    }
    rooms = files.map(roomOf);
  }
  const viewBytes = () => files[0].view(0, 3).length;
  let viewRoom = 2 * viewBytes();
  const asking = files.flatMap(file =>
    Array.from({ length: file.nodes }, (_, r) => file.firstNode + r),
  );
  for (let tick = 1; tick <= ticks; tick++) {
    const connects = asking.map(source => ({ source, to: (source + tick) % NODES }));
    barrier(files, detail, [], connects);
    const dropped =
      detail.parts === 'alone'
        ? connects.filter(connect => !holds(files[0], connect.to)).length
        : 0;
    const outgrew = view ? viewBytes() > viewRoom : files.some((file, k) => file.used() > rooms[k]);
    push({
      tick,
      hot: new Set(connects.map(connect => key(connect.source, NO_INDEX))),
      chunk: view ? [0, 3] : undefined,
      viewRoom: view ? viewRoom : undefined,
      stopped: outgrew,
      note: outgrew
        ? `The lists outgrew the room this run planned for them${view ? ' on the GPU, in the view of neurons 0–2' : ''}: the run ends at tick ${tick}, the file whole and complete, and says to run again.`
        : `Every neuron adds a synapse (connect): an entry with index NO_INDEX at the end of its destination's list${dropped > 0 ? `; ${plural(dropped, 'connect')} into the other part dropped` : ''}.`,
    });
    if (outgrew) {
      rooms = files.map(roomOf);
      viewRoom = 2 * viewBytes();
      if (tick < ticks) {
        push({
          tick,
          hot: new Set(),
          chunk: view ? [0, 3] : undefined,
          viewRoom: view ? viewRoom : undefined,
          note: `Run again: the next run plans its room for the lists as they are, twice their length, and goes on from tick ${tick}.`,
        });
      }
    }
  }
  return states;
}

const NOTE: Record<TargetsDetail['lists'], string> = {
  built:
    'create goes over every neuron of the space in order and appends each synapse to the list of the neuron it leads to, in the file that holds that neuron.',
  read: 'In a tick every neuron walks its list (firstIncoming, incomingSource, nextIncoming); the lists stay as they are.',
  moved:
    'A synapse that leads elsewhere leaves its list at the barrier, a hole of zeros, and is appended to the end of its new one.',
  connected:
    'Every neuron adds a synapse in every tick (connect): an entry with index NO_INDEX, and no record. The lists only grow; when they outgrow the room the run planned, it stops at that tick and runs again.',
  compacted:
    'Every synapse moves in every tick, leaving a hole each. When the holes outweigh the entries, the barrier compacts the lists.',
  outgrown:
    'The lists grow at every barrier; past the room the run keeps (twice their length when it started), the run ends at that tick with the file whole, and the next run plans for them as they are.',
  'view outgrown':
    'The GPU holds only the view of a chunk, compact, with room for twice its first length. The section has room left, but the view outgrows its buffer, so the run stops there.',
  views:
    'The GPU holds only the view of the chunk it runs: its lists one after the other, with no hole, made on the host from the section.',
};

/** `text` in lines of at most `width` characters, cut between words. */
function lines(text: string, width: number): string[] {
  const out: string[] = [];
  let line = '';
  for (const word of text.split(' ')) {
    if (line && line.length + 1 + word.length > width) {
      out.push(line);
      line = word;
    } else line = line ? `${line} ${word}` : word;
  }
  if (line) out.push(line);
  return out;
}

const ABOUT: Record<TargetsDetail['lists'], string> = {
  built: 'create',
  read: 'a tick reads them',
  moved: 'moves',
  connected: 'connect',
  compacted: 'compaction',
  outgrown: 'outgrown',
  'view outgrown': 'view outgrown',
  views: 'views',
};

export function targetsPicture(detail: TargetsDetail): Drawn {
  const states = history(detail);
  const first = detail.lists === 'built' ? null : states[0];
  const start = first ?? {
    tick: 0,
    files: filesOf(detail),
    rooms: [],
    hot: new Set<string>(),
    note: '',
  };
  const split = detail.parts !== undefined;
  const phases: Phase[] = [
    {
      label: 'set-up',
      note: `The ${detail.model} model: ${detail.space}, ${plural(detail.edges, 'synapse')} a neuron${split ? (detail.parts === 'alone' ? ', a part run alone' : ', in parts run together') : ''}. Drawn here with 6 neurons of one synapse each, and the section${split ? ' of each part' : ''} to scale.`,
      seconds: 2,
    },
    {
      label: ABOUT[detail.lists],
      note: NOTE[detail.lists],
      seconds: Math.max(4, 1.2 * states.length),
    },
    { label: 'checked', note: 'What the test asserts, in the list below.', seconds: 3.2 },
  ];
  // The scale of the sections: the most bytes any state uses or keeps room for.
  let most = 1;
  for (const state of states) {
    for (const [k, file] of state.files.entries()) {
      most = Math.max(most, file.used(), state.rooms[k] ?? 0);
    }
  }
  const scale = BAR_W / most;
  return {
    phases,
    height: 326,
    label: `The incoming lists of a ${detail.space} network: ${ABOUT[detail.lists]}`,
    draw: frame => {
      const shown =
        frame.phase === 0
          ? detail.lists === 'built'
            ? start
            : states[0]
          : frame.phase === 1
            ? states[Math.min(states.length - 1, Math.floor(frame.share * states.length))]
            : states[states.length - 1];
      const state =
        frame.phase === 0 && detail.lists !== 'built'
          ? { ...shown, hot: new Set<string>(), note: '' }
          : shown;
      const barY = state.files.length > 1 ? 196 : 206;
      const barH = state.files.length > 1 ? 22 : 28;
      return (
        <>
          <Caption>{`${detail.model} · ${detail.space} · ${plural(detail.edges, 'synapse')} a neuron${state.tick > 0 ? ` · tick ${state.tick}` : ''}`}</Caption>
          {split && (
            <g>
              <line className="barrier" x1={445} y1={32} x2={445} y2={182} />
              <text className="t-vio" x={40} y={40}>
                part 0
              </text>
              <text className="t-vio" x={470} y={40}>
                part 1{detail.parts === 'alone' ? ': not in this run' : ''}
              </text>
            </g>
          )}
          {state.chunk && (
            <rect
              className="wait"
              x={nodeX(state.chunk[0]) - 60}
              y={30}
              width={140 * state.chunk[1] - 20}
              height={152}
              rx={6}
            />
          )}
          {Array.from({ length: NODES }, (_, neuron) => {
            const file = state.files.find(one => holds(one, neuron));
            const entries = file ? file.entries(neuron - file.firstNode) : [];
            const away = !file;
            return (
              <g key={neuron} opacity={away ? 0.35 : 1}>
                <circle className="n-ring" cx={nodeX(neuron)} cy={58} r={13} />
                <text className="t-mid" x={nodeX(neuron)} y={62}>
                  {neuron}
                </text>
                {entries.slice(0, 5).map((entry, row) => {
                  const connect = entry.index === NO_INDEX;
                  const hot = state.hot.has(key(entry.source, entry.index));
                  return (
                    <g key={row}>
                      <rect
                        className={hot ? 'warm' : connect ? 'vio' : 'acc'}
                        x={nodeX(neuron) - 46}
                        y={80 + row * 20}
                        width={92}
                        height={16}
                        rx={3}
                      />
                      <text className="cv-small t-mid" x={nodeX(neuron)} y={91 + row * 20}>
                        {connect
                          ? `from ${entry.source}, connect`
                          : `from ${entry.source}, #${entry.index}`}
                      </text>
                    </g>
                  );
                })}
                {entries.length > 5 && (
                  <text className="t-soft t-mid" x={nodeX(neuron)} y={190}>
                    +{entries.length - 5} more
                  </text>
                )}
                {!away && entries.length === 0 && (
                  <text className="t-soft t-mid" x={nodeX(neuron)} y={92}>
                    empty
                  </text>
                )}
              </g>
            );
          })}
          {state.files.map((file, k) => (
            <Section
              key={file.firstNode}
              file={file}
              y={barY + k * (barH + 12)}
              height={barH}
              scale={scale}
              room={state.rooms[k]}
              hot={state.hot}
              label={state.files.length > 1 ? `part ${k}` : undefined}
            />
          ))}
          {state.chunk && (
            <ViewBar
              file={state.files[0]}
              chunk={state.chunk}
              y={state.files.length > 1 ? 262 : 248}
              scale={scale}
              room={state.viewRoom}
            />
          )}
          {lines(state.note, 118).map((line, row) => (
            <text
              key={row}
              className={state.stopped ? 't-bad' : 't-soft'}
              x={X0}
              y={296 + row * 15}>
              {line}
            </text>
          ))}
        </>
      );
    },
  };
}

/** A file's section to scale: heads, entries, holes, the free pointer and the room. */
function Section({
  file,
  y,
  height,
  scale,
  room,
  hot,
  label,
}: {
  file: SynapseTargets;
  y: number;
  height: number;
  scale: number;
  room?: number;
  hot: Set<string>;
  label?: string;
}) {
  const live = new Set<number>();
  for (let record = 0; record < file.nodes; record++) {
    for (const at of file.places(record)) live.add(at);
  }
  const cells = [];
  for (let at = headsBytes(file.nodes); at < file.used(); at += file.entry) {
    const entry = file.entryAt(at);
    const isLive = live.has(at);
    const className = !isLive
      ? 'wait'
      : hot.has(key(entry.source, entry.index))
        ? 'warm'
        : entry.index === NO_INDEX
          ? 'vio'
          : 'acc';
    cells.push(
      <rect
        key={at}
        className={className}
        x={X0 + at * scale}
        y={y}
        width={Math.max(1, file.entry * scale - 1.5)}
        height={height}
        rx={2}
      />,
    );
  }
  // The bytes label goes after the entries, or after the room line when that would cross it.
  const roomX = room === undefined ? null : X0 + room * scale;
  let labelX = X0 + Math.min(file.used() * scale, BAR_W - 120) + 6;
  if (roomX !== null && roomX >= labelX - 6 && roomX < labelX + 130) labelX = roomX + 6;
  return (
    <g>
      <rect
        className="box"
        x={X0}
        y={y}
        width={Math.max(1, headsBytes(file.nodes) * scale - 1.5)}
        height={height}
        rx={2}
      />
      <text className="cv-small" x={X0 + 4} y={y + height / 2 + 3}>
        {label ? `${label}: heads` : 'heads'}
      </text>
      {cells}
      {room !== undefined && (
        <g>
          <line
            className="barrier"
            x1={X0 + room * scale}
            y1={y - 4}
            x2={X0 + room * scale}
            y2={y + height + 4}
          />
          <text className="cv-small" x={X0 + room * scale - 4} y={y - 6} textAnchor="end">
            room
          </text>
        </g>
      )}
      <text className="cv-small" x={labelX} y={y + height / 2 + 3}>
        {`${file.used()} bytes${file.holesBytes() > 0 ? `, ${file.holesBytes()} in holes` : ''}`}
      </text>
    </g>
  );
}

/** The view of a chunk's lists the GPU holds: its heads and its entries, compact. */
function ViewBar({
  file,
  chunk,
  y,
  scale,
  room,
}: {
  file: SynapseTargets;
  chunk: [number, number];
  y: number;
  scale: number;
  room?: number;
}) {
  const owner = chunk[0] - file.firstNode;
  if (owner < 0 || owner + chunk[1] > file.nodes) return null;
  const view = file.chunkView(owner, chunk[1]);
  const heads = headsBytes(chunk[1]);
  const entries = (view.used() - heads) / view.entry;
  // As in Section: the label clears the room line.
  const roomX = room === undefined ? null : X0 + room * scale;
  let labelX = X0 + Math.min(view.used() * scale, BAR_W - 260) + 6;
  if (roomX !== null && roomX >= labelX - 6 && roomX < labelX + 270) labelX = roomX + 6;
  return (
    <g>
      <rect className="box" x={X0} y={y} width={heads * scale - 1.5} height={18} rx={2} />
      {Array.from({ length: entries }, (_, k) => (
        <rect
          key={k}
          className="acc"
          x={X0 + (heads + k * view.entry) * scale}
          y={y}
          width={Math.max(1, view.entry * scale - 1.5)}
          height={18}
          rx={2}
        />
      ))}
      {room !== undefined && (
        <line
          className="barrier"
          x1={X0 + room * scale}
          y1={y - 3}
          x2={X0 + room * scale}
          y2={y + 21}
        />
      )}
      <text className="cv-small" x={labelX} y={y + 12}>
        {`GPU: the view of neurons ${chunk[0]}–${chunk[0] + chunk[1] - 1}, ${view.used()} bytes${room !== undefined ? `, room ${room}` : ''}`}
      </text>
    </g>
  );
}
