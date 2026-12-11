import { useState } from 'react';
import { attempt, Controls, Field, Lab, Out } from '../../../components';
import { Alert, Button, Checkbox, Progress } from '../../../ds';
import { plan } from '../../../model/plan';
import { human, num, parseSize, whole } from '../../../model/sizes';
import { parseSpace } from '../../../model/space';

type Form = {
  space: string;
  edges: string;
  ram: string;
  ramBudget: string;
  gpuBudget: string;
  buffer: string;
  binding: string;
  shared: boolean;
};

const BASE: Form = {
  space: '64x64x16',
  edges: '3',
  ram: '16G',
  ramBudget: '',
  gpuBudget: '',
  buffer: '4G',
  binding: '4G',
  shared: true,
};
const PRESETS: { label: string; form: Form }[] = [
  { label: 'Small graph', form: BASE },
  { label: 'Bigger than the GPU', form: { ...BASE, space: '1024x1024x64', ram: '64G' } },
  { label: 'Bigger than RAM', form: { ...BASE, space: '2048x2048x256' } },
  { label: 'A budget too small', form: { ...BASE, gpuBudget: '32' } },
];
const ABOUT = {
  gpu: 'The whole graph goes to the GPU at once.',
  ram: 'The graph is held in RAM and goes to the GPU a chunk at a time.',
  file: 'The graph stays in the file; one chunk at a time passes through RAM and the GPU.',
};

function compute(form: Form) {
  const space = parseSpace(form.space);
  const edges = BigInt(whole(form.edges, 1, Number.MAX_SAFE_INTEGER, 1));
  const totalRam = parseSize(form.ram);
  const planned = plan({
    nodes: space.total,
    edges,
    edge: space.edge,
    totalRam,
    ramBudget: form.ramBudget.trim() ? parseSize(form.ramBudget) : undefined,
    gpuBudget: form.gpuBudget.trim() ? parseSize(form.gpuBudget) : undefined,
    maxBuffer: parseSize(form.buffer),
    maxBinding: parseSize(form.binding),
    shared: form.shared,
  });
  return { space, edges, totalRam, planned };
}

/** The planner of `plan.rs`, with every bound on the chunk size shown. */
export function PlannerLab() {
  const [form, setForm] = useState<Form>(BASE);
  const set = (key: keyof Form) => (value: string) => setForm(old => ({ ...old, [key]: value }));
  const result = attempt(() => compute(form));
  const value = result.value;

  let meters: [string, bigint][] = [];
  let lines: string[] = [];
  if (value) {
    const { space, edges, totalRam, planned } = value;
    meters = [...planned.bounds, ['neurons in the graph', space.total]];
    const file = planned.error === undefined && planned.tier === 'file';
    lines = [
      `bytes per neuron     17 + ${space.edge}·${edges} = ${planned.perNode}   (a synapse is 6 + 2·${space.used} = ${space.edge} bytes in ${space.used} dimension${space.used === 1 ? '' : 's'})`,
      `graph                ${num(space.total)} × ${planned.perNode} = ${human(planned.graph)}`,
      `RAM budget           ${human(planned.ram)}${form.ramBudget.trim() ? '' : `  (half of ${human(totalRam)})`}`,
      `GPU budget           ${human(planned.gpu)}${form.gpuBudget.trim() ? '' : form.shared ? '  (min of max buffer and a quarter of the RAM budget)' : '  (the max buffer)'}`,
      `binding cap          ${human(planned.bindingCap)}  (min of max binding, max buffer, 4 GiB − 4)`,
      `host copies/chunk    ${planned.copies}  (chunk + read-back${file ? ' + file read' : ''}${form.shared ? " + the GPU's copy, which is RAM here" : ''})`,
    ];
    if (planned.error === undefined) {
      if (planned.ramTierHost !== undefined) {
        lines.push(
          `fits in RAM?         ${human(planned.graph)} + ${human(planned.ramTierHost)} ${planned.fitsRam ? '≤' : '>'} ${human(planned.ram)}  →  ${planned.fitsRam ? 'yes' : 'no: file tier'}`,
        );
      }
      lines.push(
        `chunk                min of the bounds = ${num(planned.raw)}${planned.cap !== planned.raw ? `, rounded down to a multiple of 4 = ${num(planned.cap)}` : ''}`,
      );
    }
  }
  const smallest = meters.reduce<bigint>(
    (least, meter) => (meter[1] < least ? meter[1] : least),
    meters[0]?.[1] ?? 0n,
  );
  const scale = (neurons: bigint) => Math.log2(Number(neurons) + 2);
  const top = Math.max(...meters.map(meter => scale(meter[1])), 1);
  const planned = value?.planned;
  return (
    <Lab title="Try it: the planner">
      <Controls>
        {PRESETS.map(preset => (
          <Button
            key={preset.label}
            size="small"
            variant="bordered"
            onClick={() => setForm(preset.form)}>
            {preset.label}
          </Button>
        ))}
      </Controls>
      <Controls>
        <Field label="SPACE" value={form.space} onChange={set('space')} />
        <Field label="EDGES" width="s" value={form.edges} onChange={set('edges')} />
        <Field label="Installed RAM" width="s" value={form.ram} onChange={set('ram')} />
        <Field
          label="--ram-budget"
          width="s"
          placeholder="half"
          value={form.ramBudget}
          onChange={set('ramBudget')}
        />
        <Field
          label="--gpu-budget"
          width="s"
          placeholder="default"
          value={form.gpuBudget}
          onChange={set('gpuBudget')}
        />
        <Field label="GPU max buffer" width="s" value={form.buffer} onChange={set('buffer')} />
        <Field label="GPU max binding" width="s" value={form.binding} onChange={set('binding')} />
        <Checkbox checked={form.shared} onChange={shared => setForm(old => ({ ...old, shared }))}>
          GPU shares memory with the CPU
        </Checkbox>
      </Controls>
      {meters.map(([name, neurons]) => (
        <div key={name} className={`meter${neurons === smallest ? ' win' : ''}`}>
          <span>{name}</span>
          <Progress
            type={neurons === smallest ? 'highlight' : 'secondary'}
            value={Math.max(1, (100 * scale(neurons)) / top)}
          />
          <span>{num(neurons)} neurons</span>
        </div>
      ))}
      <div className="stack">
        {result.error || planned?.error !== undefined ? (
          <Alert type="danger" title="error">
            {result.error ?? planned?.error}
          </Alert>
        ) : (
          planned && (
            <Alert type="primary" title={`tier: ${planned.tier}`}>
              {num(planned.cap)} neurons ({human(planned.cap * planned.perNode)}) per chunk ·{' '}
              {num(planned.chunks)} chunk{planned.chunks === 1n ? '' : 's'}. {ABOUT[planned.tier]}
            </Alert>
          )
        )}
      </div>
      {lines.length > 0 && <Out>{lines.join('\n')}</Out>}
    </Lab>
  );
}
