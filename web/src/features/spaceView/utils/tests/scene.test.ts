import { indexOf, positionOf, projectionMatrix } from '@domain/space';
import { ViewMode } from '../../enums';
import {
  buildScene,
  canOrbit,
  initialCamera,
  isInRanges,
  MAX_ZOOM,
  MIN_ZOOM,
  panned,
  pickNeuron,
  placeNeuron,
  sliceOf,
  stepsFor,
  zoomed,
  zoomedAt,
} from '../scene';

describe('scene', () => {
  it('slices only dimensions past the third, and only in slice mode', () => {
    expect(sliceOf([4, 4, 4, 3, 2], ViewMode.Turn, [1, 1])).toEqual([null, null, null, null, null]);
    expect(sliceOf([4, 4, 4, 3, 2], ViewMode.Slice, [1, 9])).toEqual([null, null, null, 1, 1]);
    expect(sliceOf([4, 4, 4], ViewMode.Slice, [1, 1])).toEqual([null, null, null]);
    // Any number of hidden dimensions; one never set shows its first point.
    expect(sliceOf([2, 2, 2, 3, 3, 3, 3], ViewMode.Slice, [1, 2])).toEqual([
      null,
      null,
      null,
      1,
      2,
      0,
      0,
    ]);
  });

  it('draws a flat space from above, centred', () => {
    const sizes = [3, 3];
    const scene = buildScene(
      sizes,
      projectionMatrix(2, 0),
      sliceOf(sizes, ViewMode.Turn, [0, 0]),
      initialCamera(sizes),
      200,
      200,
      100,
    );
    expect(scene).toHaveLength(9);
    const centre = scene.find(point => point.index === 4);
    expect(centre?.x).toBeCloseTo(100);
    expect(centre?.y).toBeCloseTo(100);
  });

  it('draws only the neurons of the slice', () => {
    const sizes = [2, 2, 2, 3];
    const slice = sliceOf(sizes, ViewMode.Slice, [2, 0]);
    const scene = buildScene(
      sizes,
      projectionMatrix(4, 0),
      slice,
      initialCamera(sizes),
      200,
      200,
      100,
    );
    expect(scene.map(point => point.index).sort((a, b) => a - b)).toEqual([
      16, 17, 18, 19, 20, 21, 22, 23,
    ]);
  });

  it('never draws more than the limit', () => {
    const sizes = [10, 10, 10];
    const scene = buildScene(
      sizes,
      projectionMatrix(3, 0),
      sliceOf(sizes, ViewMode.Turn, [0, 0]),
      initialCamera(sizes),
      200,
      200,
      50,
    );
    expect(scene.length).toBeLessThanOrEqual(50);
    expect(scene.length).toBeGreaterThan(25);
  });

  it('zooms around the centre of the view, within limits', () => {
    const sizes = [3, 3];
    const matrix = projectionMatrix(2, 0);
    const slice = sliceOf(sizes, ViewMode.Turn, [0, 0]);
    const fit = initialCamera(sizes);
    const closer = zoomed(fit, 1);
    const corner = (camera: typeof fit) =>
      buildScene(sizes, matrix, slice, camera, 200, 200, 100).find(point => point.index === 0);
    const centre = buildScene(sizes, matrix, slice, closer, 200, 200, 100).find(p => p.index === 4);
    expect(centre?.x).toBeCloseTo(100);
    expect(100 - (corner(closer)?.x ?? 0)).toBeCloseTo((100 - (corner(fit)?.x ?? 0)) * closer.zoom);
    expect(zoomed(zoomed(fit, 1), -1).zoom).toBeCloseTo(1);
    let far = fit;
    let near = fit;
    for (let i = 0; i < 50; i++) {
      far = zoomed(far, -1);
      near = zoomed(near, 1);
    }
    expect(far.zoom).toBe(MIN_ZOOM);
    expect(near.zoom).toBe(MAX_ZOOM);
  });

  it('moves the whole picture when panned', () => {
    const sizes = [3, 3];
    const matrix = projectionMatrix(2, 0);
    const slice = sliceOf(sizes, ViewMode.Turn, [0, 0]);
    const camera = panned(panned(initialCamera(sizes), 30, -10), 5, 5);
    const centre = buildScene(sizes, matrix, slice, camera, 200, 200, 100).find(p => p.index === 4);
    expect(centre?.x).toBeCloseTo(135);
    expect(centre?.y).toBeCloseTo(95);
  });

  it('keeps the neuron under the cursor in place when zooming at it', () => {
    const sizes = [3, 3];
    const matrix = projectionMatrix(2, 0);
    const slice = sliceOf(sizes, ViewMode.Turn, [0, 0]);
    const before = panned(initialCamera(sizes), 12, 7);
    const corner = (camera: typeof before) =>
      buildScene(sizes, matrix, slice, camera, 200, 200, 100).find(point => point.index === 8);
    const at = corner(before);
    const after = zoomedAt(before, 2.5, (at?.x ?? 0) - 100, (at?.y ?? 0) - 100);
    expect(after.zoom).toBeCloseTo(2.5);
    expect(corner(after)?.x).toBeCloseTo(at?.x ?? 0);
    expect(corner(after)?.y).toBeCloseTo(at?.y ?? 0);
  });

  it('does not move the picture when the zoom limit is already reached', () => {
    let camera = initialCamera([3, 3]);
    for (let i = 0; i < 50; i++) camera = zoomed(camera, 1);
    expect(zoomedAt(camera, 2, 40, 40)).toEqual(camera);
  });

  it('orbits only spaces with depth', () => {
    expect(canOrbit([5, 5])).toBe(false);
    expect(canOrbit([5, 5, 5])).toBe(true);
  });

  it('picks the nearest neuron within the radius', () => {
    const points = [
      { index: 1, x: 10, y: 10, depth: 0 },
      { index: 2, x: 30, y: 10, depth: 0 },
    ];
    expect(pickNeuron(points, 27, 11, 14)).toBe(2);
    expect(pickNeuron(points, 100, 100, 14)).toBeNull();
  });

  it('spreads the drawn neurons over the whole of a space too large to draw', () => {
    const sizes = [10, 10];
    const matrix = projectionMatrix(2, 0);
    const slice = sliceOf(sizes, ViewMode.Turn, [0, 0]);
    const camera = initialCamera(sizes);
    expect(stepsFor(sizes, slice, 100)).toEqual([1, 1]);
    expect(stepsFor(sizes, slice, 30)).toEqual([2, 2]);
    const scene = buildScene(sizes, matrix, slice, camera, 200, 200, 30);
    const drawn = scene.map(point => point.index).sort((a, b) => a - b);
    expect(drawn).toHaveLength(25);
    expect(drawn[0]).toBe(0);
    expect(drawn[24]).toBe(88);
    // A neuron between the drawn ones can still be placed, for a selection or a target.
    const placed = placeNeuron(sizes, matrix, camera, 200, 200, 89);
    const neighbour = scene.find(point => point.index === 88);
    expect(placed?.index).toBe(89);
    expect(placed?.y).toBeCloseTo(neighbour?.y ?? Number.NaN);
    expect(placeNeuron(sizes, matrix, camera, 200, 200, 100)).toBeNull();
  });

  it('spreads the drawn neurons along every dimension, whatever the sizes', () => {
    // Every 16th neuron by index would put them all on 4 planes of dimension 0 (x = 0, 16,
    // 32, 48), with the targets of a neuron between them.
    const sizes = [64, 64, 16];
    const slice = sliceOf(sizes, ViewMode.Turn, []);
    expect(stepsFor(sizes, slice, 4096)).toEqual([4, 4, 1]);
    const scene = buildScene(
      sizes,
      projectionMatrix(3, 0),
      slice,
      initialCamera(sizes),
      200,
      200,
      4096,
    );
    expect(scene).toHaveLength(4096);
    for (const [dimension, size] of sizes.entries()) {
      const along = new Set(scene.map(point => positionOf(sizes, point.index)[dimension]));
      expect(along.size).toBe(16);
      expect(Math.max(...along)).toBeGreaterThanOrEqual(size - 4);
    }
  });

  it('draws the whole slice of a dimension that is sliced', () => {
    const sizes = [8, 8, 2, 5];
    const slice = sliceOf(sizes, ViewMode.Slice, [3]);
    // The sliced dimension holds one coordinate, so the others share the whole limit.
    expect(stepsFor(sizes, slice, 128)).toEqual([1, 1, 1, 1]);
    const scene = buildScene(
      sizes,
      projectionMatrix(4, 0),
      slice,
      initialCamera(sizes),
      200,
      200,
      128,
    );
    expect(scene).toHaveLength(128);
    expect(scene.every(point => positionOf(sizes, point.index)[3] === 3)).toBe(true);
  });

  it('tells which neurons are in a list of ranges', () => {
    const ranges = [
      { first: 10, end: 20 },
      { first: 40, end: 41 },
    ];
    expect([9, 10, 19, 20, 40, 41].map(index => isInRanges(ranges, index))).toEqual([
      false,
      true,
      true,
      false,
      true,
      false,
    ]);
  });

  it('draws without perspective: depth moves no neuron on the screen', () => {
    const sizes = [8, 8, 8];
    const matrix = projectionMatrix(3, 0);
    // Looking straight along dimension 2: a column of it is one point on the screen.
    const camera = { yaw: 0, pitch: 0, zoom: 1, panX: 0, panY: 0 };
    const near = placeNeuron(sizes, matrix, camera, 200, 200, indexOf(sizes, [1, 6, 0]));
    const far = placeNeuron(sizes, matrix, camera, 200, 200, indexOf(sizes, [1, 6, 7]));
    expect(far?.depth).not.toBeCloseTo(near?.depth ?? Number.NaN);
    expect(far?.x).toBeCloseTo(near?.x ?? Number.NaN);
    expect(far?.y).toBeCloseTo(near?.y ?? Number.NaN);
  });

  it('keeps every neuron of a large space on the screen', () => {
    const sizes = [100, 100, 30];
    const scene = buildScene(
      sizes,
      projectionMatrix(3, 0),
      sliceOf(sizes, ViewMode.Turn, []),
      initialCamera(sizes),
      800,
      460,
      4096,
    );
    expect(scene.length).toBeGreaterThan(0);
    for (const point of scene) {
      expect(point.x).toBeGreaterThanOrEqual(0);
      expect(point.x).toBeLessThanOrEqual(800);
      expect(point.y).toBeGreaterThanOrEqual(0);
      expect(point.y).toBeLessThanOrEqual(460);
    }
  });
});
