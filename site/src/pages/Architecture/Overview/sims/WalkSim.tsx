import { type Step, Stepper } from '../../../../components';
import { WalkFigure } from '../figures';

const STEPS: (Step & { hot: number[] })[] = [
  {
    hot: [1],
    title: 'Run: the manifest sets the scene',
    text: 'Two shards. Shard 0 has replicas 0a, 0b and 0c on three continents and quorum 2. All start from the same file bytes and the same model.',
  },
  {
    hot: [2, 6],
    title: 'Instance: replica 0a is at the barrier',
    text: 'Tick t − 1 of every shard is committed. The tick loop of 0a starts tick t. Its inboxes already hold every signal sent to shard 0 in tick t − 1.',
  },
  {
    hot: [7],
    title: 'Parallel computation: the chunk goes to the GPU',
    text: 'The loop uploads a chunk of neurons and dispatches workgroups. Each invocation owns 4 neurons: 17 whole words. Neuron 5 belongs to invocation 1.',
  },
  {
    hot: [8],
    title: 'GPU: neuron 5 fires',
    text: "The invocation takes inbox[5], calls the model's neuron(), writes the record and output[5] = 1. In the synapse phase one of its synapses leads to neuron 10, which shard 1 owns: the signal becomes an outbox entry.",
  },
  {
    hot: [6],
    title: 'Rust application: read back and make it canonical',
    text: 'The host reads the outbox and the digest words, sorts the signals by target and channel, merges equal ones, and hashes the batch for shard 1 with BLAKE3.',
  },
  {
    hot: [3],
    title: 'Replication: vote and commit',
    text: '0a signs a vote with digest D and sends it. 0b finishes with the same D: two equal votes, the tick of shard 0 is committed. 0c was still computing; it stops and takes the result.',
  },
  {
    hot: [4],
    title: 'Communications: the batch crosses the ocean',
    text: 'BATCH(0→1, t) goes over TLS to the replicas of shard 1, from whichever replica of shard 0 offers it first. Each receiver checks its hash against the committed vote.',
  },
  {
    hot: [2, 8],
    title: 'Instance on the other side: deliver',
    text: 'On each replica of shard 1 the batch is uploaded and the deliver entry point adds the amount into the inbox of neuron 10 with atomicAdd.',
  },
  {
    hot: [4, 3],
    title: 'Barrier',
    text: 'Tick t of every shard is committed and every batch delivered. All replicas of a shard hold identical bytes. Tick t + 1 starts, and neuron 10 finds the signal in its inbox.',
  },
  {
    hot: [5],
    title: 'Web application: you watch it',
    text: 'At the same barrier, 0a answers the monitor: the traffic counters now include the vote and the batch, the view cells show where neurons fired, and a READ returns the 4 bytes of output[5].',
  },
];

/** One signal followed through the eight levels of the architecture. */
export function WalkSim() {
  return (
    <Stepper title="Watch it: one signal through every level" steps={STEPS} seconds={6}>
      {step => (
        <div className="scroll">
          <WalkFigure hot={STEPS[step].hot.map(level => `lv-${level}`)} />
        </div>
      )}
    </Stepper>
  );
}
