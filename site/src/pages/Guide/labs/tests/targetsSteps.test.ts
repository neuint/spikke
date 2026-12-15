import { describe, expect, it } from 'vitest';
import { NO_INDEX, SynapseTargets } from '../../../../model/targets';
import { targetsSteps } from '../targetsSteps';

describe('the steps of the synapseTarget lab', () => {
  const steps = targetsSteps();
  const lists = (targets: SynapseTargets) =>
    [0, 1, 2, 3, 4].map(record => targets.entries(record).map(e => [e.source, e.index]));

  it('appends the walkthrough of domain/synapse_target/', () => {
    const built = steps[6].targets;
    expect(built.used()).toBe(132);
    expect(steps[3].hot).toEqual([76, 54]);
  });

  it('ends every barrier where applyBarrier ends it', () => {
    const whole = new SynapseTargets([5], 5);
    for (const [source, to, index] of [
      [3, 0, 0],
      [1, 2, 0],
      [4, 0, 1],
      [2, 0, 0],
      [0, 4, 1],
      [3, 2, 1],
    ]) {
      whole.append(to, source, index);
    }
    expect(whole.applyBarrier([{ source: 4, index: 1, destination: 1 }]).compacted).toBe(false);
    expect(steps[8].targets.bytes).toEqual(whole.bytes);
    whole.applyBarrier([{ source: 3, index: 0, destination: 3 }], [{ source: 1, to: 3 }]);
    expect(steps[10].targets.bytes).toEqual(whole.bytes);
    const drift = [
      [0, 1, 0],
      [1, 0, 3],
      [2, 0, 1],
      [3, 0, 4],
      [3, 1, 3],
      [4, 1, 2],
    ].map(([source, index, destination]) => ({ source, index, destination }));
    expect(whole.applyBarrier(drift).compacted).toBe(true);
    const last = steps[steps.length - 1];
    expect(last.label).toBe('tick 3: compact');
    expect(last.targets.bytes).toEqual(whole.bytes);
    expect(steps[steps.length - 2].targets.holesBytes()).toBe(8 * 14);
    expect(lists(last.targets)).toEqual([
      [[0, 1]],
      [[2, 0]],
      [[4, 1]],
      [
        [1, NO_INDEX],
        [1, 0],
        [3, 1],
      ],
      [[3, 0]],
    ]);
  });
});
