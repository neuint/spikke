import type { NavGroup } from '../../../components';

export const TITLE = 'spikke monitor: your replicas, their traffic, the network and its bytes';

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
        label: '2. Architecture',
      },
      {
        id: 's3',
        label: '3. Screen 1: machine and traffic',
      },
      {
        id: 's4',
        label: '4. Screen 2: the network in its space',
      },
      {
        id: 's5',
        label: '5. Screen 3: bytes',
      },
      {
        id: 's6',
        label: '6. The HTTP interface',
      },
      {
        id: 's7',
        label: '7. Safety and cost',
      },
      {
        id: 's8',
        label: '8. What changes in the code',
      },
      {
        id: 's9',
        label: '9. Build order',
      },
      {
        id: 's10',
        label: '10. Questions that change the design',
      },
    ],
  },
];
