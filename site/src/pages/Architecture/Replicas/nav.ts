import type { NavGroup } from '../../../components';

export const TITLE = 'spikke: replicas, first result wins, and quorum';

export const NAV: NavGroup[] = [
  {
    title: 'Sections',
    links: [
      {
        id: 's1',
        label: '1. Requirements, as understood',
      },
      {
        id: 's2',
        label: '2. The whole picture, from the run down to the GPU',
      },
      {
        id: 's3',
        label: '3. See it run: two shards, three replicas each',
      },
      {
        id: 's4',
        label: '4. One tick of one shard',
      },
      {
        id: 's5',
        label: '5. Choosing R and Q',
      },
      {
        id: 's6',
        label: '6. The network between continents',
      },
      {
        id: 's7',
        label: '7. What can go wrong',
      },
      {
        id: 's8',
        label: "8. See it run: one replica's tick on the CPU and the GPU",
      },
      {
        id: 's9',
        label: '9. What changes in the code',
      },
      {
        id: 's10',
        label: '10. Build order',
      },
      {
        id: 's11',
        label: '11. Questions that change the design',
      },
    ],
  },
];
