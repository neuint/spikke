import { human } from '../../../model/sizes';
import { HEADER_BYTES, NODE_BYTES } from '../../../model/space';
import type { RecordsDetail } from '../catalogue';
import type { Phase } from './animate';
import { Caption, type Drawn, Packet, plural, spaceLabel, spaceOf, span } from './parts';

// The bytes of a file: its five sections, sized from the space, and the part of them the test
// looks at: the header's dimensions, the size of an edge record by the dimensions, the bytes a
// tick keeps, signals read from an input file at their tick, or the frames of a recording.

const BAR_X = 20;
const BAR_W = 860;
const BAR_Y = 40;

interface Section {
  name: string;
  bytes: bigint | null;
}

function sectionsOf(detail: RecordsDetail): Section[] {
  const space = spaceOf(detail.space);
  const single = space !== null && /^\d+(x\d+)*$/.test(detail.space.trim());
  if (!space || !single) {
    return [
      { name: 'header', bytes: HEADER_BYTES },
      { name: 'nodes', bytes: null },
      { name: 'edges', bytes: null },
      { name: 'inboxes', bytes: null },
      { name: 'lists', bytes: null },
    ];
  }
  const edges = BigInt(detail.edges);
  return [
    { name: 'header', bytes: HEADER_BYTES },
    { name: 'nodes', bytes: space.total * NODE_BYTES },
    { name: 'edges', bytes: space.total * edges * space.edge },
    // An inbox value for each channel of the model, which the file's header holds.
    { name: 'inboxes', bytes: null },
    // A new file of a whole network: the free pointer, a head per node, an entry per synapse.
    {
      name: 'lists',
      bytes: 8n + 8n * space.total + space.total * edges * (space.edge + 6n),
    },
  ];
}

const FOCUS_NOTE: Record<string, string> = {
  header:
    'The header holds the dimension count and the 64 sizes, 1 for each dimension the space does not use.',
  'edge record':
    'An edge record is a version byte, a u16 of the destination for each dimension the space uses, and 5 info bytes: 6 + 2·D bytes.',
  'sections kept byte for byte':
    'A tick in place over a file full of a byte pattern: the first info byte of every node counts the tick, and every other byte is kept.',
  inputs:
    'An input file gives signals by the tick that reads them: each is added just before that tick, and a signal past the end of the run is not read.',
  recording:
    'A recording gets a frame after every tick: the records (or outputs) of the nodes asked for.',
};

export function recordsPicture(detail: RecordsDetail): Drawn {
  const sections = sectionsOf(detail);
  const focus = detail.focus;
  const phases: Phase[] = [
    {
      label: 'set-up',
      note: `A ${detail.space} file with ${plural(detail.edges, 'edge')} per node: header, node records, edge records, inboxes and the lists of incoming synapses (synapseTarget).`,
      seconds: 2.2,
    },
    { label: focus, note: FOCUS_NOTE[focus] ?? `The test looks at the ${focus}.`, seconds: 4.4 },
    { label: 'checked', note: 'What the test asserts, in the list below.', seconds: 3.2 },
  ];
  const widths = [110, 220, 280, 130, 100];
  const lit: Record<string, number[]> = {
    header: [0],
    'edge record': [0, 2],
    'sections kept byte for byte': [1, 2, 3],
    inputs: [3],
    recording: [1],
  };

  return {
    phases,
    height: 230,
    label: `The sections of a ${detail.space} file, and its ${focus}`,
    draw: frame => {
      const share = frame.phase === 1 ? frame.share : frame.phase > 1 ? 1 : 0;
      let x = BAR_X;
      return (
        <>
          <Caption>{`${spaceLabel(detail.space)} · ${plural(detail.edges, 'edge')} per node · ${focus}`}</Caption>
          {sections.map((section, index) => {
            const width = (widths[index] * BAR_W) / 860;
            const left = x;
            x += width + 4;
            const hot = frame.phase >= 1 && (lit[focus] ?? []).includes(index);
            return (
              <g key={section.name}>
                <rect
                  className={hot ? 'warm' : 'box'}
                  x={left}
                  y={BAR_Y}
                  width={width}
                  height={40}
                  rx={3}
                />
                <text className="t-title" x={left + 8} y={BAR_Y + 17}>
                  {section.name}
                </text>
                <text className="t-soft" x={left + 8} y={BAR_Y + 33}>
                  {section.bytes !== null
                    ? human(section.bytes)
                    : section.name === 'inboxes'
                      ? 'by the model'
                      : 'by the lists'}
                </text>
              </g>
            );
          })}
          {focus === 'header' && <HeaderFocus space={detail.space} share={share} />}
          {focus === 'edge record' && <EdgeFocus share={share} />}
          {focus === 'sections kept byte for byte' && <KeptFocus share={share} />}
          {focus === 'inputs' && <InputsFocus share={share} />}
          {focus === 'recording' && <RecordingFocus share={share} />}
        </>
      );
    },
  };
}

function HeaderFocus({ space, share }: { space: string; share: number }) {
  const sizes = spaceOf(space)?.sizes ?? [];
  const cells = Math.min(12, sizes.length + 4);
  const shown = Math.ceil(share * cells);
  return (
    <g>
      <text className="t-soft" x={20} y={112}>
        dimensions: {sizes.length} · sizes, then 1 for each of the other {64 - sizes.length}
      </text>
      {Array.from({ length: cells }, (_, index) => {
        const size = index < sizes.length ? String(sizes[index]) : index < cells - 1 ? '1' : '…';
        const on = index < shown;
        return (
          <g key={index}>
            <rect
              className={on ? (index < sizes.length ? 'acc' : 'box') : 'track'}
              x={20 + index * 58}
              y={124}
              width={52}
              height={30}
              rx={2}
            />
            {on && (
              <text className="t-mid" x={46 + index * 58} y={144}>
                {size}
              </text>
            )}
          </g>
        );
      })}
    </g>
  );
}

function EdgeFocus({ share }: { share: number }) {
  const dimensions = Math.max(1, Math.min(10, Math.ceil(share * 10)));
  const bytes = 6 + 2 * dimensions;
  const unit = 26;
  return (
    <g>
      <text className="t-soft" x={20} y={112}>
        {plural(dimensions, 'dimension')}: an edge record of {bytes} bytes
      </text>
      {Array.from({ length: bytes }, (_, index) => {
        const kind = index === 0 ? 'vio' : index <= 2 * dimensions ? 'warm' : 'acc';
        return (
          <rect
            key={index}
            className={kind}
            x={20 + index * unit}
            y={124}
            width={unit - 3}
            height={28}
            rx={2}
          />
        );
      })}
      <text className="t-soft" x={20} y={176}>
        version byte · a u16 a dimension (the destination) · 5 info bytes
      </text>
    </g>
  );
}

function KeptFocus({ share }: { share: number }) {
  const ticked = share > 0.5;
  return (
    <g>
      {Array.from({ length: 24 }, (_, index) => {
        const counter = index % 6 === 1;
        return (
          <g key={index}>
            <rect
              className={counter && ticked ? 'warm' : ticked ? 'acc' : 'box'}
              x={20 + index * 36}
              y={120}
              width={32}
              height={28}
              rx={2}
            />
            <text className="t-mid" x={36 + index * 36} y={139}>
              {((index * 37 + (counter && ticked ? 1 : 0)) % 256).toString(16).padStart(2, '0')}
            </text>
          </g>
        );
      })}
      <text className="t-soft" x={20} y={176}>
        {ticked
          ? 'the tick count (first info byte) went up by one, wrapping; every other byte is as it was'
          : 'every byte of nodes, edges and inboxes set to a pattern'}
      </text>
    </g>
  );
}

function InputsFocus({ share }: { share: number }) {
  const signals = [0, 2, 5, 9];
  const end = 6;
  const tickX = (tick: number) => 40 + tick * 80;
  const now = share * end;
  return (
    <g>
      <line className="wire" x1={tickX(0)} y1={150} x2={tickX(10)} y2={150} />
      {Array.from({ length: 11 }, (_, tick) => (
        <g key={tick}>
          <line className="tick" x1={tickX(tick)} y1={144} x2={tickX(tick)} y2={156} />
          <text className="t-soft t-mid" x={tickX(tick)} y={172}>
            {tick}
          </text>
        </g>
      ))}
      <rect className="acc" x={tickX(0)} y={186} width={tickX(end) - tickX(0)} height={6} />
      <text className="t-soft" x={tickX(0)} y={208}>
        the ticks of this run
      </text>
      {signals.map(tick => {
        const read = tick < end && now >= tick;
        return (
          <g key={tick}>
            <Packet
              className={tick >= end ? 'wait' : read ? 'acc' : 'packet'}
              point={[tickX(tick), read ? 150 : 120]}
            />
            <text className="t-soft t-mid" x={tickX(tick)} y={106}>
              {tick >= end ? 'not in this run' : read ? 'read' : 'waits'}
            </text>
          </g>
        );
      })}
    </g>
  );
}

function RecordingFocus({ share }: { share: number }) {
  const frames = Math.floor(span(share, 0, 0.9) * 3);
  return (
    <g>
      <rect className="vio" x={20} y={120} width={90} height={34} rx={2} />
      <text className="t-mid" x={65} y={142}>
        48 B header
      </text>
      {Array.from({ length: 3 }, (_, index) => (
        <g key={index}>
          <rect
            className={index < frames ? 'acc' : 'track'}
            x={118 + index * 170}
            y={120}
            width={162}
            height={34}
            rx={2}
          />
          {index < frames && (
            <text className="t-mid" x={199 + index * 170} y={142}>
              frame of tick {index + 1}
            </text>
          )}
        </g>
      ))}
      <text className="t-soft" x={20} y={176}>
        a frame after every tick: the nodes asked for, as the tick left them
      </text>
    </g>
  );
}
