import type { FunctionDoc, Param } from '../../../../components';
import { POSITION_AFTER } from './navigate';

// What a model can call: every function of `rust/shaders/core/api.wesl` but its own `mix`, in
// groups, with what each parameter is, and `positionAfter` of `navigate.wesl`. The test in
// `../../tests` compares the declarations with the files and fails when a function is missing.

const seed: Param = {
  name: 'seed',
  type: 'u32',
  about:
    'Whose number it is: pass `context.seed`, which every neuron and every synapse has of its own, the same in every tick and on every machine.',
};
const dimension: Param = {
  name: 'd',
  type: 'u32',
  about:
    "The dimension, from 0. One the space doesn't have is allowed: a model can be written for more dimensions than the space it runs in.",
};
const neuronInfo: Param = {
  name: 'info',
  type: 'NeuronInfo',
  about: "A neuron's info to read: the `info` a function was given, or a copy of it.",
};
const neuronInfoPointer: Param = {
  name: 'info',
  type: 'ptr<function, NeuronInfo>',
  about:
    "A pointer to the info to change: `&next` of a `var next`. A function's own `info` parameter can't be written, so copy it first: `var next = info;`.",
};
const synapseInfo: Param = {
  name: 'info',
  type: 'SynapseInfo',
  about: "A synapse's info to read: the `info` a function was given, or a copy of it.",
};
const synapseInfoPointer: Param = {
  name: 'info',
  type: 'ptr<function, SynapseInfo>',
  about:
    "A pointer to the info to change: `&next` of a `var next`. A function's own `info` parameter can't be written, so copy it first: `var next = info;`.",
};
const entry: Param = {
  name: 'at',
  type: 'u32',
  about:
    'An entry of the list: `context.firstIncoming`, or what `nextIncoming` returned. Not 0, which is the end of a list, and never a number of your own: it is a cursor for this tick and this neuron only.',
};

export const API_RANDOM: FunctionDoc[] = [
  {
    name: 'random',
    params: [
      seed,
      {
        name: 'salt',
        type: 'u32',
        about:
          'Which of its numbers: a different salt for each number a function needs, or two of them come out the same.',
      },
    ],
    returns: 'u32',
    does: 'A number that looks random and depends only on its two arguments: the same on every machine, in every tick and in every tier.',
  },
  {
    name: 'randomPosition',
    params: [
      seed,
      {
        name: 'salt',
        type: 'u32',
        about:
          "As for `random`. Coordinate `d` is `random(seed, salt · D + d)`, with `D` the dimensions of the space, so pick a salt whose numbers the function's other calls don't use.",
      },
    ],
    returns: 'Position',
    does: 'A position anywhere in the space, each coordinate picked with `random`.',
  },
];

export const API_SPACE: FunctionDoc[] = [
  {
    name: 'getDimensionSize',
    params: [dimension],
    returns: 'u32',
    does: "The size of dimension `d` of the space; 1 for a dimension the space doesn't have.",
  },
  {
    name: 'getCoordinate',
    params: [
      {
        name: 'position',
        type: 'Position',
        about:
          "The position to read: `context.position`, a synapse's `source` or `destination`, or one a helper returned.",
      },
      dimension,
    ],
    returns: 'u32',
    does: "Coordinate `d` of a position; 0 for a dimension the space doesn't have. A `Position` has a coordinate for each dimension of the space the model runs in, so `position[2]` doesn't compile in a sheet: through this function one model runs in spaces of any number of dimensions.",
  },
  {
    name: 'setCoordinate',
    params: [
      {
        name: 'position',
        type: 'ptr<function, Position>',
        about:
          'A pointer to the position to change: `&place` of a `var place`, or of a field of a variable, as in `&edit.source`.',
      },
      dimension,
      {
        name: 'value',
        type: 'u32',
        about:
          "The new coordinate, written as given: nothing here keeps it below the dimension's size.",
      },
    ],
    does: "Sets coordinate `d` of a position; does nothing for a dimension the space doesn't have.",
  },
  POSITION_AFTER,
];

export const API_NEURON_INFO: FunctionDoc[] = [
  {
    name: 'getNeuronI32',
    params: [
      neuronInfo,
      { name: 'at', type: 'u32', about: 'The first of the four bytes: 0 to 12.' },
    ],
    returns: 'i32',
    does: "The 32-bit signed integer in bytes `at` to `at + 3` of a neuron's info, little-endian. It may start at any byte, also where that puts it across two words.",
  },
  {
    name: 'setNeuronI32',
    params: [
      neuronInfoPointer,
      { name: 'at', type: 'u32', about: 'The first of the four bytes: 0 to 12.' },
      { name: 'value', type: 'i32', about: 'The number to write.' },
    ],
    does: "Writes a 32-bit signed integer, little-endian, into bytes `at` to `at + 3` of a neuron's info. The other bytes stay as they are.",
  },
  {
    name: 'getNeuronU8',
    params: [neuronInfo, { name: 'at', type: 'u32', about: 'The byte: 0 to 15.' }],
    returns: 'u32',
    does: "Byte `at` of a neuron's info, as a number from 0 to 255.",
  },
  {
    name: 'setNeuronU8',
    params: [
      neuronInfoPointer,
      { name: 'at', type: 'u32', about: 'The byte: 0 to 15.' },
      {
        name: 'value',
        type: 'u32',
        about: 'The new byte. Only its low 8 bits are kept: 256 writes 0.',
      },
    ],
    does: "Sets byte `at` of a neuron's info. The other bytes stay as they are.",
  },
];

export const API_SYNAPSE_INFO: FunctionDoc[] = [
  {
    name: 'getSynapseI16',
    params: [
      synapseInfo,
      { name: 'at', type: 'u32', about: 'The first of the two bytes: 0 to 3.' },
    ],
    returns: 'i32',
    does: "The 16-bit signed integer in bytes `at` and `at + 1` of a synapse's info, little-endian, as an `i32`: −32 768 to 32 767.",
  },
  {
    name: 'setSynapseI16',
    params: [
      synapseInfoPointer,
      { name: 'at', type: 'u32', about: 'The first of the two bytes: 0 to 3.' },
      {
        name: 'value',
        type: 'i32',
        about:
          'The number to write. Only its low 16 bits are kept, so keep it from −32 768 to 32 767.',
      },
    ],
    does: "Writes a 16-bit signed integer, little-endian, into bytes `at` and `at + 1` of a synapse's info. The other bytes stay as they are.",
  },
  {
    name: 'getSynapseU8',
    params: [synapseInfo, { name: 'at', type: 'u32', about: 'The byte: 0 to 4.' }],
    returns: 'u32',
    does: "Byte `at` of a synapse's info, as a number from 0 to 255.",
  },
  {
    name: 'setSynapseU8',
    params: [
      synapseInfoPointer,
      { name: 'at', type: 'u32', about: 'The byte: 0 to 4.' },
      {
        name: 'value',
        type: 'u32',
        about: 'The new byte. Only its low 8 bits are kept: 256 writes 0.',
      },
    ],
    does: "Sets byte `at` of a synapse's info. The other bytes stay as they are.",
  },
];

export const API_INCOMING: FunctionDoc[] = [
  {
    name: 'nextIncoming',
    params: [entry],
    returns: 'u32',
    does: 'The entry after the one at `at` in its list; 0 at the end of the list.',
  },
  {
    name: 'incomingSource',
    params: [entry],
    returns: 'Position',
    does: 'The neuron the synapse of the entry at `at` comes from.',
  },
  {
    name: 'incomingIndex',
    params: [entry],
    returns: 'u32',
    does: "Which of its source's synapses the entry at `at` is, from 0; `NO_INDEX` for a synapse added with `connect`, which is none of them.",
  },
];

/** Every function a model can call that the guide documents. */
export const API: FunctionDoc[] = [
  ...API_RANDOM,
  ...API_SPACE,
  ...API_NEURON_INFO,
  ...API_SYNAPSE_INFO,
  ...API_INCOMING,
];
