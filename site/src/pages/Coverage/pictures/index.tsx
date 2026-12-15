import type { Case } from '../catalogue';
import { interruptPicture } from './interrupt';
import { modelPicture } from './model';
import { monitorPicture } from './monitor';
import type { Drawn } from './parts';
import { recordsPicture } from './records';
import { refusalPicture } from './refusal';
import { shardsPicture } from './shards';
import { synapsesPicture } from './synapses';
import { targetsPicture } from './targets';
import { tiersPicture } from './tiers';
import { votesPicture } from './votes';

export type { Drawn } from './parts';

/** The picture of a case, drawn from its detail (and, where it matters, its tiers and mode). */
export function pictureOf(test: Case): Drawn {
  switch (test.picture) {
    case 'tiers':
      return tiersPicture(test, test.detail);
    case 'shards':
      return shardsPicture(test.detail);
    case 'votes':
      return votesPicture(test, test.detail);
    case 'interrupt':
      return interruptPicture(test.detail);
    case 'monitor':
      return monitorPicture(test, test.detail);
    case 'refusal':
      return refusalPicture(test.detail);
    case 'model':
      return modelPicture(test.detail);
    case 'synapses':
      return synapsesPicture(test, test.detail);
    case 'records':
      return recordsPicture(test.detail);
    case 'targets':
      return targetsPicture(test.detail);
  }
}
