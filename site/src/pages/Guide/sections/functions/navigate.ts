import type { FunctionDoc, Param } from '../../../../components';

// Every function of `rust/shaders/core/navigate.wesl`, in groups, with what each parameter is.
// The test in `../../tests` compares the declarations with the file and fails when a function is
// missing here.

const index = (buffer: string): Param => ({
  name: 'index',
  type: 'u32',
  about: `A byte of the ${buffer} buffer, counted from the buffer's first byte: that of the chunk on the GPU, not of the file.`,
});
const NODES = index('node');
const EDGES = index('edge');
const leftShift: Param = {
  name: 'leftShift',
  type: 'u32',
  about:
    'How many bits to move the byte up in the result: 0, 8, 16 or 24, the place it has in a wider number.',
};
const byteValue: Param = {
  name: 'value',
  type: 'u32',
  about: 'The new byte: its low 8 bits are kept.',
};
const wordValue: Param = {
  name: 'value',
  type: 'u32',
  about: 'The 32-bit number to write, low byte first.',
};
const n: Param = {
  name: 'n',
  type: 'u32',
  about:
    "A node of the chunk, counted from the chunk's first node (chunk-local), not from the file's or the network's.",
};
const s: Param = {
  name: 's',
  type: 'u32',
  about:
    "An edge of the chunk, counted from the first edge of the chunk's first node (chunk-local): `getEdgeIndex(n, i)`.",
};
const targetsByte: Param = {
  name: 'byte',
  type: 'u32',
  about:
    "A byte of the view of the chunk's lists (binding 16), counted from the view's first byte.",
};
const position = (about: string): Param => ({ name: 'position', type: 'Position', about });

const OWNED = 'The invocation must own every byte of the words it writes.';

export const NAVIGATE_BYTES: FunctionDoc[] = [
  {
    name: 'getByte',
    params: [
      {
        name: 'index',
        type: 'u32',
        about: "A byte of the buffer `isNodes` chooses, counted from the buffer's first byte.",
      },
      {
        name: 'isNodes',
        type: 'bool',
        about: '`true` reads the node buffer (`nodes`), `false` the edge buffer (`edges`).',
      },
      leftShift,
    ],
    returns: 'u32',
    does: 'One byte out of the word it is in, moved `leftShift` bits up. The four readers below are this function with two of its arguments fixed.',
  },
  {
    name: 'getNodesByteLeftShift',
    params: [NODES, leftShift],
    returns: 'u32',
    does: 'A byte of the node buffer, moved `leftShift` bits up: a part of a wider number, ready to be joined with `|`.',
  },
  {
    name: 'getNodesByte',
    params: [NODES],
    returns: 'u32',
    does: 'A byte of the node buffer, 0 to 255.',
  },
  {
    name: 'getEdgesByteLeftShift',
    params: [EDGES, leftShift],
    returns: 'u32',
    does: 'A byte of the edge buffer, moved `leftShift` bits up.',
  },
  {
    name: 'getEdgesByte',
    params: [EDGES],
    returns: 'u32',
    does: 'A byte of the edge buffer, 0 to 255.',
  },
  {
    name: 'getNodesU16',
    params: [NODES],
    returns: 'u32',
    does: 'The little-endian 16-bit number in bytes `index` and `index + 1` of the node buffer. It may lie across two words.',
  },
  {
    name: 'getEdgesU16',
    params: [EDGES],
    returns: 'u32',
    does: 'The little-endian 16-bit number in bytes `index` and `index + 1` of the edge buffer: a coordinate of a "to". It may lie across two words.',
  },
  {
    name: 'getNodesU32',
    params: [NODES],
    returns: 'u32',
    does: 'The little-endian 32-bit number in the four bytes from `index` of the node buffer: one word, or parts of two.',
  },
  {
    name: 'getEdgesU32',
    params: [EDGES],
    returns: 'u32',
    does: 'The little-endian 32-bit number in the four bytes from `index` of the edge buffer: one word, or parts of two.',
  },
  {
    name: 'withByte',
    params: [
      { name: 'word', type: 'u32', about: 'The word as it is now.' },
      {
        name: 'index',
        type: 'u32',
        about:
          "A byte index in a buffer. Only `index % 4` counts: the byte's place in its word, 0 the lowest.",
      },
      byteValue,
    ],
    returns: 'u32',
    does: '`word` with one of its four bytes replaced. It writes nothing: the setters below store what it returns.',
  },
  {
    name: 'setNodesByte',
    params: [NODES, byteValue],
    does: `Sets one byte of the node buffer: reads the word, replaces 8 bits, writes the word. ${OWNED}`,
  },
  {
    name: 'setEdgesByte',
    params: [EDGES, byteValue],
    does: `Sets one byte of the edge buffer, in the same way. ${OWNED}`,
  },
  {
    name: 'setNodesU32',
    params: [NODES, wordValue],
    does: `Sets the four bytes from \`index\` of the node buffer, in one word or across two, and keeps the other bytes of those words. ${OWNED}`,
  },
  {
    name: 'setEdgesU32',
    params: [EDGES, wordValue],
    does: `Sets the four bytes from \`index\` of the edge buffer, in the same way. ${OWNED}`,
  },
];

export const NAVIGATE_NODES: FunctionDoc[] = [
  {
    name: 'getNodeVersion',
    params: [n],
    returns: 'u32',
    does: "A node's version byte: which kind of node it is.",
  },
  {
    name: 'setNodeVersion',
    params: [
      n,
      { name: 'version', type: 'u32', about: 'The new version: its low 8 bits are kept.' },
    ],
    does: `Sets a node's version byte. Only \`create\` calls it: a tick never writes a version. ${OWNED}`,
  },
  {
    name: 'getNodeInfo',
    params: [n],
    returns: 'NodeInfo',
    does: "A node's 16 info bytes, four to a word.",
  },
  {
    name: 'setNodeInfo',
    params: [
      n,
      { name: 'info', type: 'NodeInfo', about: 'The 16 info bytes to store, four to a word.' },
    ],
    does: `Sets a node's 16 info bytes. ${OWNED}`,
  },
  {
    name: 'getNodePosition',
    params: [n],
    returns: 'Position',
    does: 'Where a node is: `positionAfter(getFirstPosition(), n)`. A position is computed, never read.',
  },
];

export const NAVIGATE_EDGES: FunctionDoc[] = [
  {
    name: 'getEdgeIndex',
    params: [
      n,
      { name: 'i', type: 'u32', about: "Which of the node's edges, from 0 to `EDGES − 1`." },
    ],
    returns: 'u32',
    does: 'The chunk-local number of edge `i` of node `n`: `n · edgesPerNode + i`.',
  },
  {
    name: 'getEdgeNode',
    params: [s],
    returns: 'u32',
    does: 'The chunk-local node an edge comes from: `s / edgesPerNode`.',
  },
  {
    name: 'getEdgeFrom',
    params: [s],
    returns: 'Position',
    does: 'The position of the node an edge comes from, its "from": computed from the edge\'s number, since no record stores it.',
  },
  {
    name: 'getEdgeToSize',
    params: [],
    returns: 'u32',
    does: 'The bytes of an edge\'s "to": 2 for each dimension the space uses.',
  },
  {
    name: 'getEdgeSize',
    params: [],
    returns: 'u32',
    does: 'The bytes of one edge record: the version byte, the "to" and 5 info bytes, `6 + 2·D`.',
  },
  {
    name: 'getEdgeVersion',
    params: [s],
    returns: 'u32',
    does: "An edge's version byte: which kind of edge it is.",
  },
  {
    name: 'setEdgeVersion',
    params: [
      s,
      { name: 'version', type: 'u32', about: 'The new version: its low 8 bits are kept.' },
    ],
    does: `Sets an edge's version byte. Only \`create\` calls it. ${OWNED} It does when it owns four consecutive nodes, counted from a multiple of four, and the edge is one of theirs.`,
  },
  {
    name: 'getEdgeTo',
    params: [s],
    returns: 'Position',
    does: 'The position of the node an edge leads to, its "to". The coordinates of dimensions the space doesn\'t use aren\'t stored: they are 0.',
  },
  {
    name: 'setEdgeTo',
    params: [
      s,
      position(
        'Where the edge is to lead. Of each coordinate the low 16 bits are stored, so the caller brings a position outside the space back into it first.',
      ),
    ],
    does: `Sets the position an edge leads to: the coordinates of the dimensions the space uses. ${OWNED}`,
  },
  {
    name: 'getEdgeInfo',
    params: [s],
    returns: 'EdgeInfo',
    does: "An edge's 5 info bytes as two words: bytes 0..4, then the fifth byte in the low 8 bits of the second word, whose other bits are 0.",
  },
  {
    name: 'setEdgeInfo',
    params: [
      s,
      {
        name: 'info',
        type: 'EdgeInfo',
        about:
          'The info to store. Of its second word only the low 8 bits, the fifth byte, are written: the rest is dropped.',
      },
    ],
    does: `Sets an edge's 5 info bytes. ${OWNED}`,
  },
];

export const NAVIGATE_LISTS: FunctionDoc[] = [
  {
    name: 'getTargetsByte',
    params: [targetsByte],
    returns: 'u32',
    does: "One byte of the view of the chunk's lists.",
  },
  {
    name: 'getTargetsU16',
    params: [targetsByte],
    returns: 'u32',
    does: "The little-endian 16-bit number in bytes `byte` and `byte + 1` of the view: a coordinate of an entry's source. It may lie across two words.",
  },
  {
    name: 'getTargetsU32',
    params: [targetsByte],
    returns: 'u32',
    does: "The little-endian 32-bit number in the four bytes from `byte` of the view: an entry's index, or the low word of a link.",
  },
  {
    name: 'getIncomingHead',
    params: [
      {
        name: 'record',
        type: 'u32',
        about:
          "The node's index in the file (not in the chunk, and not in the space): `params.firstNode + n`.",
      },
    ],
    returns: 'u32',
    does: "The byte of the first entry of a node's list in the view, 0 for an empty list. It is what a model gets as `context.firstIncoming`.",
  },
];

export const POSITION_AFTER: FunctionDoc = {
  name: 'positionAfter',
  params: [
    { name: 'start', type: 'Position', about: 'The position to count from.' },
    {
      name: 'steps',
      type: 'u32',
      about: 'How many nodes further in node order; 0 gives `start` itself.',
    },
  ],
  returns: 'Position',
  does: 'The position `steps` nodes after `start`: an addition with carries, dimension 0 counting fastest. Past the last node of the space it goes on from the first.',
};

export const NAVIGATE_SPACE: FunctionDoc[] = [
  {
    name: 'getFirstPosition',
    params: [],
    returns: 'Position',
    does: "The position of the chunk's first node, copied out of its buffer coordinate by coordinate.",
  },
  POSITION_AFTER,
  {
    name: 'isAtOrBefore',
    params: [
      { name: 'a', type: 'Position', about: 'The position asked about.' },
      { name: 'b', type: 'Position', about: 'The position it is compared with.' },
    ],
    returns: 'bool',
    does: 'Whether `a` comes at or before `b` in node order: the highest dimension in which they differ decides.',
  },
  {
    name: 'getNodeIndex',
    params: [position('A position inside the space.')],
    returns: 'u32',
    does: 'The index in the whole network of the node at a position, modulo 2³²: a network may have more nodes than 32 bits count, and the difference of two indices is still exact when it fits.',
  },
  {
    name: 'getLocalNodeIndex',
    params: [position('A position inside the space.')],
    returns: 'u32',
    does: "The chunk-local index of the node at a position, or `NOT_IN_CHUNK` when the chunk being run doesn't hold it.",
  },
  {
    name: 'getShardNodeIndex',
    params: [position('Any position, also one outside the space.')],
    returns: 'u32',
    does: "The index in the file of the node at a position, which is where its inbox values are; `NOT_IN_SHARD` when the file doesn't hold it or the position is outside the space.",
  },
];

/** Every function of `navigate.wesl` the guide documents. */
export const NAVIGATE: FunctionDoc[] = [
  ...NAVIGATE_BYTES,
  ...NAVIGATE_NODES,
  ...NAVIGATE_EDGES,
  ...NAVIGATE_LISTS,
  ...NAVIGATE_SPACE,
];
