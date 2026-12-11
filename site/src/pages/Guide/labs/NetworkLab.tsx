import { useEffect, useRef, useState } from 'react';
import { Controls, Lab, Out, prefersStill, Soft, useFrames } from '../../../components';
import { Button, Slider } from '../../../ds';
import { mountNetwork, type Network, type Report } from './network';

/** A toy network in three shards run together, tick after tick: outboxes and the barrier. */
export function NetworkLab() {
  const picture = useRef<SVGSVGElement>(null);
  const chart = useRef<SVGSVGElement>(null);
  const network = useRef<Network | null>(null);
  const stopAtTickEnd = useRef(false);
  const [playing, setPlaying] = useState(() => !prefersStill());
  const [speed, setSpeed] = useState(1);
  const [report, setReport] = useState<Report>({ tick: 0, stats: '' });

  useEffect(() => {
    if (picture.current && chart.current)
      network.current = mountNetwork(picture.current, chart.current, setReport);
  }, []);
  useFrames(seconds => {
    const ended = network.current?.advance(seconds * speed);
    if (ended && stopAtTickEnd.current) {
      stopAtTickEnd.current = false;
      setPlaying(false);
    }
  }, playing);
  return (
    <Lab title="Watch it: three shards run together">
      <Controls>
        <Button
          size="small"
          onClick={() => {
            stopAtTickEnd.current = false;
            setPlaying(on => !on);
          }}>
          {playing ? 'Pause' : 'Play'}
        </Button>
        <Button
          size="small"
          variant="bordered"
          onClick={() => {
            stopAtTickEnd.current = true;
            setPlaying(true);
          }}>
          Next tick
        </Button>
        <Button size="small" variant="bordered" onClick={() => network.current?.restart()}>
          Restart
        </Button>
        <Slider
          size="small"
          className="w-m"
          label="Speed"
          min={0.25}
          max={3}
          step={0.25}
          value={speed}
          onChange={setSpeed}
        />
        <Soft>tick {report.tick}</Soft>
      </Controls>
      <div className="scroll">
        <svg
          ref={picture}
          className="drawing"
          viewBox="0 0 940 500"
          role="img"
          aria-label="Three shards of one small network, tick after tick"
        />
      </div>
      <Out>{report.stats}</Out>
      <div className="scroll">
        <svg
          ref={chart}
          className="drawing"
          viewBox="0 0 940 150"
          role="img"
          aria-label="Which neuron had an output in which tick"
        />
      </div>
    </Lab>
  );
}
