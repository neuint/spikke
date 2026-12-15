// A toy network in three shards with a leaky integrate-and-fire model: a tick as spikke runs
// it, on integers, and its drawing. One tick is computed at once and laid out on a timeline; a frame
// is then a function of the time inside the tick.

import { along, ease, make, type Point } from './svg';

const INSTANCES = 3;
const COLS = 4;
const ROWS = 4;
const PER = COLS * ROWS;
const N = INSTANCES * PER;
const EDGES = 3;
const THRESHOLD = 6;
const INPUT_AMOUNT = 8;
const INPUT_CHANCE = 0.5;
const SEED = 99;
/** How slow each shard is; the middle one is slower, to show the barrier. */
const FACTOR = [1, 1.35, 1.15];
const PANEL_X = [50, 340, 630];
const PANEL_W = 260;
const PANEL_Y = 30;
const PANEL_H = 316;
const TRAY_Y = 362;
const TRAY_H = 26;
const BUS_Y = 448;
const HISTORY = 62;
const PILLS = ['neuron()', 'synapse()', 'send', 'wait'];

type Leg = { t0: number; t1: number; points: Point[] };
type Dot = {
  to: number;
  w: number;
  input: boolean;
  legs: Leg[];
  arrival: number;
  node?: SVGElement;
  /** Set for a signal that crosses to another shard. */
  crossing?: { from: number; to: number; inOutbox: number; inInbox: number; outInbox: number };
};
type Plan = {
  before: number[];
  input: number[];
  peak: number[];
  fired: boolean[];
  dots: Dot[];
  integrateEnd: number[];
  scatterEnd: number[];
  sendEnd: number[];
  barrier: number;
  length: number;
  firedCount: number;
  signals: number;
  crossed: number;
};

export type Report = { tick: number; stats: string };
export type Network = {
  /** Moves the picture on; true when that started a new tick. */
  advance: (seconds: number) => boolean;
  restart: () => void;
};

function mulberry(seed: number): () => number {
  let state = seed;
  return () => {
    state |= 0;
    state = (state + 0x6d2b79f5) | 0;
    let t = Math.imul(state ^ (state >>> 15), 1 | state);
    t = (t + Math.imul(t ^ (t >>> 7), 61 | t)) ^ t;
    return ((t ^ (t >>> 14)) >>> 0) / 4294967296;
  };
}

const instanceOf = (n: number) => Math.floor(n / PER);
const neuronX = (n: number) => PANEL_X[instanceOf(n)] + 40 + (Math.floor(n / ROWS) % COLS) * 60;
const neuronY = (n: number) => PANEL_Y + 96 + (n % ROWS) * 60;
const cellPoint = (n: number): Point => [neuronX(n) + 16, neuronY(n) - 18];
const outboxX = (k: number) => PANEL_X[k] + 69;
const inboxX = (k: number) => PANEL_X[k] + 191;

/** Draws the network into `svg` and the chart of who fired into `raster`. */
export function mountNetwork(
  svg: SVGSVGElement,
  raster: SVGSVGElement,
  report: (info: Report) => void,
): Network {
  let rand = mulberry(SEED);
  let to: number[] = [];
  let weight: number[] = [];
  let potential: number[] = [];
  let cell: number[] = [];
  let tick = 0;
  let time = 0;
  let history: { tick: number; fired: number[] }[] = [];
  let plan: Plan;

  function buildNetwork() {
    rand = mulberry(SEED);
    to = [];
    weight = [];
    for (let n = 0; n < N; n++) {
      const x = Math.floor(n / ROWS);
      const y = n % ROWS;
      const used: number[] = [];
      for (let e = 0; e < EDGES; ) {
        const dx = rand() < 0.12 ? -(1 + Math.floor(rand() * 2)) : 1 + Math.floor(rand() * 2);
        const dy = Math.floor(rand() * 3) - 1;
        const tx = x + dx;
        const ty = y + dy;
        const t = tx * ROWS + ty;
        if (tx < 0 || tx >= INSTANCES * COLS || ty < 0 || ty >= ROWS || t === n || used.includes(t))
          continue;
        used.push(t);
        to.push(t);
        weight.push(rand() < 0.25 ? -(1 + Math.floor(rand() * 3)) : 1 + Math.floor(rand() * 6));
        e++;
      }
    }
    potential = new Array(N).fill(0);
    cell = new Array(N).fill(0);
    tick = 0;
    history = [];
  }

  /** Runs one whole tick of the algorithm and lays its events out on a timeline for drawing. */
  function computeTick(): Plan {
    const before = potential.slice();
    const input = cell.slice();
    const peak: number[] = [];
    const fired: boolean[] = [];
    cell.fill(0);
    // Phase 1: every neuron takes its inbox.
    for (let n = 0; n < N; n++) {
      let p = Math.max(0, before[n] - (before[n] >> 2) + input[n]);
      peak[n] = p;
      fired[n] = p >= THRESHOLD;
      if (fired[n]) p = 0;
      potential[n] = p;
    }
    const integrateEnd: number[] = [];
    const scatterEnd: number[] = [];
    const sendEnd: number[] = [];
    for (let k = 0; k < INSTANCES; k++) {
      integrateEnd[k] = 1.0 * FACTOR[k];
      scatterEnd[k] = integrateEnd[k] + 1.6 * FACTOR[k];
      sendEnd[k] = scatterEnd[k] + 1.2;
    }
    const dots: Dot[] = [];
    const perInstance = [0, 0, 0];
    const order = [0, 0, 0];
    for (let n = 0; n < N; n++) if (fired[n]) perInstance[instanceOf(n)] += EDGES;
    let crossed = 0;
    let lastArrival = 0;
    const outputs: number[] = [];
    // Phase 2: the synapses of the neurons that fired.
    for (let n = 0; n < N; n++) {
      if (!fired[n]) continue;
      const k = instanceOf(n);
      const f = FACTOR[k];
      if (Math.floor(n / ROWS) === INSTANCES * COLS - 1) outputs.push(n);
      for (let e = 0; e < EDGES; e++) {
        const t = to[n * EDGES + e];
        const w = weight[n * EDGES + e];
        const j = instanceOf(t);
        cell[t] += w;
        const start = integrateEnd[k] + 0.1 + (order[k]++ / perInstance[k]) * 0.55 * f;
        const end = start + 0.9 * f;
        const from: Point = [neuronX(n), neuronY(n)];
        const dot: Dot = { to: t, w, input: false, legs: [], arrival: end };
        if (j === k) {
          dot.legs.push({ t0: start, t1: end, points: [from, cellPoint(t)] });
        } else {
          crossed++;
          const out: Point = [outboxX(k), TRAY_Y + TRAY_H / 2];
          const inn: Point = [inboxX(j), TRAY_Y + TRAY_H / 2];
          dot.legs.push({ t0: start, t1: end, points: [from, out] });
          const leave = scatterEnd[k] + (crossed % 5) * 0.04;
          dot.legs.push({
            t0: leave,
            t1: leave + 1.0,
            points: [out, [out[0], BUS_Y], [inn[0], BUS_Y], inn],
          });
          // Held in the inbox until the receiver has finished its own neuron phase of this tick.
          const deliver = Math.max(leave + 1.0, integrateEnd[j]) + 0.1;
          dot.legs.push({ t0: deliver, t1: deliver + 0.5, points: [inn, cellPoint(t)] });
          dot.arrival = deliver + 0.5;
          dot.crossing = { from: k, to: j, inOutbox: end, inInbox: leave + 1.0, outInbox: deliver };
        }
        lastArrival = Math.max(lastArrival, dot.arrival);
        dots.push(dot);
      }
    }
    // External input, added by the host.
    for (let y = 0; y < ROWS; y++) {
      if (rand() >= INPUT_CHANCE) continue;
      cell[y] += INPUT_AMOUNT;
      const start = integrateEnd[0] + 0.2 + y * 0.08;
      dots.push({
        to: y,
        w: INPUT_AMOUNT,
        input: true,
        arrival: start + 0.8,
        legs: [{ t0: start, t1: start + 0.8, points: [[8, neuronY(y) - 18], cellPoint(y)] }],
      });
    }
    for (const n of outputs) {
      const start = integrateEnd[2] + 0.2;
      dots.push({
        to: -1,
        w: 3,
        input: false,
        arrival: Number.POSITIVE_INFINITY,
        legs: [
          {
            t0: start,
            t1: start + 0.8,
            points: [
              [neuronX(n), neuronY(n)],
              [932, neuronY(n)],
            ],
          },
        ],
      });
    }
    const barrier = Math.max(lastArrival, ...sendEnd) + 0.15;
    const firedCount = fired.filter(Boolean).length;
    return {
      before,
      input,
      peak,
      fired,
      dots,
      integrateEnd,
      scatterEnd,
      sendEnd,
      barrier,
      length: barrier + 0.8,
      firedCount,
      signals: firedCount * EDGES,
      crossed,
    };
  }

  // The parts that stay: built once for a network, changed by every frame.
  let neuronNodes: SVGElement[] = [];
  let cellNodes: { group: SVGElement; label: SVGElement }[] = [];
  let pillNodes: { box: SVGElement; label: SVGElement }[][] = [];
  let frames: SVGElement[] = [];
  let outboxText: SVGElement[] = [];
  let inboxText: SVGElement[] = [];
  let dotLayer: SVGElement;
  let barrierText: SVGElement;

  function drawStatic() {
    svg.textContent = '';
    neuronNodes = [];
    cellNodes = [];
    pillNodes = [];
    frames = [];
    outboxText = [];
    inboxText = [];
    const lines = make('g', {}, svg);
    for (let n = 0; n < N; n++) {
      for (let e = 0; e < EDGES; e++) {
        const t = to[n * EDGES + e];
        make(
          'line',
          {
            class: instanceOf(t) === instanceOf(n) ? 'syn' : 'syn-x',
            x1: neuronX(n),
            y1: neuronY(n),
            x2: neuronX(t),
            y2: neuronY(t),
          },
          lines,
        );
      }
    }
    for (let k = 0; k < INSTANCES; k++) {
      const x = PANEL_X[k];
      frames[k] = make(
        'rect',
        { class: 'inst', x, y: PANEL_Y, width: PANEL_W, height: PANEL_H },
        svg,
      );
      make(
        'text',
        { class: 't-title', x: x + 12, y: PANEL_Y + 20 },
        svg,
        `shard ${k} of 3${k === 1 ? ' · slower' : ''}`,
      );
      pillNodes[k] = PILLS.map((name, i) => {
        const px = x + 10 + i * 61;
        return {
          box: make(
            'rect',
            {
              class: `pill${name === 'wait' ? ' wait' : ''}`,
              x: px,
              y: PANEL_Y + 30,
              width: 57,
              height: 18,
            },
            svg,
          ),
          label: make('text', { class: 'pilltext', x: px + 28.5, y: PANEL_Y + 43 }, svg, name),
        };
      });
      make('rect', { class: 'tray', x: x + 14, y: TRAY_Y, width: 110, height: TRAY_H }, svg);
      make('rect', { class: 'tray', x: x + 136, y: TRAY_Y, width: 110, height: TRAY_H }, svg);
      outboxText[k] = make(
        'text',
        { class: 't-mid', x: outboxX(k), y: TRAY_Y + 17 },
        svg,
        'outbox',
      );
      inboxText[k] = make('text', { class: 't-mid', x: inboxX(k), y: TRAY_Y + 17 }, svg, 'inbox');
      make('path', { class: 'wire dash', d: `M${outboxX(k)} ${TRAY_Y + TRAY_H}V${BUS_Y}` }, svg);
      make('path', { class: 'wire dash', d: `M${inboxX(k)} ${TRAY_Y + TRAY_H}V${BUS_Y}` }, svg);
    }
    make('path', { class: 'bus', d: `M60 ${BUS_Y}H880` }, svg);
    make(
      'text',
      { class: 't-soft', x: 60, y: BUS_Y + 20 },
      svg,
      'between the shards, at the barrier',
    );
    barrierText = make(
      'text',
      { class: 't-vio', x: 880, y: BUS_Y + 20, 'text-anchor': 'end' },
      svg,
      '',
    );
    make('text', { class: 't-soft', x: 4, y: PANEL_Y + 56 }, svg, 'inputs');
    make(
      'text',
      { class: 't-soft', x: 894, y: PANEL_Y + 56, style: 'font-size: 10px' },
      svg,
      'outputs',
    );
    for (let n = 0; n < N; n++) {
      const x = neuronX(n);
      const y = neuronY(n);
      make('circle', { class: 'n-ring', cx: x, cy: y, r: 13 }, svg);
      neuronNodes[n] = make('circle', { class: 'n-level', cx: x, cy: y, r: 0 }, svg);
      const c = cellPoint(n);
      const group = make('g', {}, svg);
      make('rect', { class: 'cellbox', x: c[0] - 9, y: c[1] - 7, width: 18, height: 14 }, group);
      cellNodes[n] = {
        group,
        label: make('text', { class: 'celltext', x: c[0], y: c[1] + 3.5 }, group, '0'),
      };
    }
    dotLayer = make('g', {}, svg);
  }

  function drawDots() {
    dotLayer.textContent = '';
    for (const dot of plan.dots) {
      dot.node = make(
        'circle',
        { class: dot.w < 0 ? 'sig-neg' : 'sig', r: 2.5 + Math.abs(dot.w) * 0.45, cx: -20, cy: -20 },
        dotLayer,
      );
    }
  }

  function render() {
    const outbox = [0, 0, 0];
    const inbox = [0, 0, 0];
    const arrived: number[] = new Array(N).fill(0);
    for (const dot of plan.dots) {
      let shown: Point | null = null;
      for (const leg of dot.legs) {
        if (time >= leg.t0 && time <= leg.t1)
          shown = along(leg.points, ease((time - leg.t0) / (leg.t1 - leg.t0)));
      }
      dot.node?.setAttribute('cx', String(shown ? shown[0] : -20));
      dot.node?.setAttribute('cy', String(shown ? shown[1] : -20));
      if (dot.to >= 0 && time >= dot.arrival) arrived[dot.to] += dot.w;
      const crossing = dot.crossing;
      if (crossing) {
        if (time >= crossing.inOutbox && time < dot.legs[1].t0) outbox[crossing.from]++;
        if (time >= crossing.inInbox && time < crossing.outInbox) inbox[crossing.to]++;
      }
    }
    for (let n = 0; n < N; n++) {
      const k = instanceOf(n);
      const share = Math.min(1, time / plan.integrateEnd[k]);
      let value = plan.before[n];
      let firing = false;
      if (share >= 0.7) {
        value = potential[n];
        firing = plan.fired[n] && time < plan.sendEnd[k];
      } else if (share > 0.2) {
        value = plan.before[n] + (plan.peak[n] - plan.before[n]) * ease((share - 0.2) / 0.5);
      }
      const node = neuronNodes[n];
      node.setAttribute('class', firing ? 'n-fire' : 'n-level');
      node.setAttribute(
        'r',
        String(firing ? 13 : 13 * Math.sqrt(Math.max(0, Math.min(1, value / THRESHOLD)))),
      );
      const shownCell = share < 0.4 ? plan.input[n] : arrived[n];
      cellNodes[n].label.textContent = String(shownCell);
      cellNodes[n].group.setAttribute('opacity', shownCell === 0 ? '0.3' : '1');
    }
    const atBarrier = time >= plan.barrier;
    for (let k = 0; k < INSTANCES; k++) {
      const phase =
        time < plan.integrateEnd[k]
          ? 0
          : time < plan.scatterEnd[k]
            ? 1
            : time < plan.sendEnd[k]
              ? 2
              : 3;
      pillNodes[k].forEach((pill, i) => {
        pill.box.classList.toggle('on', i === phase);
        pill.label.classList.toggle('on', i === phase);
      });
      frames[k].classList.toggle('done', atBarrier);
      outboxText[k].textContent = outbox[k] ? `outbox · ${outbox[k]}` : 'outbox';
      inboxText[k].textContent = inbox[k] ? `inbox · ${inbox[k]}` : 'inbox';
    }
    barrierText.textContent = atBarrier
      ? `barrier: all signals of tick ${tick} delivered, every shard starts tick ${tick + 1}`
      : '';
  }

  /** The chart of who fired when. */
  function drawRaster() {
    raster.textContent = '';
    const top = 8;
    const rowHeight = 2.6;
    const left = 70;
    const step = 14;
    const classes = ['acc', 'vio', 'warm'];
    for (let k = 0; k < INSTANCES; k++) {
      make(
        'rect',
        {
          class: classes[k],
          x: left,
          y: top + k * PER * rowHeight,
          width: HISTORY * step,
          height: PER * rowHeight,
          opacity: 0.35,
          'stroke-width': 0,
        },
        raster,
      );
      make(
        'text',
        { class: 't-soft', x: 4, y: top + k * PER * rowHeight + 25 },
        raster,
        `shard ${k}`,
      );
    }
    const first = Math.max(0, history.length - HISTORY);
    for (let i = first; i < history.length; i++) {
      const last = i === history.length - 1;
      for (const n of history[i].fired) {
        make(
          'rect',
          {
            class: last ? 'r-now' : 'r-dot',
            x: left + (i - first) * step + 2,
            y: top + n * rowHeight,
            width: step - 4,
            height: rowHeight,
          },
          raster,
        );
      }
    }
    const label = history.length
      ? `ticks ${history[first].tick} to ${history[history.length - 1].tick} · one mark = one neuron had an output`
      : 'ticks';
    make('text', { class: 't-soft', x: left, y: 146 }, raster, label);
  }

  function startTick() {
    plan = computeTick();
    time = 0;
    drawDots();
    history.push({ tick, fired: plan.fired.flatMap((fired, n) => (fired ? [n] : [])) });
    drawRaster();
    report({
      tick,
      stats: `${plan.firedCount} neurons had an output → ${plan.signals} signals, ${plan.crossed} of them to another shard, through its outbox`,
    });
  }

  function restart() {
    buildNetwork();
    drawStatic();
    startTick();
    render();
  }

  restart();
  return {
    restart,
    advance(seconds) {
      time += seconds;
      const ended = time >= plan.length;
      if (ended) {
        tick++;
        startTick();
      }
      render();
      return ended;
    },
  };
}
