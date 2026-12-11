import { useState } from 'react';
import { attempt, Controls, DataTable, Field, Lab, Out, Soft } from '../../../../components';
import { parseSpace } from '../../../../model/space';

const UNITS = ['B', 'KiB', 'MiB', 'GiB', 'TiB', 'PiB'];
/** Bytes in binary units: what has to fit in RAM and on a GPU is counted that way. */
function bytes(value: number): string {
  let unit = 0;
  let left = value;
  while (left >= 1024 && unit < UNITS.length - 1) {
    left /= 1024;
    unit++;
  }
  return `${unit === 0 ? left.toFixed(0) : left.toFixed(left < 10 ? 2 : 1)} ${UNITS[unit]}`;
}
const count = (value: number) => Math.round(value).toLocaleString('en-US');

/** Sizes of a network's parts, whole and for each instance, from the record layout. */
export function SizeCalc() {
  const [space, setSpace] = useState('1024x1024x256');
  const [edgesText, setEdgesText] = useState('40');
  const [channelsText, setChannelsText] = useState('1');
  const [instancesText, setInstancesText] = useState('4');
  const [activityText, setActivityText] = useState('1');
  const [crossText, setCrossText] = useState('5');
  const result = attempt(() => {
    const parsed = parseSpace(space);
    const edges = Number(edgesText);
    const channels = Number(channelsText);
    const instances = Number(instancesText);
    const activity = Number(activityText) / 100;
    const cross = Number(crossText) / 100;
    if (!Number.isInteger(edges) || edges < 1)
      throw new Error('EDGES must be a whole number, at least 1.');
    if (!Number.isInteger(channels) || channels < 1)
      throw new Error('CHANNELS must be a whole number, at least 1.');
    if (!Number.isInteger(instances) || instances < 1)
      throw new Error('Instances must be a whole number, at least 1.');
    if (!(activity >= 0 && activity <= 1))
      throw new Error('The share of neurons with an output must be between 0 and 100.');
    if (!(cross >= 0 && cross <= 1)) throw new Error('Leaving share must be between 0 and 100.');
    const neurons = Number(parsed.total);
    const synapse = Number(parsed.edge);
    const signals = neurons * activity * edges;
    const sent = instances > 1 ? signals * cross * 16 : 0;
    const both = (whole: number, show: (value: number) => string) => [
      show(whole),
      show(whole / instances),
    ];
    return {
      synapse,
      rows: [
        ['Neurons', ...both(neurons, count)],
        ['Neuron section (17 B each)', ...both(17 * neurons, bytes)],
        [
          `Synapse section (${synapse} B each in this space)`,
          ...both(synapse * neurons * edges, bytes),
        ],
        [
          'Inboxes + outputs, on the GPU for the whole run (4 B × CHANNELS + 4 B per neuron)',
          ...both((4 * channels + 4) * neurons, bytes),
        ],
        ['Signals per tick (at most)', ...both(signals, count)],
        ['Sent to other instances per tick (16 B per signal)', ...both(sent, bytes)],
      ],
    };
  });
  return (
    <Lab title="Try it: the size calculator">
      <Controls>
        <Field label="SPACE" value={space} onChange={setSpace} />
        <Field label="EDGES per neuron" width="s" value={edgesText} onChange={setEdgesText} />
        <Field label="CHANNELS" width="s" value={channelsText} onChange={setChannelsText} />
        <Field label="Instances" width="s" value={instancesText} onChange={setInstancesText} />
        <Field
          label="Neurons with an output per tick, %"
          value={activityText}
          onChange={setActivityText}
        />
        <Field label="Synapses leaving their slab, %" value={crossText} onChange={setCrossText} />
      </Controls>
      {result.value ? (
        <DataTable
          head={['', 'Whole network', 'Per instance']}
          numeric={[1, 2]}
          rows={result.value.rows}
        />
      ) : (
        <Out error={result.error} />
      )}
      <Soft>
        Sizes only, computed from the record layout and your percentages. With one instance nothing
        is sent. Speeds depend on your hardware and model and aren't estimated here.
      </Soft>
    </Lab>
  );
}
