/** Parses a size option: bytes, or a number with a K, M or G suffix (powers of 1024). */
export function parseSize(text: string): bigint {
  const match = /^(\d+)([kmg]?)$/i.exec(text.trim());
  if (!match) {
    throw new Error(`size must be bytes or a number with K, M or G suffix, got '${text}'`);
  }
  const shift = { '': 0n, k: 10n, m: 20n, g: 30n }[match[2].toLowerCase()] ?? 0n;
  return BigInt(match[1]) << shift;
}

/** Decimal units with one decimal, as rust/src/platform/progress.rs prints them. */
export function human(bytes: bigint | number): string {
  const count = Number(bytes);
  if (count < 1000) return `${count} B`;
  const units = ['KB', 'MB', 'GB', 'TB', 'PB', 'EB'];
  let unit = 0;
  let value = count / 1000;
  while (value >= 999.95 && unit < units.length - 1) {
    value /= 1000;
    unit++;
  }
  return `${value.toFixed(1)} ${units[unit]}`;
}

/** A whole number with thousands separators. */
export function num(value: bigint | number): string {
  return value.toLocaleString('en');
}

export function hex2(byte: number): string {
  return byte.toString(16).padStart(2, '0');
}

/** A whole number from a text field, kept within `min..=max`; `fallback` when it isn't one. */
export function whole(text: string, min: number, max: number, fallback = min): number {
  const value = Math.floor(Number(text));
  if (text.trim() === '' || !Number.isFinite(value)) return fallback;
  return Math.max(min, Math.min(max, value));
}
