// Helpers of the two animations of this page. They draw many small parts sixty times a second,
// so they build and change the SVG directly instead of going through React.

const NS = 'http://www.w3.org/2000/svg';

export type Point = [number, number];

export function make(
  tag: string,
  attrs: Record<string, string | number>,
  parent: Element,
  text?: string,
): SVGElement {
  const node = document.createElementNS(NS, tag);
  for (const [key, value] of Object.entries(attrs)) node.setAttribute(key, String(value));
  if (text !== undefined) node.textContent = text;
  parent.appendChild(node);
  return node;
}

/** The point at `share` (0 to 1) of the way along a line through `points`. */
export function along(points: Point[], share: number): Point {
  const lengths: number[] = [];
  let total = 0;
  for (let i = 1; i < points.length; i++) {
    lengths.push(Math.hypot(points[i][0] - points[i - 1][0], points[i][1] - points[i - 1][1]));
    total += lengths[i - 1];
  }
  let left = share * total;
  for (let i = 0; i < lengths.length; i++) {
    if (left <= lengths[i] || i === lengths.length - 1) {
      const s = lengths[i] === 0 ? 0 : Math.min(1, left / lengths[i]);
      return [
        points[i][0] + (points[i + 1][0] - points[i][0]) * s,
        points[i][1] + (points[i + 1][1] - points[i][1]) * s,
      ];
    }
    left -= lengths[i];
  }
  return points[points.length - 1];
}

export const ease = (s: number) => s * s * (3 - 2 * s);
