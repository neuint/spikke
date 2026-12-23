import type { EdgeMoment } from '@domain/change';
import { colors } from '@ds/tokens';
import { type Drawing, DrawingKind, NODE_RADIUS } from './drawing';
import { isLit } from './glow';
import { isInRanges, type NodeRange, type ScenePoint } from './scene';

const FULL_CIRCLE = Math.PI * 2;
/** How strongly one dot of a cloud covers what is behind it: where many overlap it is dense. */
const CLOUD_ALPHA = 0.07;
const FIRING_RADIUS = 4.2;

/** Draws the nodes of a drawing: a haze for a cloud, a dot for each node otherwise. */
export function paintDrawing(
  context: CanvasRenderingContext2D,
  drawing: Drawing,
  missing: NodeRange[],
  outputs: number[],
) {
  if (drawing.kind === DrawingKind.Cloud) paintCloud(context, drawing, missing);
  else paintNodes(context, drawing, missing, outputs);
  context.globalAlpha = 1;
}

/** Each dot on its own, so overlapping ones add up: a path of them all would fill only once. */
function paintCloud(context: CanvasRenderingContext2D, drawing: Drawing, missing: NodeRange[]) {
  context.globalAlpha = CLOUD_ALPHA;
  for (const point of drawing.points) {
    context.fillStyle = isInRanges(missing, point.index) ? colors.danger : colors.inkSoft;
    context.beginPath();
    context.arc(point.x, point.y, drawing.radius, 0, FULL_CIRCLE);
    context.fill();
  }
}

/** One path for each kind of dot, so tens of thousands of them draw in one go. */
function paintNodes(
  context: CanvasRenderingContext2D,
  drawing: Drawing,
  missing: NodeRange[],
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

/** The mark of a node's own change: a dot a little wider than a node. */
const GLOW_RADIUS = NODE_RADIUS + 0.8;

/** A small green dot on each node that changed, where it is, in a cloud too: one path. */
export function paintGlows(
  context: CanvasRenderingContext2D,
  glows: number[],
  place: (index: number) => ScenePoint | null,
) {
  const path = new Path2D();
  for (const index of glows) {
    const point = place(index);
    if (!point) continue;
    path.moveTo(point.x + GLOW_RADIUS, point.y);
    path.arc(point.x, point.y, GLOW_RADIUS, 0, FULL_CIRCLE);
  }
  context.fillStyle = colors.primary;
  context.fill(path);
}

/**
 * A line from each edge that changed to where it leads now, in `colour`, while it blinks:
 * one path.
 */
export function paintEdges(
  context: CanvasRenderingContext2D,
  edges: readonly EdgeMoment[],
  colour: string,
  place: (index: number) => ScenePoint | null,
  now: number,
) {
  const path = new Path2D();
  for (const edge of edges) {
    const from = isLit(edge.at, now) ? place(edge.source) : null;
    const to = from ? place(edge.target) : null;
    if (!from || !to) continue;
    path.moveTo(from.x, from.y);
    path.lineTo(to.x, to.y);
  }
  context.strokeStyle = colour;
  context.lineWidth = 1;
  context.globalAlpha = 0.8;
  context.stroke(path);
  context.globalAlpha = 1;
}
