import type { NavGroup } from '../../../components';

export const TITLE = 'spikke: the whole architecture, top to bottom';

export const NAV: NavGroup[] = [
  {
    title: 'Sections',
    links: [
      {
        id: 'map',
        label: 'Map: eight levels and one signal through all of them',
      },
      {
        id: 'l1',
        label: '1. Architecture: the run',
      },
      {
        id: 'l2',
        label: '2. Instances: shards and their files',
      },
      {
        id: 'l3',
        label: '3. Replication replicas',
      },
      {
        id: 'l4',
        label: '4. Communications',
      },
      {
        id: 'l5',
        label: '5. Web application monitor',
      },
      {
        id: 'l6',
        label: '6. Rust application',
      },
      {
        id: 'l7',
        label: '7. Parallel computation',
      },
      {
        id: 'l8',
        label: '8. GPU level: neurons, inboxes, outputs, arrays',
      },
      {
        id: 'build',
        label: 'Build order across all three proposals',
      },
    ],
  },
];
