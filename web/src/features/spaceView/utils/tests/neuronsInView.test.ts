import { indexOf, nodeCount, positionOf, projectionMatrix, type Sizes } from '@domain/space';
import { ViewMode } from '../../enums';
import { neuronsInView, VIEW_MARGIN } from '../neuronsInView';
import { type Camera, placeNeuron, sliceOf } from '../scene';

const WIDTH = 300;
const HEIGHT = 200;

/** Every neuron on the slice that is in view, by placing each one: what must be found. */
function byPlacingEach(sizes: Sizes, slice: (number | null)[], camera: Camera, turned: number) {
  const matrix = projectionMatrix(sizes.length, turned);
  const found: number[] = [];
  for (let index = 0; index < nodeCount(sizes); index++) {
    const onSlice = positionOf(sizes, index).every(
      (coordinate, dimension) => slice[dimension] === null || slice[dimension] === coordinate,
    );
    const point = placeNeuron(sizes, matrix, camera, WIDTH, HEIGHT, index);
    if (!onSlice || !point) continue;
    const inside =
      point.x >= -VIEW_MARGIN &&
      point.x <= WIDTH + VIEW_MARGIN &&
      point.y >= -VIEW_MARGIN &&
      point.y <= HEIGHT + VIEW_MARGIN;
    if (inside) found.push(index);
  }
  return found;
}

describe('neuronsInView', () => {
  it('finds exactly the neurons on the screen, from any angle, zoom and position', () => {
    const sizes = [12, 9, 7];
    const slice = sliceOf(sizes, ViewMode.Turn, []);
    for (const camera of [
      { yaw: 0.6, pitch: 0.35, zoom: 1, panX: 0, panY: 0 },
      { yaw: -1.1, pitch: 0.9, zoom: 3, panX: 40, panY: -25 },
      { yaw: 0, pitch: 0, zoom: 6, panX: -120, panY: 60 },
      { yaw: Math.PI / 2, pitch: 0, zoom: 2.5, panX: 0, panY: 0 },
    ]) {
      const found = neuronsInView(sizes, projectionMatrix(3, 0), slice, camera, WIDTH, HEIGHT, 1e6);
      const indices = (found ?? []).map(point => point.index).sort((a, b) => a - b);
      expect(indices).toEqual(byPlacingEach(sizes, slice, camera, 0));
    }
  });

  it('finds the neurons of a slice of a space turned into view', () => {
    const sizes = [6, 5, 4, 3];
    const slice = sliceOf(sizes, ViewMode.Slice, [2]);
    const camera = { yaw: 0.3, pitch: -0.4, zoom: 2, panX: 10, panY: 0 };
    const found = neuronsInView(sizes, projectionMatrix(4, 0.7), slice, camera, WIDTH, HEIGHT, 1e6);
    const indices = (found ?? []).map(point => point.index).sort((a, b) => a - b);
    expect(indices).toEqual(byPlacingEach(sizes, slice, camera, 0.7));
    expect(indices.every(index => positionOf(sizes, index)[3] === 2)).toBe(true);
  });

  it('gives up past the limit', () => {
    const sizes = [64, 64, 16];
    const slice = sliceOf(sizes, ViewMode.Turn, []);
    const camera = { yaw: 0.6, pitch: 0.35, zoom: 1, panX: 0, panY: 0 };
    const matrix = projectionMatrix(3, 0);
    expect(neuronsInView(sizes, matrix, slice, camera, WIDTH, HEIGHT, 1000)).toBeNull();
    expect(neuronsInView(sizes, matrix, slice, camera, WIDTH, HEIGHT, 65536)).toHaveLength(65536);
  });

  it('places each neuron where placeNeuron does', () => {
    const sizes = [10, 10, 10];
    const camera = { yaw: 0.8, pitch: 0.2, zoom: 4, panX: 0, panY: 0 };
    const matrix = projectionMatrix(3, 0);
    const found = neuronsInView(
      sizes,
      matrix,
      sliceOf(sizes, ViewMode.Turn, []),
      camera,
      WIDTH,
      HEIGHT,
      1e6,
    );
    const point = found?.find(each => each.index === indexOf(sizes, [5, 4, 6]));
    const placed = placeNeuron(sizes, matrix, camera, WIDTH, HEIGHT, indexOf(sizes, [5, 4, 6]));
    expect(point?.x).toBeCloseTo(placed?.x ?? Number.NaN);
    expect(point?.y).toBeCloseTo(placed?.y ?? Number.NaN);
    expect(point?.depth).toBeCloseTo(placed?.depth ?? Number.NaN);
  });
});
