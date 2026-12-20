// One neuron of the built-in model, as `neuron` in rust/shaders/model.wesl computes it.

export type NeuronTick = { potential: number; fired: boolean };

/** A 32-bit signed integer, wrapped around as the shader's `i32` is. */
const i32 = (value: number) => value | 0;

/**
 * One tick: a quarter of the potential leaks away (an integer division, towards zero), the drive
 * and what arrived are added, and at the threshold the neuron fires and starts again from 0.
 */
export function neuronTick(
  potential: number,
  threshold: number,
  drive: number,
  received: number,
): NeuronTick {
  const next = i32(i32(i32(potential - Math.trunc(potential / 4)) + drive) + received);
  return next >= threshold ? { potential: 0, fired: true } : { potential: next, fired: false };
}

/** The neuron after each of `ticks` ticks, sent `received` in every one of them. */
export function neuronRun(
  potential: number,
  threshold: number,
  drive: number,
  received: number,
  ticks: number,
): NeuronTick[] {
  const run: NeuronTick[] = [];
  let now = potential;
  for (let tick = 0; tick < ticks; tick++) {
    const after = neuronTick(now, threshold, drive, received);
    run.push(after);
    now = after.potential;
  }
  return run;
}
