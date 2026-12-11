// One neuron's tick as bytes, on the CPU and the GPU: the smallest example that still shows
// everything. The record sizes, offsets and word arithmetic are the framework's; the values in
// the info bytes belong to example model A. The space of the example has 2 dimensions, so a
// synapse record is 1 + 2·2 + 5 = 10 bytes.

import type { Step } from '../../../../components';
import { along, ease, make, type Point } from './svg';

const FOCUS = 5;
const NEURON_BYTES = 17;
const EDGE_BYTES = 10;
const CORRIDOR = 585;
const CELLS_BEFORE = [0, 6, 0, 0, 2, 7, 0, -1];
const SYNAPSES = [
  { to: [3, 1], index: 7, weight: 5, mine: true },
  { to: [2, 0], index: 2, weight: 3, mine: true },
  { to: [1, 2], index: 9, weight: -2, mine: false },
];

export const STEPS: Step[] = [
  {
    title: 'CPU → GPU: the chunk is uploaded',
    text: "Framework. The host reads the chunk's neuron records from the file into RAM and uploads them to the GPU buffer nodes. The inboxes were uploaded once, when the run started, and stay on the GPU. Synapses are not needed yet.",
  },
  {
    title: "GPU, neuron phase: where are neuron 5's bytes?",
    text: 'Framework. Nothing is searched. Invocation 1 owns neurons 4 to 7: 4 × 17 bytes = 68 bytes = exactly 17 words, so it shares no word with invocation 0. Neuron 5 starts at byte 5 × 17 = 85, which is word 21, byte 1. Records are not word-aligned, so the framework collects the 16 info bytes one by one.',
  },
  {
    title: 'GPU, neuron phase: your neuron() is called',
    text: "The framework takes the neuron's inbox (leaving 0) and calls neuron(info, inbox). What happens inside is the model: example model A adds the 7 to its potential, passes its threshold, resets, and returns output 1. The framework writes the returned info bytes back and stores the output. Neuron 1, in invocation 0, also returns an output in the same dispatch.",
  },
  {
    title: 'GPU → CPU → GPU: results back, synapses up',
    text: "Framework. The host reads back the updated neuron records (in the file tier they are written to the file; in the ram and gpu tiers they stay where they are) and the outputs. Two neurons have an output, so the outbox needs at most 2 × 3 entries. Only now are the chunk's synapses uploaded, because somebody in it has something to send.",
  },
  {
    title: 'GPU, synapse phase: your synapse() is called, and two writers hit one inbox',
    text: 'Synapse s = 5 × 3 + 0 = 15 is at byte 15 × 10 = 150: in a space of 2 dimensions a synapse record is 10 bytes, so it starts in the middle of a word, but the synapses of an invocation\'s 4 neurons are whole words together. The framework calls synapse(info, output); example model A returns the weight stored in its info bytes, +5. The framework turns the "to" position into a neuron index and adds the amount to that neuron\'s inbox. At the same moment invocation 0 adds a signal from neuron 1 to the same inbox. Both are atomicAdd, so nothing is lost: 5 + 4 = 9.',
  },
  {
    title: 'GPU, synapse phase: synapse 1',
    text: "The same for the next synapse: the model returns +3, position (2, 0) is neuron 2, also in this instance. Nobody ever writes into neuron 2's record, only into its inbox.",
  },
  {
    title: 'GPU, synapse phase: synapse 2 leads to another instance',
    text: 'The model returns −2. Position (1, 2) is neuron 9, and this instance owns only 0 to 7. The GPU has no inbox for it, so the framework writes the signal into the outbox: a slot is reserved with atomicAdd on a counter, then the target position and the amount are stored. The model does not notice the difference.',
  },
  {
    title: 'GPU → CPU → network: the outbox is sent',
    text: "Framework. The host reads the outbox back and sends each entry over TCP to the instance that owns the target position. There it is uploaded and the deliver pass does the same atomicAdd into that instance's inboxes.",
  },
  {
    title: 'Barrier: the tick is complete',
    text: 'When every instance has delivered everything, the inboxes hold the complete input for the next tick. In the next neuron phase, neuron() will be called with 9 for neuron 7 and with 3 for neuron 2.',
  },
];
/** The parts of the picture that take part in each step; the rest is dimmed. */
const ACTIVE = [
  ['file', 'ram', 'nodes', 'cells'],
  ['nodes'],
  ['nodes', 'cells', 'fired'],
  ['nodes', 'fired', 'file', 'ram', 'edges'],
  ['edges', 'cells'],
  ['edges', 'cells'],
  ['edges', 'outbox'],
  ['outbox', 'ram', 'tcp'],
  ['nodes', 'cells', 'fired'],
];

const hex = (value: number) => (value & 255).toString(16).toUpperCase().padStart(2, '0');
function littleEndian(value: number, bytes: number): string[] {
  return Array.from({ length: bytes }, (_, i) => hex(value >> (8 * i)));
}

type Cell = { rect: SVGElement; text: SVGElement };
export type ByteView = {
  /** Draws step `step` at `progress`, 0 (its start) to 1 (its end). */
  render: (step: number, progress: number) => void;
};

/** Builds the picture in `svg`. */
export function mountByteView(svg: SVGSVGElement): ByteView {
  svg.textContent = '';
  const groups: Record<string, SVGElement> = {};
  const group = (name: string) => {
    groups[name] = make('g', {}, svg);
    return groups[name];
  };
  function row(
    parent: Element,
    x: number,
    y: number,
    count: number,
    width: number,
    height: number,
  ): Cell[] {
    return Array.from({ length: count }, (_, i) => ({
      rect: make('rect', { class: 'bcell', x: x + i * width, y, width, height }, parent),
      text: make(
        'text',
        { class: 'btext', x: x + i * width + width / 2, y: y + height / 2 + 4 },
        parent,
        '',
      ),
    }));
  }
  function brace(
    parent: Element,
    x0: number,
    x1: number,
    y: number,
    label: string,
    labelX?: number,
  ) {
    make('path', { class: 'tick', fill: 'none', d: `M${x0} ${y}v5H${x1}v-5` }, parent);
    make('text', { class: 't-soft t-mid', x: labelX ?? (x0 + x1) / 2, y: y + 19 }, parent, label);
  }

  make('rect', { class: 'lane', x: 10, y: 8, width: 920, height: 120 }, svg);
  make('text', { class: 't-title', x: 24, y: 28 }, svg, 'CPU · host (Rust)');
  make('rect', { class: 'lane', x: 10, y: 166, width: 920, height: 448 }, svg);
  make('text', { class: 't-title', x: 24, y: 186 }, svg, 'GPU · compute shader (WGSL)');
  make('text', { class: 't-soft', x: 24, y: 152 }, svg, '↓ upload: queue.write_buffer');
  make(
    'text',
    { class: 't-soft', x: 906, y: 152, 'text-anchor': 'end' },
    svg,
    'read back: map the buffer ↑',
  );

  const file = group('file');
  const sections: [number, number, string, string][] = [
    [30, 60, 'box', 'header'],
    [90, 110, 'acc', 'neurons'],
    [200, 280, 'box', 'synapses'],
    [480, 110, 'warm', 'inboxes'],
  ];
  for (const [x, width, kind, name] of sections) {
    make('rect', { class: kind, x, y: 42, width, height: 40 }, file);
    make('text', { class: 't-mid', x: x + width / 2, y: 67 }, file, name);
  }
  make(
    'text',
    { class: 't-soft', x: 30, y: 100 },
    file,
    'graph file of this instance: 80 B, then 17 B per neuron, 10 B per synapse here, 4 B per inbox channel',
  );
  const ram = group('ram');
  make('rect', { class: 'vio', x: 630, y: 42, width: 140, height: 40 }, ram);
  make('text', { class: 't-mid', x: 700, y: 67 }, ram, 'RAM: one chunk');
  const tcp = group('tcp');
  make('rect', { class: 'box', x: 800, y: 42, width: 116, height: 40 }, tcp);
  make('text', { class: 't-mid', x: 858, y: 67 }, tcp, 'other instance');
  const tcpNote = make('text', { class: 't-soft t-mid', x: 858, y: 100 }, tcp, '');

  const nodes = group('nodes');
  make(
    'text',
    { x: 60, y: 210 },
    nodes,
    "nodes: array<u32>, the chunk's 8 neuron records = 136 bytes = 34 words",
  );
  for (let b = 0; b < 8 * NEURON_BYTES; b++) {
    const neuron = Math.floor(b / NEURON_BYTES);
    make(
      'rect',
      {
        class: neuron === FOCUS ? 'ov-hot' : neuron % 2 ? 'ov-b' : 'ov-a',
        x: 60 + b * 6,
        y: 218,
        width: 5.2,
        height: 16,
      },
      nodes,
    );
  }
  for (let w = 0; w <= 34; w++) {
    make(
      'line',
      {
        class: 'tick',
        x1: 60 + w * 24 - 0.4,
        x2: 60 + w * 24 - 0.4,
        y1: 235,
        y2: w % 17 === 0 ? 243 : 239,
      },
      nodes,
    );
  }
  const bracket0 = make('g', {}, nodes);
  const bracket1 = make('g', {}, nodes);
  brace(bracket0, 60, 466, 244, 'invocation 0: neurons 0 to 3 = words 0 to 16');
  brace(bracket1, 469, 875, 244, 'invocation 1: neurons 4 to 7 = words 17 to 33', 762);
  make('path', { class: 'zoom', d: 'M621 234V276H560V294' }, nodes);
  make(
    'text',
    { class: 't-soft', x: 560, y: 272, 'text-anchor': 'end' },
    nodes,
    'neuron 5 = bytes 85 to 101',
  );
  const neuronCells = row(nodes, 60, 296, NEURON_BYTES, 30, 28);
  for (const x of [150, 270, 390, 510])
    make('line', { class: 'wordtick', x1: x, x2: x, y1: 288, y2: 328 }, nodes);
  ['w21', 'word 22', 'word 23', 'word 24', 'w25'].forEach((name, i) => {
    make('text', { class: 't-soft t-mid', x: [105, 210, 330, 450, 540][i], y: 291 }, nodes, name);
  });
  brace(nodes, 61, 89, 327, 'ver');
  brace(
    nodes,
    91,
    569,
    327,
    '16 info bytes: yours (model A keeps a potential and a threshold here)',
  );
  make('rect', { class: 'box', x: 600, y: 282, width: 316, height: 80 }, nodes);
  const calc = [0, 1, 2, 3].map(i => make('text', { x: 610, y: 300 + i * 17 }, nodes, ''));

  const cellsGroup = group('cells');
  make(
    'text',
    { x: 60, y: 388 },
    cellsGroup,
    'inbox: array<atomic<i32>>, CHANNELS words per neuron (here 1)',
  );
  const cellCells = row(cellsGroup, 60, 396, 8, 60, 28);
  for (let n = 0; n < 8; n++)
    make('text', { class: 't-soft t-mid', x: 90 + n * 60, y: 438 }, cellsGroup, `neuron ${n}`);
  const firedGroup = group('fired');
  make('text', { x: 600, y: 388 }, firedGroup, 'outputs: array<u32>, what neuron() returned');
  const firedCells = row(firedGroup, 600, 396, 8, 26, 28);
  for (let n = 0; n < 8; n++)
    make('text', { class: 't-soft t-mid', x: 613 + n * 26, y: 438 }, firedGroup, String(n));

  const edges = group('edges');
  const edgesLabel = make('text', { x: 60, y: 468 }, edges, '');
  const edgeCells = row(edges, 60, 476, EDGE_BYTES, 30, 28);
  brace(edges, 61, 89, 507, 'ver');
  brace(edges, 91, 209, 507, 'to: 2 × u16');
  brace(edges, 211, 359, 507, '5 info bytes: yours');
  make('rect', { class: 'box', x: 600, y: 462, width: 316, height: 64 }, edges);
  const decode = [0, 1, 2].map(i => make('text', { x: 610, y: 481 + i * 17 }, edges, ''));

  const outbox = group('outbox');
  make('text', { x: 60, y: 558 }, outbox, 'outbox: signals for other instances, 16 bytes each');
  const outboxCells = row(outbox, 60, 566, 16, 30, 28);
  brace(outbox, 61, 359, 597, 'target position, 5 × u16');
  brace(outbox, 361, 479, 597, 'amount · i32');
  const outboxCount = make('text', { x: 610, y: 584 }, outbox, '');
  const packets = make('g', {}, svg);

  const RAM_POINT: Point = [700, 82];
  const toGpu = (y: number): Point[] => [RAM_POINT, [700, 140], [CORRIDOR, 140], [CORRIDOR, y]];
  const fromGpu = (y: number) => toGpu(y).reverse();

  return {
    render(step, progress) {
      const after = (s: number, share: number, at = progress) =>
        step > s || (step === s && at >= share);
      function packet(
        s: number,
        from: number,
        to: number,
        points: Point[],
        label: string,
        warm = false,
      ) {
        if (step !== s || progress < from || progress > to) return;
        const at = along(points, ease((progress - from) / (to - from)));
        const width = label.length * 7.4 + 16;
        make(
          'rect',
          {
            class: warm ? 'packet-warm' : 'packet-vio',
            x: at[0] - width / 2,
            y: at[1] - 11,
            width,
            height: 22,
          },
          packets,
        );
        make('text', { class: 't-mid', x: at[0], y: at[1] + 4.5 }, packets, label);
      }
      function cellValues(at: number): number[] {
        const values = CELLS_BEFORE.slice();
        if (after(2, 0.35, at)) values[FOCUS] = 0;
        if (after(2, 0.85, at)) values.fill(0);
        if (after(4, 0.62, at)) values[7] += 5;
        if (after(4, 0.86, at)) {
          values[7] += 4;
          values[4] += 2;
          values[0] += 1;
        }
        if (after(5, 0.62, at)) values[2] += 3;
        return values;
      }

      for (const [name, node] of Object.entries(groups)) {
        node.setAttribute('opacity', ACTIVE[step].includes(name) ? '1' : '0.38');
      }
      bracket1.setAttribute('opacity', step === 1 || step === 2 ? '1' : '0.6');
      bracket0.setAttribute('opacity', '0.6');

      // The neuron record.
      const fired = after(2, 0.8);
      const record = ['01', ...littleEndian(fired ? 0 : 4, 4), ...littleEndian(8, 2)];
      neuronCells.forEach((cell, i) => {
        cell.text.textContent = i < record.length ? record[i] : '··';
        const reading = step === 2 && progress >= 0.1 && i >= 1;
        cell.rect.setAttribute('class', `bcell${reading ? (fired ? ' warmc' : ' hot') : ''}`);
      });
      calc[0].textContent =
        step === 1 ? 'byte 5 × 17 = 85' : after(2, 0.1) ? "info = neuron 5's 16 info bytes" : '';
      calc[1].textContent =
        step === 1 && progress > 0.3
          ? 'word 85 / 4 = 21'
          : after(2, 0.35)
            ? 'inbox = exchange(inbox[5], 0) = [7]'
            : '';
      calc[2].textContent =
        step === 1 && progress > 0.55
          ? 'shift (85 % 4) × 8 = 8 bits'
          : after(2, 0.55)
            ? "neuron(info, inbox) → (info', output 1)"
            : '';
      calc[3].textContent = step === 1 ? '' : after(2, 0.8) ? "write info' · outputs[5] = 1" : '';

      // Inboxes and outputs; an inbox that just changed is lit for a moment.
      const values = cellValues(progress);
      const earlier = cellValues(Math.max(0, progress - 0.12));
      cellCells.forEach((cell, n) => {
        cell.text.textContent = (values[n] > 0 ? '+' : '') + values[n];
        cell.rect.setAttribute('class', `bcell${values[n] !== earlier[n] ? ' warmc' : ''}`);
      });
      firedCells.forEach((cell, n) => {
        const set = (n === FOCUS && after(2, 0.8)) || (n === 1 && after(2, 0.85));
        cell.text.textContent = set ? '1' : '0';
        cell.rect.setAttribute('class', `bcell${set ? ' warmc' : ''}`);
      });

      // The synapse whose signal is being sent.
      const uploaded = after(3, 0.97);
      const which = uploaded ? Math.min(2, Math.max(0, step - 4)) : -1;
      const synapse = which < 0 ? null : SYNAPSES[which];
      edgesLabel.textContent = synapse
        ? `edges: array<u32>, synapse ${15 + which} = 5 × 3 + ${which}, at byte ${(15 + which) * EDGE_BYTES} (10 bytes in 2 dimensions)`
        : 'edges: array<u32>, not on the GPU during the neuron phase';
      const scattering = step >= 4 && step <= 6;
      const bytes = synapse
        ? [
            '01',
            ...littleEndian(synapse.to[0], 2),
            ...littleEndian(synapse.to[1], 2),
            '00',
            '00',
            '00',
            ...littleEndian(synapse.weight, 2),
          ]
        : [];
      edgeCells.forEach((cell, i) => {
        cell.text.textContent = synapse ? bytes[i] : '';
        const hot =
          scattering && ((progress >= 0.3 && i >= 1 && i <= 4) || (progress >= 0.1 && i >= 5));
        cell.rect.setAttribute('class', `bcell${hot ? (i >= 5 ? ' warmc' : ' hot') : ''}`);
      });
      const amount = synapse ? (synapse.weight > 0 ? '+' : '−') + Math.abs(synapse.weight) : '';
      decode[0].textContent =
        scattering && progress >= 0.1 ? `synapse(info, output 1) → amount ${amount}` : '';
      decode[1].textContent =
        synapse && scattering && progress >= 0.3
          ? `to = (${synapse.to.join(', ')}) → neuron ${synapse.index}${synapse.mine ? ', mine' : ', not mine'}`
          : '';
      decode[2].textContent =
        synapse && scattering && progress >= 0.45
          ? synapse.mine
            ? `atomicAdd(inbox[${synapse.index}], ${amount})`
            : 'slot = atomicAdd(count, 1) → outbox'
          : '';

      // The outbox.
      const written = after(6, 0.72);
      const entry = [
        ...littleEndian(1, 2),
        ...littleEndian(2, 2),
        '00',
        '00',
        '00',
        '00',
        '00',
        '00',
        ...littleEndian(-2, 4),
        '00',
        '00',
      ];
      outboxCells.forEach((cell, i) => {
        cell.text.textContent = written ? entry[i] : '';
        cell.rect.setAttribute('class', `bcell${written && step === 6 ? ' warmc' : ''}`);
      });
      outboxCount.textContent = after(3, 0.6)
        ? `count = ${written ? 1 : 0} of 6 (2 outputs × 3)`
        : '';
      tcpNote.textContent = after(7, 0.8) ? 'deliver(): atomicAdd there' : '';

      // Things that move.
      packets.textContent = '';
      packet(0, 0.05, 0.3, [[145, 62], RAM_POINT], 'neuron chunk');
      packet(0, 0.3, 0.6, toGpu(226), 'neuron chunk');
      packet(0, 0.55, 0.72, [[535, 62], RAM_POINT], 'inboxes');
      packet(0, 0.72, 0.98, [...toGpu(410), [540, 410]], 'inboxes, once');
      packet(3, 0.04, 0.3, fromGpu(226), 'updated neurons');
      packet(3, 0.3, 0.45, [RAM_POINT, [145, 62]], 'file tier: write');
      packet(
        3,
        0.3,
        0.6,
        [[704, 396], [704, 372], [CORRIDOR, 372], [CORRIDOR, 140], [700, 140], RAM_POINT],
        'outputs',
      );
      packet(3, 0.62, 0.76, [[340, 62], RAM_POINT], 'synapse chunk');
      packet(3, 0.76, 0.97, [...toGpu(490), [540, 490]], 'synapse chunk');
      packet(
        4,
        0.45,
        0.62,
        [
          [300, 476],
          [510, 424],
        ],
        '+5',
        true,
      );
      packet(
        4,
        0.66,
        0.86,
        [
          [330, 452],
          [510, 424],
        ],
        '+4 from neuron 1, invocation 0',
        true,
      );
      packet(
        5,
        0.45,
        0.62,
        [
          [300, 476],
          [210, 424],
        ],
        '+3',
        true,
      );
      packet(
        6,
        0.5,
        0.72,
        [
          [300, 504],
          [420, 580],
        ],
        '−2 for neuron 9',
        true,
      );
      packet(
        7,
        0.05,
        0.5,
        [[540, 580], [CORRIDOR, 580], [CORRIDOR, 140], [700, 140], RAM_POINT],
        'outbox entry',
      );
      packet(7, 0.5, 0.8, [RAM_POINT, [858, 62]], 'TCP: SIGNALS');
    },
  };
}
