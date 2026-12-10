import { Section } from '@domain/record';

export const SECTION_LABELS: Record<Section, string> = {
  [Section.Neurons]: 'Neurons',
  [Section.Synapses]: 'Synapses',
  [Section.Inboxes]: 'Inboxes (inputs)',
  [Section.Outputs]: 'Outputs',
};

export const SECTION_SOURCES: Record<Section, string> = {
  [Section.Neurons]: "node section of the file, or the replica's copy of it",
  [Section.Synapses]: "edge section of the file, or the replica's copy of it",
  [Section.Inboxes]: 'GPU buffer, read between two ticks',
  [Section.Outputs]: 'GPU buffer, read between two ticks',
};
