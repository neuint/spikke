import type { ChangeMoments } from '@domain/change';
import { colors } from '@ds/tokens';
import { type Drawing, DrawingKind, NEURON_RADIUS } from './drawing';
import { brightness, type NeuronGlow } from './glow';
import { isInRanges, type NeuronRange, type ScenePoint } from './scene';

const FULL_CIRCLE = Math.PI * 2;
/** How strongly one dot of a cloud covers what is behind it: where many overlap it is dense. */
const CLOUD_ALPHA = 0.07;
const FIRING_RADIUS = 4.2;

/** Glows are drawn in so many steps of brightness per colour, each one path. */
const GLOW_BANDS = 4;

/** Draws the neurons of a drawing: a haze for a cloud, a dot for each neuron otherwise. */
export function paintDrawing(
  context: CanvasRenderingContext2D,
  drawing: Drawing,
  missing: NeuronRange[],
  outputs: number[],
) {
  if (drawing.kind === DrawingKind.Cloud) paintCloud(context, drawing, missing);
  else paintNeurons(context, drawing, missing, outputs);
  context.globalAlpha = 1;
}

/** Each dot on its own, so overlapping ones add up: a path of them all would fill only once. */
function paintCloud(context: CanvasRenderingContext2D, drawing: Drawing, missing: NeuronRange[]) {
  context.globalAlpha = CLOUD_ALPHA;
  for (const point of drawing.points) {
    context.fillStyle = isInRanges(missing, point.index) ? colors.danger : colors.inkSoft;
    context.beginPath();
    context.arc(point.x, point.y, drawing.radius, 0, FULL_CIRCLE);
    context.fill();
  }
}

/** One path for each kind of dot, so tens of thousands of them draw in one go. */
function paintNeurons(
  context: CanvasRenderingContext2D,
  drawing: Drawing,
  missing: NeuronRange[],
  outputs: number[],
) {
  const still = new Path2D();
  const firing = new Path2D();
  const absent = new Path2D();
  for (const point of drawing.points) {
    const fires = (outputs[point.index] ?? 0) !== 0;
    const radius = fires ? FIRING_RADIUS : drawing.radius;
    const path = isInRanges(missing, point.index) ? absent : fires ? firing : still;
    path.moveTo(point.x + radius, point.y);
    path.arc(point.x, point.y, radius, 0, FULL_CIRCLE);
  }
  context.globalAlpha = 0.35;
  context.fillStyle = colors.inkSoft;
  context.fill(still);
  context.globalAlpha = 0.6;
  context.strokeStyle = colors.danger;
  context.lineWidth = 1;
  context.stroke(absent);
  context.globalAlpha = 1;
  context.fillStyle = colors.primary;
  context.fill(firing);
}

/** The glow of a neuron's own change: a dot a little wider than a neuron. */
const NEURON_GLOW_RADIUS = NEURON_RADIUS + 0.8;
/** The glow of a change of its synapses: a thin ring around that dot. */
const SYNAPSE_GLOW_RADIUS = NEURON_RADIUS + 2.6;

/**
 * A small mark on each neuron that changed, where it is, in a cloud too: a green dot for its
 * own change, a cyan ring for its synapses', both fading with their glow. The newest are drawn
 * last, on top.
 */
export function paintGlows(
  context: CanvasRenderingContext2D,
  glows: NeuronGlow[],
  place: (index: number) => ScenePoint | null,
) {
  const kinds = [
    { of: (glow: NeuronGlow) => glow.synapse, ring: true, colour: colors.highlight },
    { of: (glow: NeuronGlow) => glow.neuron, ring: false, colour: colors.primary },
  ];
  context.lineWidth = 1.4;
  for (const { of, ring, colour } of kinds) {
    const bands = Array.from({ length: GLOW_BANDS }, () => new Path2D());
    const radius = ring ? SYNAPSE_GLOW_RADIUS : NEURON_GLOW_RADIUS;
    for (let at = glows.length - 1; at >= 0; at--) {
      const glow = of(glows[at]);
      const point = glow > 0 ? place(glows[at].index) : null;
      if (!point) continue;
      const band = bands[Math.min(GLOW_BANDS - 1, Math.floor(glow * GLOW_BANDS))];
      band.moveTo(point.x + radius, point.y);
      band.arc(point.x, point.y, radius, 0, FULL_CIRCLE);
    }
    bands.forEach((band, level) => {
      context.globalAlpha = (level + 1) / GLOW_BANDS;
      if (ring) {
        context.strokeStyle = colour;
        context.stroke(band);
      } else {
        context.fillStyle = colour;
        context.fill(band);
      }
    });
  }
  context.globalAlpha = 1;
}

/** A line from each synapse whose "to" changed to where it leads now, fading with its glow. */
export function paintMoves(
  context: CanvasRenderingContext2D,
  moves: ChangeMoments['moves'],
  place: (index: number) => ScenePoint | null,
  now: number,
) {
  context.strokeStyle = colors.warning;
  context.lineWidth = 1;
  for (const move of moves) {
    const glow = brightness(move.at, now);
    const from = place(move.source);
    const to = place(move.target);
    if (glow <= 0 || !from || !to) continue;
    context.globalAlpha = 0.8 * glow;
    context.beginPath();
    context.moveTo(from.x, from.y);
    context.lineTo(to.x, to.y);
    context.stroke();
  }
  context.globalAlpha = 1;
}
