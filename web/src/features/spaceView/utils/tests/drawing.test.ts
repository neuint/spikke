import { indexOf, projectionMatrix } from '@domain/space';
import { ViewMode } from '../../enums';
import { DrawingKind, drawingFor } from '../drawing';
import { initialCamera, placeNeuron, sliceOf } from '../scene';

const WIDTH = 800;
const HEIGHT = 460;

describe('drawingFor', () => {
  const sizes = [64, 64, 16];
  const matrix = projectionMatrix(3, 0);
  const slice = sliceOf(sizes, ViewMode.Turn, []);

  it('stays a cloud while more neurons than the limit are in view, however far apart', () => {
    // Neighbours 23 pixels apart, but some 20 000 in view: one by one they would be a block.
    const camera = { ...initialCamera(sizes), zoom: 4 };
    const drawing = drawingFor(sizes, matrix, slice, camera, WIDTH, HEIGHT);
    expect(drawing.kind).toBe(DrawingKind.Cloud);
  });

  it('draws a space too dense to tell its neurons apart as a cloud', () => {
    const drawing = drawingFor(sizes, matrix, slice, initialCamera(sizes), WIDTH, HEIGHT);
    expect(drawing.kind).toBe(DrawingKind.Cloud);
    expect(drawing.points.length).toBeLessThanOrEqual(4096);
    expect(drawing.radius).toBeGreaterThan(2.4);
  });

  it('draws every neuron in view once zoomed in, so a target lands on a drawn neuron', () => {
    const camera = { ...initialCamera(sizes), zoom: 12 };
    const drawing = drawingFor(sizes, matrix, slice, camera, WIDTH, HEIGHT);
    expect(drawing.kind).toBe(DrawingKind.Neurons);
    expect(drawing.points.length).toBeLessThanOrEqual(4096);
    const drawn = new Set(drawing.points.map(point => point.index));
    expect(drawn.size).toBe(drawing.points.length);
    // A neuron no sampling grid would have drawn: odd coordinates in every dimension.
    const target = indexOf(sizes, [33, 31, 7]);
    const placed = placeNeuron(sizes, matrix, camera, WIDTH, HEIGHT, target);
    const onScreen =
      placed !== null && placed.x >= 0 && placed.x <= WIDTH && placed.y >= 0 && placed.y <= HEIGHT;
    expect(onScreen).toBe(true);
    expect(drawn.has(target)).toBe(true);
  });

  it('draws a small space neuron by neuron', () => {
    const small = [10, 10];
    const drawing = drawingFor(
      small,
      projectionMatrix(2, 0),
      sliceOf(small, ViewMode.Turn, []),
      initialCamera(small),
      WIDTH,
      HEIGHT,
    );
    expect(drawing.kind).toBe(DrawingKind.Neurons);
    expect(drawing.points).toHaveLength(100);
  });

  it('draws furthest first', () => {
    const camera = { ...initialCamera(sizes), zoom: 12 };
    const { points } = drawingFor(sizes, matrix, slice, camera, WIDTH, HEIGHT);
    expect(points.every((point, at) => at === 0 || points[at - 1].depth >= point.depth)).toBe(true);
  });
});
