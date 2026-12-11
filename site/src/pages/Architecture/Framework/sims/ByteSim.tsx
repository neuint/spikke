import { useEffect, useRef, useState } from 'react';
import { Controls, Lab, prefersStill, Soft, useFrames } from '../../../../components';
import { Button, Slider } from '../../../../ds';
import { type ByteView, mountByteView, STEPS } from './byteView';

const STEP_SECONDS = 6.5;
/** How long a finished step stays before the next begins, as a share of a step. */
const HOLD = 0.22;

/** One neuron's tick as bytes, moving between the file, RAM and the GPU's buffers. */
export function ByteSim() {
  const picture = useRef<SVGSVGElement>(null);
  const view = useRef<ByteView | null>(null);
  const at = useRef({ step: 0, progress: 0, visible: false });
  const [step, setStep] = useState(0);
  const [playing, setPlaying] = useState(() => !prefersStill());
  const [speed, setSpeed] = useState(1);

  const go = (to: number, progress: number) => {
    const next = (to + STEPS.length) % STEPS.length;
    at.current.step = next;
    at.current.progress = progress;
    setStep(next);
    view.current?.render(next, progress);
  };
  useEffect(() => {
    const element = picture.current;
    if (!element) return;
    view.current = mountByteView(element);
    view.current.render(0, 0);
    // The animation waits while the picture is off the screen, so a step isn't missed.
    const seen = new IntersectionObserver(entries => {
      at.current.visible = entries[0].isIntersecting;
    });
    seen.observe(element);
    return () => seen.disconnect();
  }, []);
  useFrames(seconds => {
    const now = at.current;
    if (!now.visible) return;
    now.progress += (seconds * speed) / STEP_SECONDS;
    if (now.progress >= 1 + HOLD) go(now.step + 1, 0);
    else view.current?.render(now.step, now.progress);
  }, playing);
  const jump = (delta: number) => {
    setPlaying(false);
    go(at.current.step + delta, 1);
  };
  return (
    <Lab title="Watch it: one neuron as bytes">
      <Controls>
        <Button size="small" variant="bordered" onClick={() => jump(-1)}>
          Back
        </Button>
        <Button size="small" onClick={() => setPlaying(on => !on)}>
          {playing ? 'Pause' : 'Play'}
        </Button>
        <Button size="small" variant="bordered" onClick={() => jump(1)}>
          Next
        </Button>
        <Slider
          className="w-m"
          label="Speed"
          min={0.25}
          max={3}
          step={0.25}
          value={speed}
          onChange={setSpeed}
        />
        <Soft>
          step {step + 1} of {STEPS.length}
        </Soft>
      </Controls>
      <div className="out caption" aria-live="polite">
        <b>{STEPS[step].title}</b>
        {'\n'}
        {STEPS[step].text}
      </div>
      <div className="scroll">
        <svg
          ref={picture}
          className="drawing"
          viewBox="0 0 940 622"
          role="img"
          aria-label="Animated byte-level view of one neuron on the CPU and the GPU"
        />
      </div>
    </Lab>
  );
}
