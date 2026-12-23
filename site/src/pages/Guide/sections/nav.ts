import type { NavGroup } from '../../../components';

type Group = { title: string; numbered: boolean; sections: [id: string, name: string][] };

/**
 * The sections of the guide, in reading order. This list is the one place a section's number
 * comes from: titles (`title`), the list on the left (`NAV`) and cross-references (`Ref`) are
 * all made from it, so moving a section here renumbers everything.
 */
const GROUPS: Group[] = [
  {
    title: 'Start',
    numbered: false,
    sections: [
      ['top', 'What this guide is'],
      ['quick', 'Quick start'],
      ['levels', 'The levels'],
      ['map', 'Where to read what'],
    ],
  },
  {
    title: 'The data',
    numbered: true,
    sections: [
      ['space', 'The space'],
      ['records', 'Records'],
      ['file', 'The file'],
      ['shards', 'Shards and networks'],
      ['netfile', 'The network file'],
    ],
  },
  {
    title: 'The model',
    numbered: true,
    sections: [
      ['tick', 'A tick: signals and inboxes'],
      ['model', 'Writing a model'],
      ['example', 'A model, step by step'],
      ['change', 'Edges that change'],
      ['targets', 'Edge targets: who leads to a node'],
      ['setup', 'Versions and set-up files'],
    ],
  },
  {
    title: 'A run',
    numbered: true,
    sections: [
      ['plan', 'Planning: tiers and chunks'],
      ['flow', 'The four run flows'],
      ['safety', 'Safety and Ctrl-C'],
      ['feeds', 'Signals in, records out'],
      ['together', 'Shards run together'],
      ['socket', 'Live signals over a WebSocket'],
      ['delay', 'A delay before every tick'],
      ['replicas', 'Replicas, votes and quorum'],
      ['balance', 'A run that diagnoses itself'],
    ],
  },
  {
    title: 'The GPU',
    numbered: true,
    sections: [
      ['host', 'The host side of a GPU step'],
      ['words', 'Bytes in words'],
      ['dispatch', 'Dispatch and invocations'],
      ['shader', 'The shader, line by line'],
    ],
  },
  {
    title: 'Looking at it',
    numbered: true,
    sections: [
      ['monitor', 'The monitor'],
      ['link', 'The encrypted link'],
      ['stitch', 'One network from many machines'],
      ['page', 'The web page'],
    ],
  },
  {
    title: 'Reference',
    numbered: true,
    sections: [
      ['cli', 'Every command and option'],
      ['errors', 'Every refusal and what it means'],
      ['modules', 'Where the code is'],
      ['glossary', 'Words used'],
    ],
  },
];

const NUMBERS = new Map<string, number>();
const NAMES = new Map<string, string>();
let count = 0;
for (const group of GROUPS) {
  for (const [id, name] of group.sections) {
    NAMES.set(id, name);
    if (group.numbered) {
      count += 1;
      NUMBERS.set(id, count);
    }
  }
}

/** The number of section `id`; throws for an id the list above doesn't have, or has unnumbered. */
export function numberOf(id: string): number {
  const number = NUMBERS.get(id);
  if (number === undefined) throw new Error(`the guide has no numbered section '${id}'`);
  return number;
}

/** The title of section `id` as it is printed: its number and its name, or the name alone. */
export function title(id: string): string {
  const name = NAMES.get(id);
  if (name === undefined) throw new Error(`the guide has no section '${id}'`);
  const number = NUMBERS.get(id);
  return number === undefined ? name : `${number} · ${name}`;
}

/** The sections as the list on the left shows them. */
export const NAV: NavGroup[] = GROUPS.map(group => ({
  title: group.title,
  links: group.sections.map(([id]) => ({ id, label: title(id) })),
}));
