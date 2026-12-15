import { useState } from 'react';
import { Choice, Controls, Lab, Out, Soft, useInterval } from '../../../components';
import { Button, Progress } from '../../../ds';

const CHUNKS = 4;

type Command = 'new' | 'inplace';
type Tier = 'ram' | 'file';
type Cell = 'none' | 'zero' | 'old' | 'new' | 'busy';
type Status = 'none' | 'writing' | 'complete';
/** What Ctrl-C does during a step; `null` when the run finishes anyway. */
type Stop = { text: string; removes?: boolean } | null;
type Step = {
  title: string;
  text: string;
  stop: Stop;
  status: Status;
  file: Cell[];
  ram: Cell[];
  gpu: string | null;
};

const LABEL: Record<Cell, string> = {
  none: '',
  zero: 'zeros',
  old: 'old',
  new: 'new',
  busy: 'on GPU',
};
const STATUS: Record<Status, string> = {
  none: 'no file',
  writing: 'being written',
  complete: 'complete',
};

/** Every step of a run, each with the state of the file, RAM and the GPU after it. */
function build(command: Command, tier: Tier): Step[] {
  const fresh = command === 'new';
  let status: Status = fresh ? 'none' : 'complete';
  const file: Cell[] = Array(CHUNKS).fill(fresh ? 'none' : 'old');
  const ram: Cell[] = Array(CHUNKS).fill('none');
  let gpu: string | null = null;
  const steps: Step[] = [];
  const snap = (title: string, text: string, stop: Stop) =>
    steps.push({ title, text, stop, status, file: [...file], ram: [...ram], gpu });
  const untouched: Stop = { text: fresh ? 'Nothing was written.' : 'The file is untouched.' };
  const whileWriting: Stop = fresh
    ? { text: 'The unfinished file is removed.', removes: true }
    : {
        text: 'The file stays marked "being written". The next open says: an earlier run was interrupted while writing this file; its contents are corrupted.',
      };
  const onGpu = (chunk: number) => {
    gpu = `chunk ${chunk}: upload → dispatch → read back → check versions`;
    ram[chunk] = 'busy';
  };
  const begin = () => {
    status = 'writing';
    if (fresh) {
      file.fill('zero');
      snap(
        'Create the file',
        'At full size (zeros), with status "being written", synced. Only now does a file exist.',
        whileWriting,
      );
    } else {
      snap(
        'Mark the file "being written"',
        'The warning is printed, the status is set and synced before any data is written.',
        whileWriting,
      );
    }
  };
  const lastOr = (chunk: number) => (chunk === CHUNKS - 1 ? null : whileWriting);
  // A tick is never left half done: the first Ctrl-C ends the run at the end of the tick.
  const inTickRam: Stop = fresh
    ? untouched
    : {
        text: 'The tick is finished first. Then the run ends: it writes the file at this tick and says "stopped by Ctrl-C". A second Ctrl-C quits at once with the file untouched.',
      };
  const inTickFile: Stop = fresh
    ? whileWriting
    : {
        text: 'The tick is finished first, since the file is whole only between two ticks. Then the run ends and marks the file complete. A second Ctrl-C quits at once and leaves it marked "being written".',
      };

  if (fresh) {
    snap(
      'Check',
      'The path must not exist, its folder must, and the disk must have room for the whole file. Then the plan is printed.',
      untouched,
    );
  } else {
    snap(
      'Open and check',
      'Lock the file, read and validate its header, compare free disk space with its size. Then the plan is printed.',
      untouched,
    );
  }
  if (tier === 'ram') {
    if (fresh) {
      ram.fill('zero');
      snap(
        'Zeroed records in RAM',
        'A new graph starts as zeros: both sections are allocated in RAM.',
        untouched,
      );
    } else {
      ram.fill('old');
      snap('Load the whole file into RAM', 'Both sections are read, in 64 MiB slices.', untouched);
    }
    for (let chunk = 0; chunk < CHUNKS; chunk++) {
      onGpu(chunk);
      snap(
        `Process chunk ${chunk} on the GPU`,
        'The chunk is uploaded from RAM, the shader runs, the result is read back into the same RAM and checked.',
        inTickRam,
      );
      ram[chunk] = 'new';
      gpu = null;
    }
    begin();
    for (let chunk = 0; chunk < CHUNKS; chunk++) {
      file[chunk] = 'new';
      snap(
        `Write chunk ${chunk}`,
        'Its neuron range and its synapse range are written, in 64 MiB slices.',
        lastOr(chunk),
      );
    }
  } else {
    begin();
    for (let chunk = 0; chunk < CHUNKS; chunk++) {
      ram[chunk] = fresh ? 'zero' : 'old';
      snap(`Read chunk ${chunk} from the file`, 'Only this chunk is in RAM.', inTickFile);
      onGpu(chunk);
      snap(`Process chunk ${chunk} on the GPU`, 'Upload, dispatch, read back, check.', inTickFile);
      ram[chunk] = 'none';
      gpu = null;
      file[chunk] = 'new';
      snap(
        `Write chunk ${chunk} back`,
        'Its place in the file now holds the new neuron records. RAM is free for the next chunk.',
        chunk === CHUNKS - 1 ? null : inTickFile,
      );
    }
  }
  snap('Sync', 'Everything written is forced to the disk (fsync).', null);
  status = 'complete';
  snap('Mark complete', 'The status is cleared. Only now is the file valid again. Done.', null);
  return steps;
}

/** A run as a film: where the data is at each step, and what Ctrl-C does there. */
export function FlowLab() {
  const [command, setCommand] = useState<Command>('new');
  const [tier, setTier] = useState<Tier>('ram');
  const [at, setAt] = useState(0);
  const [playing, setPlaying] = useState(false);
  const [stopped, setStopped] = useState<Stop>(null);
  const [finished, setFinished] = useState(false);

  const steps = build(command, tier);
  const last = steps.length - 1;
  const step = steps[Math.min(at, last)];
  const reset = () => {
    setPlaying(false);
    setAt(0);
    setStopped(null);
    setFinished(false);
  };
  useInterval(
    () => {
      if (at >= last) setPlaying(false);
      else setAt(at + 1);
    },
    900,
    playing,
  );
  const play = () => {
    if (playing) return setPlaying(false);
    if (stopped || at >= last) reset();
    setPlaying(true);
  };
  const interrupt = () => {
    setPlaying(false);
    if (step.stop) return setStopped(step.stop);
    setAt(last);
    setFinished(true);
  };
  const removed = stopped?.removes === true;
  const status: Status = removed ? 'none' : step.status;
  const shown = (cell: Cell, hide: boolean) => (hide || cell === 'none' ? undefined : cell);
  return (
    <Lab title="Watch it: a run, step by step">
      <Controls>
        <Choice
          label="Command"
          value={command}
          onChange={next => {
            setCommand(next);
            reset();
          }}
          options={[
            { value: 'new', label: 'Create a new file' },
            { value: 'inplace', label: 'Process in place' },
          ]}
        />
        <Choice
          label="Tier"
          value={tier}
          onChange={next => {
            setTier(next);
            reset();
          }}
          options={[
            { value: 'ram', label: 'gpu / ram tier' },
            { value: 'file', label: 'file tier' },
          ]}
        />
      </Controls>
      <Controls>
        <Button size="small" onClick={play}>
          {playing ? '❚❚ Pause' : '▶ Play'}
        </Button>
        <Button
          size="small"
          variant="bordered"
          onClick={() => {
            setPlaying(false);
            if (!stopped && at < last) setAt(at + 1);
          }}>
          Step
        </Button>
        <Button size="small" variant="bordered" onClick={reset}>
          Reset
        </Button>
        <Button
          size="small"
          variant="bordered"
          type="danger"
          disabled={stopped !== null || at >= last}
          onClick={interrupt}>
          Ctrl-C now
        </Button>
        <Soft>
          step {at + 1} of {steps.length}
        </Soft>
      </Controls>
      <Progress value={(100 * (at + 1)) / steps.length} />
      <div className="lanes">
        <div>File</div>
        <div className="cells">
          <div className={`head${status === 'none' ? '' : ` ${status}`}`}>{STATUS[status]}</div>
          {step.file.map((cell, chunk) => (
            <div key={chunk} className={shown(cell, removed)}>
              {removed ? '' : LABEL[cell]}
            </div>
          ))}
        </div>
        <div>RAM</div>
        <div className="cells">
          <div className="head hidden" />
          {step.ram.map((cell, chunk) => (
            <div key={chunk} className={shown(cell, stopped !== null)}>
              {stopped ? '' : LABEL[cell]}
            </div>
          ))}
        </div>
        <div>GPU</div>
        <div className="cells">
          <div className="head hidden" />
          <div className={step.gpu && !stopped ? 'busy' : undefined}>
            {stopped ? '' : (step.gpu ?? 'idle')}
          </div>
        </div>
      </div>
      <Out>
        {stopped ? (
          <>
            <b>Ctrl-C during "{step.title}".</b> {stopped.text}
          </>
        ) : (
          <>
            {finished && <b>Ctrl-C after the last chunk: the run finishes anyway. </b>}
            <b>{step.title}.</b> {step.text}
          </>
        )}
      </Out>
    </Lab>
  );
}
