import type { Declaration } from '../../../../components';

// The functions a model declares, as `rust/shaders/core/api.wesl` gives them, with what each
// parameter is. The test in `../../tests` compares the declarations with the shader sources.

const NEW_INFO = "The node's new info: what this tick's `node` call returned for it.";
const OUTPUT = "The node's output in this tick: what that `node` call returned beside the info.";
const SAME_CONTEXT =
  "The context this tick's `node` call was given: `position`, `seed`, `tick`, `version` and `firstIncoming`.";

export const MODEL = {
  initNode: {
    name: 'initNode',
    params: [
      {
        name: 'context',
        type: 'NodeContext',
        about:
          'The node being created: its `position` in the space, and its `seed`, a number of its own to pass to `random`. Nothing has run yet, so `tick`, `version` and `firstIncoming` are 0.',
      },
    ],
    returns: 'NodeInfo',
  },
  initEdge: {
    name: 'initEdge',
    params: [
      {
        name: 'context',
        type: 'EdgeContext',
        about:
          "The edge being created: `source`, the node it comes from; `index`, which of that node's edges it is; a `seed` of its own; and `nodeVersion`, the version the set-up files gave its node. `destination` is all zeros, since this function chooses it, and `tick` and `version` are 0.",
      },
    ],
    returns: 'EdgeInit',
  },
  node: {
    name: 'node',
    params: [
      {
        name: 'info',
        type: 'NodeInfo',
        about:
          "The node's 16 info bytes as the tick before left them, four to a word. In a new file: what `initNode` and the set-up files made.",
      },
      {
        name: 'inbox',
        type: 'array<i32, CHANNELS>',
        about:
          'What the node was sent in the tick before: for each channel, the sum of every amount that reached it there, from edges and from outside. Zeros when nothing did.',
      },
      {
        name: 'context',
        type: 'NodeContext',
        about:
          'What a tick knows of the node beside its info: its `position`, its `seed`, the `tick` being run, its `version` byte, and `firstIncoming`, where the list of the edges that lead to it starts.',
      },
    ],
    returns: 'NodeResult',
  },
  edge: {
    name: 'edge',
    params: [
      {
        name: 'info',
        type: 'EdgeInfo',
        about:
          "The edge's 5 info bytes as they were when the tick began: what an edit of this tick sets isn't in them yet.",
      },
      {
        name: 'node',
        type: 'NodeInfo',
        about:
          "The info of the node the edge comes from, as this tick's `node` call returned it: the new info, not the one the tick began with.",
      },
      {
        name: 'output',
        type: 'u32',
        about:
          'The output that `node` call returned. 0 means the node sends nothing, and `edge` is called all the same.',
      },
      {
        name: 'context',
        type: 'EdgeContext',
        about:
          "The edge as the tick began: its `source` and its `destination`, its `index` among its node's edges, its `seed`, the `tick` being run, its `version` byte and its node's, `nodeVersion`.",
      },
    ],
    returns: 'EdgeResult',
  },
  change: {
    name: 'change',
    params: [
      { name: 'info', type: 'NodeInfo', about: NEW_INFO },
      { name: 'output', type: 'u32', about: OUTPUT },
      { name: 'context', type: 'NodeContext', about: SAME_CONTEXT },
      {
        name: 'k',
        type: 'u32',
        about:
          "Which of the node's edits of this tick the call is for: 0, 1, … up to `CHANGES − 1`. The function is called once for each, so branch on `k` to ask for different edits.",
      },
    ],
    returns: 'EdgeChange',
  },
  connect: {
    name: 'connect',
    params: [
      { name: 'info', type: 'NodeInfo', about: NEW_INFO },
      { name: 'output', type: 'u32', about: OUTPUT },
      { name: 'context', type: 'NodeContext', about: SAME_CONTEXT },
    ],
    returns: 'Connection',
  },
} satisfies Record<string, Declaration>;
