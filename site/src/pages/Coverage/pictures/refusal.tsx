import type { RefusalDetail } from '../catalogue';
import type { Phase } from './animate';
import { Box, Caption, type Drawn, span } from './parts';

// A command that is refused: it is typed, spikke checks it before it writes anything, and the
// message the test looks for comes back.

/** Lines of at most `width` characters, cut at spaces where it can. */
function wrap(text: string, width: number): string[] {
  const lines: string[] = [];
  let line = '';
  for (const word of text.split(' ')) {
    if (line && line.length + word.length + 1 > width) {
      lines.push(line);
      line = word;
    } else {
      line = line ? `${line} ${word}` : word;
    }
  }
  if (line) lines.push(line);
  return lines;
}

export function refusalPicture(detail: RefusalDetail): Drawn {
  const phases: Phase[] = [
    { label: 'command', note: `The test runs ${detail.command}.`, seconds: 2.6 },
    {
      label: 'refused',
      note: 'spikke checks the command and what it names before it writes anything, and stops with an error.',
      seconds: 2.4,
    },
    {
      label: 'checked',
      note: `The error holds "${detail.message}"; the rest of what the test asserts is in the list below.`,
      seconds: 3.2,
    },
  ];
  const message = wrap(detail.message, 60);
  const height = 150 + message.length * 16;
  return {
    phases,
    height,
    label: `${detail.command}, refused with ${detail.message}`,
    draw: frame => {
      const typed =
        frame.phase === 0
          ? Math.round(detail.command.length * span(frame.share, 0, 0.9))
          : detail.command.length;
      const refused = frame.phase >= 1;
      return (
        <>
          <Caption>a refusal</Caption>
          <rect className="panel" x={14} y={34} width={600} height={height - 46} rx={4} />
          <text className="cv-ok" x={30} y={62}>
            $ {detail.command.slice(0, typed)}
            {frame.phase === 0 && frame.share < 1 ? '▌' : ''}
          </text>
          {refused &&
            message.map((line, index) => (
              <text key={index} className="t-bad" x={30} y={92 + index * 16}>
                {index === 0 ? '… ' : '  '}
                {line}
                {index === message.length - 1 ? ' …' : ''}
              </text>
            ))}
          <Box
            x={660}
            y={40}
            w={220}
            h={60}
            className={refused ? 'result wrong' : 'box'}
            title="checked first"
            sub={refused ? 'refused' : 'before any write'}
          />
          {frame.phase === 2 && (
            <text className="t-soft" x={30} y={height - 22}>
              the test looks for this text in what the run prints
            </text>
          )}
        </>
      );
    },
  };
}
