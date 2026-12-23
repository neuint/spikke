import { Section } from '@domain/record';

export const SECTION_LABELS: Record<Section, string> = {
  [Section.Nodes]: 'Nodes',
  [Section.Edges]: 'Edges',
  [Section.Inboxes]: 'Inboxes (inputs)',
  [Section.Outputs]: 'Outputs',
};

export const SECTION_SOURCES: Record<Section, string> = {
  [Section.Nodes]: "node section of the file, or the replica's copy of it",
  [Section.Edges]: "edge section of the file, or the replica's copy of it",
  [Section.Inboxes]: 'GPU buffer, read between two ticks',
  [Section.Outputs]: 'GPU buffer, read between two ticks',
};
