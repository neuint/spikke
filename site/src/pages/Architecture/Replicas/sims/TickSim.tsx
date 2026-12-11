import { type Step, Stepper } from '../../../../components';
import { TickFigure } from '../figures';

const STEPS: (Step & { hot: string[] })[] = [
  {
    hot: ['h-loop', 'b-inbox'],
    title: 'Barrier: the tick starts',
    text: 'Tick t − 1 of every shard is committed and delivered. The inboxes on the GPU hold every signal for this tick, the same on every replica of the shard. The cancel flag is cleared.',
  },
  {
    hot: ['h-loop', 'b-neu', 'b-inbox', 'g-neurons', 'b-out'],
    title: 'Neuron phase',
    text: 'The tick loop uploads a neuron chunk. Each invocation takes the inboxes of its 4 neurons, calls your neuron(), writes the records and the outputs. This is version 3, unchanged.',
  },
  {
    hot: ['g-neurons', 'b-digest'],
    title: 'Digest words, in the same pass',
    text: "Before it ends, the invocation mixes each neuron's index, consumed inbox, new info bytes and output into 4 words and adds them to the digest words of the neuron's block with atomicAdd. The order of invocations doesn't matter.",
  },
  {
    hot: ['h-net', 'h-loop'],
    title: 'Between chunks: read the cancel flag',
    text: 'The network thread sets the flag when Q equal votes for this tick arrive from the group. The tick loop reads it between chunks, where it reads Ctrl-C today. Not set: go on.',
  },
  {
    hot: ['b-out', 'b-syn', 'g-synapses', 'b-inbox', 'b-outbox'],
    title: 'Synapse phase',
    text: 'For neurons with an output, synapse() runs. Signals for this shard are added to the inboxes; signals for other shards go to the outbox, in whatever order the invocations finish.',
  },
  {
    hot: ['g-seal', 'b-inbox', 'b-digest'],
    title: 'Seal',
    text: "One dispatch over the inboxes, which are on the GPU anyway: a digest of what this shard's own synapses put there. Signals from other shards are held back until this is done.",
  },
  {
    hot: ['h-canon', 'b-outbox', 'b-digest'],
    title: 'Read back, make the batches canonical',
    text: 'The host reads the outbox and the few digest words. It sorts the signals by target and channel, merges equal ones by adding, cuts them into one batch per destination shard and hashes each with BLAKE3.',
  },
  {
    hot: ['h-vote', 'h-net'],
    title: 'Vote',
    text: 'D = BLAKE3 over the batch hashes and the digest roots. The replica signs (shard, replica, tick, D) and sends the vote to everyone, then offers its batches.',
  },
  {
    hot: ['h-net', 'b-remote', 'g-seal', 'b-inbox'],
    title: 'Case A: this replica is part of the commit',
    text: 'Q equal votes exist, its own among them or equal to them. Committed batches from the other shards arrive, are checked against their votes, uploaded, and the deliver entry point adds them to the inboxes. Barrier.',
  },
  {
    hot: ['h-net', 'h-loop', 'b-delta', 'b-neu', 'b-inbox'],
    title: 'Case B: the tick committed first, so this replica stops',
    text: 'The flag is set while chunks are still to do. The loop ends after the running dispatch. The replica compares the committed block digests with its own, keeps equal blocks, fetches the others and the sparse inboxes, checks them and uploads them. It is at the same barrier as the rest.',
  },
];

/** One replica's tick, on the CPU and the GPU, with what "stop" means for it. */
export function TickSim() {
  return (
    <Stepper title="Watch it: one tick inside a replica" steps={STEPS} seconds={5}>
      {step => (
        <div className="scroll">
          <TickFigure hot={STEPS[step].hot} />
        </div>
      )}
    </Stepper>
  );
}
