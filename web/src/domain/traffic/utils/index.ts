import type { TrafficSample } from '../types';

/** SVG polyline points for a series of values, scaled to fit `width` × `height`. */
export function sparklinePoints(values: number[], width: number, height: number): string {
  if (values.length === 0) return '';
  const max = Math.max(1, ...values);
  const step = values.length > 1 ? width / (values.length - 1) : 0;
  return values
    .map((value, i) => `${(i * step).toFixed(1)},${(height - (height * value) / max).toFixed(1)}`)
    .join(' ');
}

export function lastSample(samples: TrafficSample[]): TrafficSample | undefined {
  return samples[samples.length - 1];
}
