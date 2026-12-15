import type { TrafficMinute, TrafficSample } from '../types';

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

/** Everything received and sent in a run of minutes. */
export function historyTotals(minutes: TrafficMinute[]): { inBytes: number; outBytes: number } {
  let inBytes = 0;
  let outBytes = 0;
  for (const minute of minutes) {
    inBytes += minute.inBytes;
    outBytes += minute.outBytes;
  }
  return { inBytes, outBytes };
}

/** 90 → "1 h 30 min". */
export function formatMinutes(minutes: number): string {
  const hours = Math.floor(minutes / 60);
  const rest = minutes % 60;
  if (hours === 0) return `${rest} min`;
  return rest === 0 ? `${hours} h` : `${hours} h ${rest} min`;
}
