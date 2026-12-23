// The built-in model, `rust/shaders/model.wesl`, cut into the steps it is written in: the lines
// each step adds, and for every line what it does and why it is there. `backticks` mark code.
// The test in `../../tests` holds the steps to the file: together they are its code, line for
// line, and every line of a step is explained.

/** One or more lines of a step: `show` is what the page prints when the line itself is long. */
export type Line = { code: string; show?: string; does: string; why: string };

/**
 * A step: the lines it adds to the file, and each of them explained. `declares` names the model
 * function the step writes: its first line is that function's declaration, which the page shows
 * with parameters that open what they are.
 */
export type Step = {
  code: string;
  declares?: 'initNode' | 'initEdge' | 'node' | 'edge';
  lines: Line[];
};

const STRUCTS =
  'import package::core::structs::{NodeContext, NodeInfo, NodeResult, Signal, EdgeContext, EdgeInfo, EdgeInit, EdgeResult};';
const API =
  'import package::core::api::{getNodeI32, getEdgeI16, random, randomPosition, setNodeI32, setEdgeI16};';

export const IMPORTS: Step = {
  code: `${STRUCTS}\n${API}`,
  lines: [
    {
      code: STRUCTS,
      show: 'import package::core::structs::{…};',
      does: 'Brings in the types the four functions are declared with: the two contexts, the two infos, and what each function returns.',
      why: "A model is one module, compiled together with spikke's own shader modules. Like any module it names what it uses of the others.",
    },
    {
      code: API,
      show: 'import package::core::api::{…};',
      does: 'Brings in the helpers this model calls: the readers and writers of numbers in info bytes, and the random numbers.',
      why: 'Info bytes come four to a word. With the helpers the model says "the number in bytes 8..12" and leaves the shifts and masks to them.',
    },
  ],
};

export const CHANNELS: Step = {
  code: 'const CHANNELS: u32 = 1u;',
  lines: [
    {
      code: 'const CHANNELS: u32 = 1u;',
      does: 'Gives every node one inbox value: one sum of everything it was sent in a tick.',
      why: 'This node needs to know one thing, how much arrived. Exciting edges send positive amounts and inhibiting ones negative, and both add up in one sum. A second channel is for a second kind of signal that must stay apart, and each channel costs 4 bytes a node, in the file and on the GPU. It is a plain number because the host reads it from the source before anything is compiled: it sizes the inboxes.',
    },
  ],
};

export const THRESHOLD: Step = {
  code: 'const THRESHOLD: i32 = 64;',
  lines: [
    {
      code: 'const THRESHOLD: i32 = 64;',
      does: 'Names the potential at which a node fires. `initNode` writes it into every node.',
      why: 'The number goes with the drives chosen in `initNode`, 0 to 23. A node that is sent nothing climbs to four times its drive and stays there, so a drive of 16 or more, 8 of the 24, takes it to 64 by itself: a third of the nodes fire again and again, and the others need their neighbours.',
    },
  ],
};

export const INIT_NODE: Step = {
  declares: 'initNode',
  code: `fn initNode(context: NodeContext) -> NodeInfo {
    var info: NodeInfo;
    setNodeI32(&info, 0u, i32(random(context.seed, 0u) % 64u));
    setNodeI32(&info, 4u, THRESHOLD);
    setNodeI32(&info, 8u, i32(random(context.seed, 1u) % 24u));
    return info;
}`,
  lines: [
    {
      code: 'fn initNode(context: NodeContext) -> NodeInfo {',
      does: 'Declares the function spikke calls once for every node of the space. Its name, parameter and return type are fixed.',
      why: 'A new node has nothing but where it is (`context.position`) and a number of its own (`context.seed`). Everything else is for this function to decide.',
    },
    {
      code: 'var info: NodeInfo;',
      does: 'Four words of zeros: a `var` without a value starts at 0.',
      why: 'A `var` and not a `let`, because the setters below write into it through `&info`. Starting from zeros leaves the unused bytes 12..16 at 0.',
    },
    {
      code: 'setNodeI32(&info, 0u, i32(random(context.seed, 0u) % 64u));',
      does: "The potential, bytes 0..4: a number from 0 to 63 of the node's own.",
      why: 'If every node began at 0, all of them would reach the threshold in the same ticks and the network would beat as one. `random` depends on the seed and the salt (`0u`) alone, so the file comes out the same on every machine; `% 64u` keeps the start below the threshold; and `i32(…)` is there because `random` returns a `u32` and the setter takes an `i32`.',
    },
    {
      code: 'setNodeI32(&info, 4u, THRESHOLD);',
      does: 'The threshold, bytes 4..8: 64.',
      why: 'Kept in the record, not only in the constant: `node` reads it from the info, so a set-up file can give some nodes another threshold without a change to the model.',
    },
    {
      code: 'setNodeI32(&info, 8u, i32(random(context.seed, 1u) % 24u));',
      does: 'The drive, bytes 8..12: 0 to 23, what the node gains in every tick by itself.',
      why: 'The drive keeps the network active without anything fed in, and a different one for each node makes some fire by themselves and others not. The salt is `1u`: with `0u` again it would be the number the potential was made from.',
    },
    {
      code: 'return info;',
      does: 'Hands the 16 bytes back.',
      why: "The function writes nowhere itself, which is what lets thousands of them run at once. spikke puts the bytes into the node's record, after the set-up files if there are any.",
    },
  ],
};

export const INIT_EDGE: Step = {
  declares: 'initEdge',
  code: `fn initEdge(context: EdgeContext) -> EdgeInit {
    var info: EdgeInfo;
    setEdgeI16(&info, 0u, i32(random(context.seed, 0u) % 32u) - 8);
    return EdgeInit(randomPosition(context.seed, 1u), info);
}`,
  lines: [
    {
      code: 'fn initEdge(context: EdgeContext) -> EdgeInit {',
      does: 'Declares the function spikke calls once for every edge of every node. It returns two things: where the edge leads, and its info.',
      why: "The context says which edge this is: the node it comes from (`source`), its number among that node's edges (`index`) and a seed of its own. `context.destination` is all zeros: choosing it is this function's job.",
    },
    {
      code: 'var info: EdgeInfo;',
      does: 'Two words of zeros, for the 5 info bytes.',
      why: 'As in `initNode`: a variable the setter can write into, with the unused bytes 2..5 left at 0.',
    },
    {
      code: 'setEdgeI16(&info, 0u, i32(random(context.seed, 0u) % 32u) - 8);',
      does: 'The weight, bytes 0..2: −8 to 23.',
      why: '`% 32u` gives 0 to 31, and `- 8` moves that down, so 8 weights of 32 are negative. Most edges excite and a quarter inhibit, which keeps the activity from only growing. The cast comes before the subtraction: `random` returns an unsigned number, and 3 − 8 in unsigned numbers is four billion.',
    },
    {
      code: 'return EdgeInit(randomPosition(context.seed, 1u), info);',
      does: 'The destination, a node anywhere in the space, and the info.',
      why: 'Wiring at random needs to know nothing of the shape of the space, so the model runs in a space of any dimensions. The salt is `1u` because `0u` made the weight. An edge may lead to its own node, and two may lead to the same one.',
    },
  ],
};

export const NODE: Step = {
  declares: 'node',
  code: `fn node(info: NodeInfo, inbox: array<i32, CHANNELS>, context: NodeContext) -> NodeResult {
    var next = info;
    var received = inbox;
    var potential = getNodeI32(info, 0u);
    potential = potential - potential / 4 + getNodeI32(info, 8u) + received[0];
    var output = 0u;
    if (potential >= getNodeI32(info, 4u)) {
        potential = 0;
        output = 1u;
    }
    setNodeI32(&next, 0u, potential);
    return NodeResult(next, output);
}`,
  lines: [
    {
      code: 'fn node(info: NodeInfo, inbox: array<i32, CHANNELS>, context: NodeContext) -> NodeResult {',
      does: 'Declares the function spikke calls for every node in every tick, with the info the tick before left and what arrived since. `inbox` has `CHANNELS` values, here one.',
      why: "The declaration is the same for every model, because spikke's shader calls it with all three. This model has no use for `context`.",
    },
    {
      code: 'var next = info;',
      does: 'A copy of the info, to change.',
      why: "A parameter can't be written. And what `node` returns replaces all 16 bytes, so starting from the old info is what keeps the threshold, the drive and the unused bytes.",
    },
    {
      code: 'var received = inbox;',
      does: 'A copy of the inbox, to read from: `received[0]` is channel 0, the only one.',
      why: 'Only for the name. Reading `inbox[0]` gives the same value.',
    },
    {
      code: 'var potential = getNodeI32(info, 0u);',
      does: 'Reads the potential from bytes 0..4.',
      why: 'A `var`, because the next lines change it.',
    },
    {
      code: 'potential = potential - potential / 4 + getNodeI32(info, 8u) + received[0];',
      does: 'The node in one line: a quarter of the potential leaks away, the drive (bytes 8..12) is added, and so is what arrived.',
      why: 'The leak makes old input fade, so a node fires only when enough arrives within a few ticks. It also bounds the potential: with nothing arriving it settles where the leak equals the drive, at four times the drive. `/ 4` divides integers. No float is used anywhere, because floats round differently on different GPUs and every machine must get the same bytes.',
    },
    {
      code: 'var output = 0u;',
      does: 'The output of a node that doesn\'t fire: 0, "nothing to send".',
      why: "Most nodes don't fire in most ticks, so that is where the function starts.",
    },
    {
      code: `if (potential >= getNodeI32(info, 4u)) {
    potential = 0;
    output = 1u;
}`,
      does: 'At the threshold (bytes 4..8) the node fires: its output is 1, and its potential starts again from 0.',
      why: 'The reset is what makes it a spike and not a level: the node has to collect again before it fires again. An output is any `u32` a model likes; this one says only "fired".',
    },
    {
      code: 'setNodeI32(&next, 0u, potential);',
      does: 'Puts the new potential into the copy.',
      why: 'These are the only bytes of a node this model changes in a tick.',
    },
    {
      code: 'return NodeResult(next, output);',
      does: 'The new info and the output.',
      why: "spikke writes the info into the node's record and hands the output, with the new info, to each of the node's edges in the same tick.",
    },
  ],
};

export const EDGE: Step = {
  declares: 'edge',
  code: `fn edge(info: EdgeInfo, node: NodeInfo, output: u32, context: EdgeContext) -> EdgeResult {
    var amount = 0;
    if (output != 0u) {
        amount = getEdgeI16(info, 0u);
    }
    return EdgeResult(Signal(0u, amount), info, context.destination);
}`,
  lines: [
    {
      code: 'fn edge(info: EdgeInfo, node: NodeInfo, output: u32, context: EdgeContext) -> EdgeResult {',
      does: "Declares the function spikke calls for every edge in every tick. `info` is the edge's own; `node` and `output` are what its node's `node` call has just returned.",
      why: 'An edge sees the node it comes from, never the one it leads to: that one may be in another chunk, another file or on another machine. `node` is not used here.',
    },
    {
      code: 'var amount = 0;',
      does: "What the edge of a node that didn't fire sends: 0.",
      why: 'The function runs whether its node fired or not, and an amount of 0 sends nothing.',
    },
    {
      code: `if (output != 0u) {
    amount = getEdgeI16(info, 0u);
}`,
      does: 'The edge of a node that fired sends its weight, bytes 0..2.',
      why: 'The weight is how much this connection counts: a positive one pushes the receiving node towards its threshold, a negative one away from it.',
    },
    {
      code: 'return EdgeResult(Signal(0u, amount), info, context.destination);',
      does: "Three things: the signal (channel 0 and the amount), the edge's info from the next tick on, and the node it leads to from the next tick on.",
      why: "The amount is added to the receiver's next inbox, which it reads in the next tick. Returning `info` and `context.destination` as they came leaves the edge as it is, so a tick writes no edge. A model that learns returns other info here.",
    },
  ],
};

/** The steps that add lines, in the order of the file. */
export const STEPS: Step[] = [IMPORTS, CHANNELS, THRESHOLD, INIT_NODE, INIT_EDGE, NODE, EDGE];
