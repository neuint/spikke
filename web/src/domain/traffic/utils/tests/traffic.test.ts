import { formatMinutes, historyTotals, lastSample, sparklinePoints } from '../index';

describe('traffic', () => {
  it('scales a series into the box, largest value on top', () => {
    expect(sparklinePoints([0, 5, 10], 100, 20)).toBe('0.0,20.0 50.0,10.0 100.0,0.0');
  });

  it('draws nothing for no samples', () => {
    expect(sparklinePoints([], 100, 20)).toBe('');
    expect(lastSample([])).toBeUndefined();
  });

  it('sums a history and names its length', () => {
    const minutes = [
      { minute: 10, inBytes: 100, outBytes: 40 },
      { minute: 11, inBytes: 0, outBytes: 9 },
    ];
    expect(historyTotals(minutes)).toEqual({ inBytes: 100, outBytes: 49 });
    expect(historyTotals([])).toEqual({ inBytes: 0, outBytes: 0 });
    expect(formatMinutes(45)).toBe('45 min');
    expect(formatMinutes(120)).toBe('2 h');
    expect(formatMinutes(90)).toBe('1 h 30 min');
  });
});
