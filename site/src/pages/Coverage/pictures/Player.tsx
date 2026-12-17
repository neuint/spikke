import { Out } from '../../../components';
import { Button, ButtonGroup, Text } from '../../../ds';
import { usePlayer } from './animate';
import { type Drawn, WIDTH } from './parts';

/**
 * A picture with its controls: play or pause, a step back or on, and a button a phase; the note
 * of the phase under it. In the last phase, what the test checks (`checks`) lights up line by line.
 * For a known bug (`intended`) the picture is what the test means to hold, and its checks are
 * marked as not holding yet, never with a tick.
 */
export function Player({
  drawn,
  checks,
  intended = false,
}: {
  drawn: Drawn;
  checks?: string[];
  intended?: boolean;
}) {
  const player = usePlayer(drawn.phases);
  const { frame } = player;
  const last = drawn.phases.length - 1;
  const lit = frame.phase === last ? Math.ceil(frame.share * (checks?.length ?? 0)) : 0;
  return (
    <div ref={player.ref} className="player">
      <div className="player-controls">
        <Button size="small" onClick={player.toggle}>
          {player.playing ? 'Pause' : 'Play'}
        </Button>
        <Button size="small" variant="bordered" onClick={player.back}>
          Back
        </Button>
        <Button size="small" variant="bordered" onClick={player.step}>
          Step
        </Button>
        <ButtonGroup className="buttons">
          {drawn.phases.map((phase, index) => (
            <Button
              key={index}
              size="small"
              variant={index === frame.phase ? 'solid' : 'ghost'}
              type={index === frame.phase ? 'highlight' : 'secondary'}
              aria-current={index === frame.phase ? 'step' : undefined}
              onClick={() => player.jump(index)}>
              {phase.label}
            </Button>
          ))}
        </ButtonGroup>
      </div>
      {intended && (
        <Text type="danger" typing={false} className="wide case-note">
          The intended behaviour: the test is ignored as a known bug, and this does not hold yet.
        </Text>
      )}
      <div className="scroll">
        <svg
          className="picture"
          viewBox={`0 0 ${WIDTH} ${drawn.height}`}
          role="img"
          aria-label={intended ? `The intended behaviour: ${drawn.label}` : drawn.label}>
          {drawn.draw(frame)}
        </svg>
      </div>
      <Out>{drawn.phases[frame.phase].note}</Out>
      {checks && intended && (
        <Text type="danger" typing={false} className="wide case-note">
          What the test means to check, not holding yet:
        </Text>
      )}
      {checks && (
        <ul className={intended ? 'checks intended' : 'checks'}>
          {checks.map((check, index) => (
            <li key={index} className={index < lit ? 'lit' : undefined}>
              {check}
            </li>
          ))}
        </ul>
      )}
    </div>
  );
}
