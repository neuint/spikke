// How a chunk becomes workgroups, as `Gpu::dispatch` in rust/src/platform/gpu/ does it.

export const NEURONS_PER_INVOCATION = 4;

export type Dispatch = {
  invocations: number;
  groups: number;
  x: number;
  y: number;
  launched: number;
  idle: number;
};

export function dispatch(
  neurons: number,
  workgroupSize: number,
  maxPerDimension: number,
): Dispatch {
  if (!Number.isInteger(neurons) || neurons < 1 || neurons > 4294967295) {
    throw new Error('a chunk holds 1 to 4 294 967 295 neurons (the shader counts them in 32 bits)');
  }
  if (!(workgroupSize >= 1) || !(maxPerDimension >= 1)) throw new Error('sizes must be at least 1');
  const invocations = Math.ceil(neurons / NEURONS_PER_INVOCATION);
  const groups = Math.ceil(invocations / workgroupSize);
  const x = Math.min(groups, maxPerDimension);
  const y = Math.ceil(groups / x);
  if (y > maxPerDimension) {
    throw new Error(`${groups} workgroups exceed the device limit of ${maxPerDimension}²`);
  }
  const launched = x * y * workgroupSize;
  return { invocations, groups, x, y, launched, idle: launched - invocations };
}
