import type { ReactNode } from 'react';
import { type Step, Stepper } from '../../../../components';
import { hex2 } from '../../../../model/sizes';

type State = {
  inbox: number[];
  output: number[];
  potential: number;
  outbox: string[];
  count: number;
  digest: string;
};
/** What a step changes; later steps keep the changes of earlier ones. */
type Change = Partial<Pick<State, 'potential' | 'outbox' | 'count' | 'digest'>> & {
  inbox?: Record<number, number>;
  output?: Record<number, number>;
};

const BASE: State = {
  inbox: [0, 3, 0, 1, 0, 7, 0, 2],
  output: [0, 0, 0, 0, 0, 0, 0, 0],
  potential: 12,
  outbox: [],
  count: 0,
  digest: '0000',
};
const STEPS: (Step & { hot: string[]; set?: Change })[] = [
  {
    title: 'Barrier: what the arrays hold',
    text: "inbox[5] is 7: the sum of the signals sent to neuron 5 in the last tick. Its record says potential 12, threshold 16. Neuron 5's 17 bytes are bytes 85 to 101 of nodes: they start in the middle of word 21 and end in the middle of word 25.",
    hot: ['inbox5', 'w21', 'w22', 'w23', 'w24', 'w25'],
  },
  {
    title: 'Neuron phase: invocation 1 owns neurons 4 to 7',
    text: '4 neurons × 17 bytes = 68 bytes = words 17 to 33, all of them and nothing else. The grey bytes in words 21 and 25 belong to neurons 4 and 6, and this same invocation owns those too, so no other invocation writes these words.',
    hot: ['w21', 'w22', 'w23', 'w24', 'w25'],
  },
  {
    title: 'Take the inbox',
    text: 'inbox = atomicExchange(&inboxes[5 * CHANNELS + 0], 0). The invocation has 7; the array holds 0, ready for the signals of this tick.',
    set: { inbox: { 5: 0 } },
    hot: ['inbox5'],
  },
  {
    title: 'Read the record out of the words',
    text: 'Info byte 0 is byte 86: (nodes[21] >> 16) & 0xFF = 0x0c. The framework collects the 16 info bytes into a NeuronInfo value and hands it to the model. The model never sees the array.',
    hot: ['w21', 'w22'],
  },
  {
    title: "The model's neuron()",
    text: 'potential = 12 − 12 / 4 + 7 = 16. That reaches the threshold 16, so the neuron fires: potential becomes 0 and the function returns output 1. This is model A; another model would compute something else from the same bytes.',
    hot: [],
  },
  {
    title: 'Write the record and the output',
    text: 'The framework writes the new info bytes back into words 21 and 22 and sets outputs[5] = 1. In the same pass it adds a mix of (index, inbox taken, new info, output) to the digest words of the block.',
    set: { potential: 0, output: { 5: 1 }, digest: '3fa1' },
    hot: ['w21', 'w22', 'output5', 'digest'],
  },
  {
    title: 'Synapse phase: only neurons with an output',
    text: "outputs[5] is not 0, so neuron 5's synapses are visited: s = 5 × 2 + 0 = 10 and s = 11, at words 40 to 47 of edges. Neurons with output 0 cost nothing here.",
    hot: ['output5', 'syn10', 'syn11'],
  },
  {
    title: 'Synapse 10: a target in this shard',
    text: 'Its "to" bytes decode to (3, 1), which is neuron 7, inside this shard. The model\'s synapse() returns channel 0, amount 5. atomicAdd(&inboxes[7], 5): 2 becomes 7. Any number of synapses may add to the same word at once.',
    set: { inbox: { 7: 7 } },
    hot: ['syn10', 'inbox7'],
  },
  {
    title: 'Synapse 11: a target on another shard',
    text: '"To" is (2, 2) = neuron 10, which shard 1 owns. slot = atomicAdd(&outboxCount, 1), then the entry (target 10, channel 0, amount −3) is written into that slot.',
    set: { count: 1, outbox: ['→ 10 · ch 0 · −3'] },
    hot: ['syn11', 'outbox0', 'count'],
  },
  {
    title: 'Seal and read back',
    text: 'The seal entry point sums a digest of the inboxes. The host reads back the outbox and the digest words, a few hundred bytes, builds the batch for shard 1 and the vote. The inboxes stay on the GPU.',
    hot: ['outbox0', 'digest', 'count'],
  },
  {
    title: 'Deliver: signals from the other shard',
    text: "Shard 1's committed batch for this tick contains (target 2, channel 0, amount +4). It is uploaded and the deliver entry point runs atomicAdd(&inboxes[2], 4). The arrays now hold the state for the next tick.",
    set: { inbox: { 2: 4 }, count: 0, outbox: [] },
    hot: ['inbox2'],
  },
];

/** The arrays as they are after step `upTo`. */
function stateAt(upTo: number): State {
  const state: State = { ...BASE, inbox: [...BASE.inbox], output: [...BASE.output] };
  for (const { set } of STEPS.slice(0, upTo + 1)) {
    if (!set) continue;
    const { inbox, output, ...rest } = set;
    for (const [neuron, value] of Object.entries(inbox ?? {})) state.inbox[Number(neuron)] = value;
    for (const [neuron, value] of Object.entries(output ?? {}))
      state.output[Number(neuron)] = value;
    Object.assign(state, rest);
  }
  return state;
}

function Row({ name, note, children }: { name: string; note: string; children: ReactNode }) {
  return (
    <>
      <div className="name">
        <b>{name}</b>
        <small>{note}</small>
      </div>
      <div className="row-cells">{children}</div>
    </>
  );
}

function Cell({
  label,
  hot,
  own,
  children,
}: {
  label?: string;
  hot: boolean;
  own?: boolean;
  children: ReactNode;
}) {
  return (
    <div className={`cell${hot ? ' hot' : ''}${own ? ' own' : ''}`}>
      {label && <small>{label}</small>}
      {children}
    </div>
  );
}

/** One neuron's tick in the GPU's arrays, step by step. */
export function ArraysSim() {
  return (
    <Stepper title="Watch it: one neuron in the arrays" steps={STEPS} seconds={7}>
      {step => {
        const state = stateAt(step);
        const hot = (id: string) => STEPS[step].hot.includes(id);
        // Bytes 84 to 103: the last byte of neuron 4, neuron 5 (version and 16 info bytes), the
        // first two bytes of neuron 6.
        const record = [1, state.potential, 0, 0, 0, 16, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0];
        const bytes = [
          { value: 0x4e, kind: 'other' },
          ...record.map((value, at) => ({ value, kind: at === 0 ? 'f-ver' : 'f-info' })),
          { value: 1, kind: 'other' },
          { value: 0x09, kind: 'other' },
        ];
        return (
          <div className="arrays">
            <Row name="nodes" note="array<u32> · bytes 84 to 103">
              {[21, 22, 23, 24, 25].map((word, at) => (
                <div key={word} className="wordbox">
                  <small>word {word}</small>
                  <div className={`byteword${hot(`w${word}`) ? ' hot' : ''}`}>
                    {bytes.slice(4 * at, 4 * at + 4).map((byte, index) => (
                      <span key={index} className={byte.kind}>
                        {hex2(byte.value)}
                      </span>
                    ))}
                  </div>
                </div>
              ))}
            </Row>
            <Row name="inboxes" note="array<atomic<i32>> · one word per neuron">
              {state.inbox.map((value, neuron) => (
                <Cell
                  key={neuron}
                  label={String(neuron)}
                  hot={hot(`inbox${neuron}`)}
                  own={neuron === 5}>
                  {value}
                </Cell>
              ))}
            </Row>
            <Row name="outputs" note="array<u32> · one word per neuron">
              {state.output.map((value, neuron) => (
                <Cell
                  key={neuron}
                  label={String(neuron)}
                  hot={hot(`output${neuron}`)}
                  own={neuron === 5}>
                  {value}
                </Cell>
              ))}
            </Row>
            <Row name="edges" note="array<u32> · 4 words per synapse">
              <Cell label="s 10 · words 40–43" hot={hot('syn10')}>
                to (3, 1) · weight 5
              </Cell>
              <Cell label="s 11 · words 44–47" hot={hot('syn11')}>
                to (2, 2) · weight −3
              </Cell>
            </Row>
            <Row name="outbox" note="atomic counter + entries">
              <Cell label="count" hot={hot('count')}>
                {state.count}
              </Cell>
              {state.outbox.length === 0 ? (
                <Cell label="slot 0" hot={false}>
                  empty
                </Cell>
              ) : (
                state.outbox.map((entry, slot) => (
                  <Cell key={entry} label={`slot ${slot}`} hot={hot(`outbox${slot}`)}>
                    {entry}
                  </Cell>
                ))
              )}
            </Row>
            <Row name="digest" note="atomic words of block 0">
              <Cell label="sum" hot={hot('digest')}>
                {state.digest}…
              </Cell>
            </Row>
          </div>
        );
      }}
    </Stepper>
  );
}
