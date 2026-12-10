import { formatBytes, formatRate, toHex } from '../format';

describe('format', () => {
  it('formats bytes in binary units', () => {
    expect(formatBytes(0)).toBe('0 B');
    expect(formatBytes(1023)).toBe('1023 B');
    expect(formatBytes(1536)).toBe('1.50 KiB');
    expect(formatBytes(3 * 1024 * 1024)).toBe('3.00 MiB');
  });

  it('formats rates', () => {
    expect(formatRate(2048)).toBe('2.00 KiB/s');
  });

  it('pads hex bytes', () => {
    expect(toHex(0)).toBe('00');
    expect(toHex(255)).toBe('ff');
  });
});
