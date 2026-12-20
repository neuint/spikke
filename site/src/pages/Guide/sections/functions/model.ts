import type { Declaration } from '../../../../components';

// The functions a model declares, as `rust/shaders/core/api.wesl` gives them, with what each
// parameter is. The test in `../../tests` compares the declarations with the shader sources.

const NEW_INFO = "The neuron's new info: what this tick's `neuron` call returned for it.";
const OUTPUT =
  "The neuron's output in this tick: what that `neuron` call returned beside the info.";
const SAME_CONTEXT =
  "The context this tick's `neuron` call was given: `position`, `seed`, `tick`, `version` and `firstIncoming`.";

export const MODEL = {
  initNeuron: {
    name: 'initNeuron',
    params: [
      {
        name: 'context',
        type: 'NeuronContext',
        about:
          'The neuron being created: its `position` in the space, and its `seed`, a number of its own to pass to `random`. Nothing has run yet, so `tick`, `version` and `firstIncoming` are 0.',
      },
    ],
    returns: 'NeuronInfo',
  },
  initSynapse: {
    name: 'initSynapse',
    params: [
      {
        name: 'context',
        type: 'SynapseContext',
        about:
          "The synapse being created: `source`, the neuron it comes from; `index`, which of that neuron's synapses it is; a `seed` of its own; and `neuronVersion`, the version the set-up files gave its neuron. `destination` is all zeros, since this function chooses it, and `tick` and `version` are 0.",
      },
    ],
    returns: 'SynapseInit',
  },
  neuron: {
    name: 'neuron',
    params: [
      {
        name: 'info',
        type: 'NeuronInfo',
        about:
          "The neuron's 16 info bytes as the tick before left them, four to a word. In a new file: what `initNeuron` and the set-up files made.",
      },
      {
        name: 'inbox',
        type: 'array<i32, CHANNELS>',
        about:
          'What the neuron was sent in the tick before: for each channel, the sum of every amount that reached it there, from synapses and from outside. Zeros when nothing did.',
      },
      {
        name: 'context',
        type: 'NeuronContext',
        about:
          'What a tick knows of the neuron beside its info: its `position`, its `seed`, the `tick` being run, its `version` byte, and `firstIncoming`, where the list of the synapses that lead to it starts.',
      },
    ],
    returns: 'NeuronResult',
  },
  synapse: {
    name: 'synapse',
    params: [
      {
        name: 'info',
        type: 'SynapseInfo',
        about:
          "The synapse's 5 info bytes as they were when the tick began: what an edit of this tick sets isn't in them yet.",
      },
      {
        name: 'neuron',
        type: 'NeuronInfo',
        about:
          "The info of the neuron the synapse comes from, as this tick's `neuron` call returned it: the new info, not the one the tick began with.",
      },
      {
        name: 'output',
        type: 'u32',
        about:
          'The output that `neuron` call returned. 0 means the neuron sends nothing, and `synapse` is called all the same.',
      },
      {
        name: 'context',
        type: 'SynapseContext',
        about:
          "The synapse as the tick began: its `source` and its `destination`, its `index` among its neuron's synapses, its `seed`, the `tick` being run, its `version` byte and its neuron's, `neuronVersion`.",
      },
    ],
    returns: 'SynapseResult',
  },
  change: {
    name: 'change',
    params: [
      { name: 'info', type: 'NeuronInfo', about: NEW_INFO },
      { name: 'output', type: 'u32', about: OUTPUT },
      { name: 'context', type: 'NeuronContext', about: SAME_CONTEXT },
      {
        name: 'k',
        type: 'u32',
        about:
          "Which of the neuron's edits of this tick the call is for: 0, 1, … up to `CHANGES − 1`. The function is called once for each, so branch on `k` to ask for different edits.",
      },
    ],
    returns: 'SynapseChange',
  },
  connect: {
    name: 'connect',
    params: [
      { name: 'info', type: 'NeuronInfo', about: NEW_INFO },
      { name: 'output', type: 'u32', about: OUTPUT },
      { name: 'context', type: 'NeuronContext', about: SAME_CONTEXT },
    ],
    returns: 'Connection',
  },
} satisfies Record<string, Declaration>;
