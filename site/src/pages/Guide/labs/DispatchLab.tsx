import { useState } from 'react';
import { attempt, Controls, colour, Field, Lab, Out, Soft, useCanvas } from '../../../components';
import { Button } from '../../../ds';
import { dispatch } from '../../../model/dispatch';
import { num } from '../../../model/sizes';

/** A chunk's neurons as invocations, workgroups and the grid `dispatch_workgroups` gets. */
export function DispatchLab() {
  const [neuronsText, setNeuronsText] = useState('65536');
  const [sizeText, setSizeText] = useState('256');
  const [maxText, setMaxText] = useState('65535');
  const neurons = Number(neuronsText.replace(/[\s,_]/g, ''));
  const size = Math.floor(Number(sizeText));
  const max = Math.floor(Number(maxText));
  const result = attempt(() => dispatch(neurons, size, max));
  const grid = result.value;

  const canvas = useCanvas((context, element) => {
    const W = element.width;
    const H = element.height;
    context.clearRect(0, 0, W, H);
    if (!grid) return;
    // Each bar is a row of the grid: the first rows and the last one when there are many.
    const rows = Math.min(grid.y, 6);
    const height = (H - 8) / rows - 4;
    for (let r = 0; r < rows; r++) {
      const row = grid.y <= 6 || r < rows - 1 ? r : grid.y - 1;
      const full = row < grid.y - 1 ? 1 : (grid.groups - (grid.y - 1) * grid.x) / grid.x;
      const y = 4 + r * (height + 4);
      context.fillStyle = colour('line');
      context.fillRect(4, y, W - 8, height);
      context.fillStyle = colour('primary', 0.85);
      context.fillRect(4, y, (W - 8) * full, height);
      if (row === grid.y - 1) {
        const lastGroup = (grid.invocations - (grid.groups - 1) * size) / size;
        const width = Math.max(3, (W - 8) / Math.min(grid.x, 200));
        context.fillStyle = colour('warning');
        context.fillRect(4 + (W - 8) * full - width, y, width * (1 - lastGroup), height);
      }
    }
  });

  let lines = '';
  let caption = '';
  if (grid) {
    const { invocations, groups, x, y, launched, idle } = grid;
    const sample = Math.min(1000, invocations - 1);
    lines = [
      `invocations   ceil(${num(neurons)} / 4)            = ${num(invocations)}   (4 neurons each)`,
      `workgroups    ceil(${num(invocations)} / ${size})   = ${num(groups)}`,
      `grid          x = min(${num(groups)}, ${num(max)}) = ${num(x)},  y = ceil(${num(groups)} / ${num(x)}) = ${num(y)}   →  dispatch_workgroups(${num(x)}, ${num(y)}, 1)`,
      `launched      ${num(x)} × ${num(y)} × ${size} = ${num(launched)} invocations; ${num(idle)} of them return at the guard`,
      y > 1
        ? `example       gid = (5, ${y - 1}, 0)  →  invocation = gid.x + gid.y · ${num(x)} · ${size} = 5 + ${y - 1} · ${num(x * size)} = ${num(5 + (y - 1) * x * size)}`
        : `example       gid = (${sample}, 0, 0)  →  invocation ${num(sample)}  →  neurons ${num(4 * sample)}..${num(Math.min(neurons, 4 * sample + 4))}`,
    ].join('\n');
    const extra = (100 * (1 - groups / (x * y))).toFixed(2);
    caption = `${y === 1 ? 'One row' : `${num(y)} rows`} of ${num(x)} workgroups${y > 6 ? ' (first rows and the last shown)' : ''}. Green: workgroups with work. Grey: the extra ones a 2D grid brings (${extra} %). Yellow: idle invocations in the last workgroup.`;
  }
  return (
    <Lab title="Try it: how a chunk becomes workgroups">
      <Controls>
        <Field label="Neurons in the chunk" value={neuronsText} onChange={setNeuronsText} />
        <Field label="Workgroup size" width="s" value={sizeText} onChange={setSizeText} />
        <Field label="Max workgroups per dimension" value={maxText} onChange={setMaxText} />
        {[
          ['1 000', '1000'],
          ['65 536', '65536'],
          ['100 million', '100000000'],
        ].map(([label, value]) => (
          <Button key={value} size="small" variant="bordered" onClick={() => setNeuronsText(value)}>
            {label}
          </Button>
        ))}
      </Controls>
      <Out error={result.error}>{lines}</Out>
      <canvas ref={canvas} width={920} height={120} style={{ marginTop: 8 }} />
      <Soft>{caption}</Soft>
    </Lab>
  );
}
