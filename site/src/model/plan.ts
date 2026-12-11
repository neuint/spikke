import { NODE_BYTES } from './space';

// Tier and chunk planning, as rust/src/plan.rs does it.

export type Tier = 'gpu' | 'ram' | 'file';

export type PlanInput = {
  nodes: bigint;
  edges: bigint;
  /** Bytes of one synapse record. */
  edge: bigint;
  totalRam: bigint;
  ramBudget?: bigint;
  gpuBudget?: bigint;
  maxBuffer: bigint;
  maxBinding: bigint;
  shared: boolean;
};

export type Planned = {
  perNode: bigint;
  graph: bigint;
  ram: bigint;
  gpu: bigint;
  bindingCap: bigint;
  /** Largest chunk each bound allows, in neurons. */
  bounds: [string, bigint][];
  copies: number;
  /** Host bytes of the chunk copies in the ram tier, when a chunk fits at all. */
  ramTierHost?: bigint;
  fitsRam: boolean;
} & (
  | { error: string }
  | { error?: undefined; tier: Tier; raw: bigint; cap: bigint; chunks: bigint }
);

// Math.min doesn't take bigints.
const min = (...values: bigint[]) => values.reduce((a, b) => (b < a ? b : a));

function capacity(input: PlanInput, bindingCap: bigint, gpu: bigint, ram: bigint, host: bigint) {
  const edgeBytes = input.edge * input.edges;
  const perNode = NODE_BYTES + edgeBytes;
  const bounds: [string, bigint][] = [
    ['binding ÷ neuron bytes', bindingCap / NODE_BYTES],
    ['binding ÷ synapse bytes', bindingCap / edgeBytes],
    ['GPU budget', gpu / perNode],
    ['RAM budget ÷ copies', ram / host],
  ];
  if (bounds[0][1] === 0n || bounds[1][1] === 0n) {
    return {
      bounds,
      error: `one node's edges need ${edgeBytes} bytes, more than the GPU's per-buffer limit of ${bindingCap}`,
    };
  }
  if (bounds[2][1] === 0n) {
    return { bounds, error: `one node needs ${perNode} bytes, more than the GPU budget of ${gpu}` };
  }
  if (bounds[3][1] === 0n) {
    return {
      bounds,
      error: `one node needs ${host} bytes of host memory, more than the RAM budget of ${ram} (pass --ram-budget)`,
    };
  }
  const raw = min(...bounds.map(bound => bound[1]), input.nodes);
  // A multiple of 4 neurons never splits a word; a single chunk has no inner boundaries.
  const cap = raw === input.nodes || raw < 4n ? raw : (raw / 4n) * 4n;
  return { bounds, raw, cap };
}

export function plan(input: PlanInput): Planned {
  const ram = input.ramBudget ?? input.totalRam / 2n;
  const bindingCap = min(input.maxBinding, input.maxBuffer, 4294967292n);
  const gpu = input.gpuBudget ?? (input.shared ? min(input.maxBuffer, ram / 4n) : input.maxBuffer);
  const perNode = NODE_BYTES + input.edge * input.edges;
  const graph = input.nodes * perNode;
  const host = (file: boolean) => (2n + (file ? 1n : 0n) + (input.shared ? 1n : 0n)) * perNode;

  const inRam = capacity(input, bindingCap, gpu, ram, host(false));
  const ramTierHost = inRam.error === undefined ? inRam.cap * host(false) : undefined;
  const fitsRam = ramTierHost !== undefined && graph + ramTierHost <= ram;
  const chosen = fitsRam ? inRam : capacity(input, bindingCap, gpu, ram, host(true));
  const common = {
    perNode,
    graph,
    ram,
    gpu,
    bindingCap,
    bounds: chosen.bounds,
    ramTierHost,
    fitsRam,
  };
  if (chosen.error !== undefined) {
    return { ...common, copies: 2 + (input.shared ? 1 : 0), error: chosen.error };
  }
  const tier: Tier = fitsRam ? (chosen.cap === input.nodes ? 'gpu' : 'ram') : 'file';
  return {
    ...common,
    copies: 2 + (tier === 'file' ? 1 : 0) + (input.shared ? 1 : 0),
    tier,
    raw: chosen.raw,
    cap: chosen.cap,
    chunks: (input.nodes + chosen.cap - 1n) / chosen.cap,
  };
}
