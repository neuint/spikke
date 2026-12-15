import { useState } from 'react';
import { attempt, Choice, Controls, Field, Lab, Out } from '../../../components';
import { Alert, Button, Checkbox, Progress } from '../../../ds';
import {
  CONNECT_HOST_BYTES,
  CONNECT_LIST_BYTES,
  connectRecordWords,
  EDIT_HOST_BYTES,
  EDITED_HOST_BYTES,
  editRecordWords,
  fileBarrier,
  headsBytes,
  type Lists,
  listEntryBytes,
  MOVE_HOST_BYTES,
  plan,
  SECTION_RESERVE,
  stagingRecords,
  uniformLists,
} from '../../../model/plan';
import { human, num, parseSize, whole } from '../../../model/sizes';
import { parseSpace } from '../../../model/space';

/** How the synapses are spread over the neurons they lead to. */
type Spread = 'even' | 'one';

type Form = {
  space: string;
  edges: string;
  changes: string;
  connects: boolean;
  spread: Spread;
  targets: string;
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
  changes: '0',
  connects: false,
  spread: 'even',
  targets: '',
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
  { label: 'A model with change', form: { ...BASE, space: '1024x1024x64', changes: '4' } },
  { label: 'A model with connect', form: { ...BASE, space: '1024x1024x64', connects: true } },
  {
    label: 'Every synapse to one neuron',
    form: { ...BASE, spread: 'one', gpuBudget: '8M' },
  },
  { label: 'A budget too small', form: { ...BASE, gpuBudget: '32' } },
  { label: 'Lists bigger than the GPU budget', form: { ...BASE, gpuBudget: '2M' } },
];
const ABOUT = {
  gpu: 'The whole graph goes to the GPU at once.',
  ram: 'The graph is held in RAM and goes to the GPU a chunk at a time.',
  file: 'The graph stays in the file; one chunk at a time passes through RAM and the GPU.',
};

function compute(form: Form) {
  const space = parseSpace(form.space);
  const edges = BigInt(whole(form.edges, 1, Number.MAX_SAFE_INTEGER, 1));
  const changes = BigInt(whole(form.changes, 0, 16, 0));
  const totalRam = parseSize(form.ram);
  // A whole network's new file lists every synapse, an entry of S + 6 = 2·D + 12 bytes each.
  // Spread evenly, every neuron has EDGES synapses leading to it, as on average; or every synapse
  // leads to neuron 0, so the chunk that holds it has the largest view there is. A run plans
  // from the file's own lists (`ListSizes`), whose longest consecutive ones decide the views.
  const perNeuron = edges * (space.edge + 6n);
  const uniform = uniformLists(space.total, perNeuron);
  const shape: Lists =
    form.spread === 'even'
      ? uniform
      : {
          section: uniform.section,
          largestView: chunk =>
            chunk === 0n
              ? 0n
              : headsBytes(chunk < space.total ? chunk : space.total) + space.total * perNeuron,
        };
  // The free pointer, a head per neuron and the entries; or the length given, holes included.
  const section = form.targets.trim() ? parseSize(form.targets) : uniform.section;
  // A run's barriers: every synapse may move, every neuron set CHANGES destinations and add one.
  const barrier = fileBarrier(space.total, edges, changes, form.connects);
  const planned = plan({
    nodes: space.total,
    edges,
    edge: space.edge,
    dimensions: space.used,
    changes,
    connects: form.connects,
    lists: { section, largestView: shape.largestView },
    barrier,
    totalRam,
    ramBudget: form.ramBudget.trim() ? parseSize(form.ramBudget) : undefined,
    gpuBudget: form.gpuBudget.trim() ? parseSize(form.gpuBudget) : undefined,
    maxBuffer: parseSize(form.buffer),
    maxBinding: parseSize(form.binding),
    shared: form.shared,
  });
  return { space, edges, changes, totalRam, section, perNeuron, shape, barrier, planned };
}

/** The planner of `domain/plan/`, with every bound on the chunk size shown. */
export function PlannerLab() {
  const [form, setForm] = useState<Form>(BASE);
  const set = (key: keyof Form) => (value: string) => setForm(old => ({ ...old, [key]: value }));
  const result = attempt(() => compute(form));
  const value = result.value;

  let meters: [string, bigint][] = [];
  let lines: string[] = [];
  if (value) {
    const { space, edges, changes, totalRam, section, perNeuron, shape, barrier, planned } = value;
    const entry = listEntryBytes(space.used);
    const connectWords = form.connects ? connectRecordWords(space.used) : 0n;
    meters = [...planned.bounds, ['neurons in the graph', space.total]];
    const file = planned.error === undefined && planned.tier === 'file';
    lines = [
      `bytes per neuron     17 + ${space.edge}·${edges} = ${planned.perNode}   (a synapse is 6 + 2·${space.used} = ${space.edge} bytes in ${space.used} dimension${space.used === 1 ? '' : 's'})`,
      `graph                ${num(space.total)} × ${planned.perNode} = ${human(planned.graph)}`,
      `GPU per neuron       ${planned.perNode} + ${edges}·4 + ${changes}·${editRecordWords(space.used)}·4 + ${connectWords}·4 = ${planned.gpuPerNode}   (an index for each synapse a tick changes, room for CHANGES edit records of 2·${space.used} + 6 words, and with connect for a synapse to add of ${space.used} + 1 words; a staging buffer of at most 16 MiB and the view of the chunk's lists come on top)`,
      `RAM budget           ${human(planned.ram)}${form.ramBudget.trim() ? '' : `  (half of ${human(totalRam)})`}`,
      `GPU budget           ${human(planned.gpu)}${form.gpuBudget.trim() ? '' : form.shared ? '  (min of max buffer and a quarter of the RAM budget)' : '  (the max buffer)'}`,
      `binding cap          ${human(planned.bindingCap)}  (min of max binding, max buffer, 4 GiB − 4)`,
      `host copies/chunk    ${planned.copies}  (chunk + read-back${file ? ' + file read' : ''})${form.shared ? `, + ${planned.gpuPerNode} bytes per neuron: the GPU's buffers are RAM here` : ''}`,
      `a tick's edits       ${changes} · ${num(space.total)} · ${EDIT_HOST_BYTES} = ${human(planned.edits)}  (held in host memory whole, in every tier: the chunks get the RAM budget less them)`,
      `a tick's connects    ${form.connects ? `${num(space.total)} · ${CONNECT_HOST_BYTES} = ${human(planned.connects)}  (one synapse to add per neuron, held in host memory until the barrier, like the edits)` : '0  (the model has no connect)'}`,
      `synapseTarget        ${human(section)}${form.targets.trim() ? '' : `  (a new file's: 8 + 8·${num(space.total)} + ${num(space.total)}·${edges}·${space.edge + 6n})`}`,
      form.spread === 'even'
        ? `lists per neuron     ${edges}·(2·${space.used} + 12) = ${perNeuron}  (assumed: every neuron has EDGES synapses leading to it; a run plans from the file's own lists)`
        : `lists               all ${num(space.total)}·${edges} entries in the list of neuron 0: the chunk that holds it has a view of them all`,
      `lists as they grow   ${SECTION_RESERVE} × ${human(section)} + ${num(barrier.moves + barrier.connects)}·${entry} = ${human(planned.section)}  (kept whole in RAM for a run: the section, room for it to double as synapses move, and an entry for every synapse that moves or is added at the one barrier that may pass the room before the run stops)`,
      `lists for the run    ${human(planned.sectionRam)}  (${form.shared ? "that twice, for the GPU's views are RAM here, " : 'that, '}a u32 a synapse for the list it is in, and what a barrier holds: ${MOVE_HOST_BYTES} bytes for each synapse that moves, ${EDITED_HOST_BYTES} for each edit's destination${form.connects ? `, ${CONNECT_LIST_BYTES} for each synapse to add` : ''}; the chunks get the RAM budget less it; create keeps none)`,
    ];
    if (planned.error === undefined) {
      if (planned.ramTierHost !== undefined) {
        lines.push(
          `fits in RAM?         ${human(planned.graph)} + ${human(planned.sectionRam)} + ${human(planned.edits + planned.connects)} + ${human(planned.ramTierHost)} ${planned.fitsRam ? '≤' : '>'} ${human(planned.ram)}  →  ${planned.fitsRam ? 'yes' : 'no: file tier'}`,
        );
      }
      lines.push(
        `chunk                min of the bounds = ${num(planned.raw)}${planned.cap !== planned.raw ? `, rounded down to a multiple of 4 = ${num(planned.cap)}` : ''}`,
        `view of a chunk      ${SECTION_RESERVE} × (8 + 8·${num(planned.cap)} + ${form.spread === 'even' ? `${num(planned.cap)}·${perNeuron}` : `${num(space.total)}·${perNeuron}`}) = ${human(planned.views)}  (the GPU holds only the lists of the chunk it runs, with room for them to double: the largest view, ${human(shape.largestView(planned.cap))}, and as much again, with the chunk in the GPU budget)`,
        `staging buffer       ${human(stagingRecords(space.edge, edges, planned.cap) * ((space.edge + 3n) / 4n) * 4n)}  (the changed synapses' records, gathered in batches)`,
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
        <Field
          label="Model's CHANGES"
          width="s"
          placeholder="0"
          value={form.changes}
          onChange={set('changes')}
        />
        <Field
          label="synapseTarget"
          width="s"
          placeholder="a new file's"
          value={form.targets}
          onChange={set('targets')}
        />
        <Checkbox
          checked={form.connects}
          onChange={connects => setForm(old => ({ ...old, connects }))}>
          The model has connect
        </Checkbox>
        <Choice<Spread>
          label="The synapses lead"
          options={[
            { value: 'even', label: 'evenly' },
            { value: 'one', label: 'all to neuron 0' },
          ]}
          value={form.spread}
          onChange={spread => setForm(old => ({ ...old, spread }))}
        />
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
