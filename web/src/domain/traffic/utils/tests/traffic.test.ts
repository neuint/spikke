import { lastSample, sparklinePoints } from '../index';

describe('traffic', () => {
  it('scales a series into the box, largest value on top', () => {
    expect(sparklinePoints([0, 5, 10], 100, 20)).toBe('0.0,20.0 50.0,10.0 100.0,0.0');
  });

  it('draws nothing for no samples', () => {
    expect(sparklinePoints([], 100, 20)).toBe('');
    expect(lastSample([])).toBeUndefined();
  });
});
