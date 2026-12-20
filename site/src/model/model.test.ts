import { dispatch } from './dispatch';
import { encodeHeader, HEADER_FIELDS } from './header';
import { neuronRun, neuronTick } from './neuron';
import {
  CONNECT_HOST_BYTES,
  CONNECT_LIST_BYTES,
  DENSE_LOCATED_BYTES,
  DESTINATION_RECORD_BYTES,
  EDITED_HOST_BYTES,
  fileBarrier,
  type Lists,
  LOCATED_ENTRY_BYTES,
  listReserve,
  listSizes,
  listsBound,
  MOVE_HOST_BYTES,
  NO_BARRIER,
  plan,
  replicaBarrier,
  STILL_BARRIER,
  sectionsInRamError,
  stagingRecords,
  uniformLists,
  viewCapacity,
} from './plan';
import { human, parseSize } from './sizes';
import { edgeBytes, parseSpace, positionOf, shardRange, shardRanges } from './space';
import { type Part, pieces } from './stitch';
import { entryBytes, finalDestinations, headsBytes, NO_INDEX, SynapseTargets } from './targets';

const G = 1n << 30n;

describe('space', () => {
  it('counts the dimensions in use and sizes a synapse by them', () => {
    expect(parseSpace('1000')).toMatchObject({ used: 1, total: 1000n, edge: 8n });
    expect(parseSpace('64x64')).toMatchObject({ used: 2, edge: 10n });
    expect(parseSpace('7x11x13')).toMatchObject({ used: 3, total: 1001n, edge: 12n });
    expect(parseSpace('2x3x4x5x6')).toMatchObject({ used: 5, edge: 16n });
    // A trailing dimension of size 1 isn't in use; one in the middle is.
    expect(parseSpace('64x64x1').used).toBe(2);
    expect(parseSpace('64x1x16').used).toBe(3);
    expect([1, 2, 3, 4, 5].map(edgeBytes)).toEqual([8n, 10n, 12n, 14n, 16n]);
  });

  it('refuses what spikke refuses', () => {
    expect(() => parseSpace('0x4')).toThrow(/outside 1\.\.=65536/);
    expect(() => parseSpace('65537')).toThrow(/outside/);
    expect(() => parseSpace('abc')).toThrow(/sizes joined by 'x'/);
    // Any number of dimensions, while the network has fewer than 2^64 neurons.
    const six = parseSpace('2x2x2x2x2x2');
    expect([six.used, six.total, six.edge]).toEqual([6, 64n, 18n]);
    expect(parseSpace(Array(63).fill(2).join('x')).total).toBe(1n << 63n);
    expect(() => parseSpace(Array(64).fill(2).join('x'))).toThrow(/2\^64 nodes or more/);
    expect(() => parseSpace(Array(65).fill(2).join('x'))).toThrow(/at most 63 dimensions/);
    // A trailing dimension of one point isn't one.
    expect(parseSpace('5x6x1').sizes).toEqual([5, 6]);
    expect(() => parseSpace('65536x65536x65536x65536')).toThrow(/too large/);
  });

  it('turns an index into a position, dimension 0 first', () => {
    const { sizes } = parseSpace('7x11x13');
    expect(positionOf(sizes, 1000)).toEqual([6, 10, 12]);
    expect(positionOf(sizes, 77)).toEqual([0, 0, 1]);
  });

  it('cuts a network into shards without gaps', () => {
    expect([0, 1, 2].map(k => shardRange(1001n, k, 3))).toEqual([
      [0n, 333n],
      [333n, 667n],
      [667n, 1001n],
    ]);
  });

  it('cuts a network into the shards a network file gives', () => {
    // Sizes that add up to the space.
    expect(shardRanges(1001n, [600n, 300n, 101n])).toEqual([
      [0n, 600n],
      [600n, 900n],
      [900n, 1001n],
    ]);
    // Shards without a size share what the others leave, by the rule of the equal split.
    expect(shardRanges(1001n, [600n, null, null])).toEqual([
      [0n, 600n],
      [600n, 800n],
      [800n, 1001n],
    ]);
    // No sizes at all is the equal split.
    expect(shardRanges(1001n, [null, null, null])).toEqual(
      [0, 1, 2].map(k => shardRange(1001n, k, 3)),
    );
  });

  it('refuses sizes no space can hold, in the words of spikke', () => {
    expect(() => shardRanges(1001n, [600n, 300n])).toThrow(
      'the shards hold 900 neurons and the space has 1001: they must add up to it (a shard without `neurons` takes what is left)',
    );
    expect(() => shardRanges(1001n, [600n, 500n, null])).toThrow(
      'the shards hold 1100 neurons and the space has 1001',
    );
    expect(() => shardRanges(1001n, [0n, null])).toThrow(
      'shard 0 would hold no neurons: every shard holds at least 1',
    );
    expect(() => shardRanges(1001n, [1000n, null, null])).toThrow(
      '1 neurons are left for 2 shard(s) without `neurons`: every shard holds at least 1',
    );
  });
});

describe('sizes', () => {
  it('parses binary suffixes and prints decimal units', () => {
    expect(parseSize('4K')).toBe(4096n);
    expect(parseSize('16G')).toBe(16n * G);
    expect(() => parseSize('4T')).toThrow();
    expect(human(512)).toBe('512 B');
    expect(human(1000)).toBe('1.0 KB');
    expect(human(999_999)).toBe('1.0 MB');
    expect(human(116_900_000_000)).toBe('116.9 GB');
  });
});

describe('header', () => {
  it('lays out the fields of domain/format/', () => {
    const header = encodeHeader(parseSpace('7x11x13'), 3n, 0, 1, '3fa9c2e17b04d6a8', 0);
    expect(String.fromCharCode(...header.bytes.slice(0, 8))).toBe('SPIKKEGR');
    expect(header.bytes[8]).toBe(9);
    expect(header.bytes.slice(16, 18)).toEqual([0xe9, 0x03]);
    expect(header.bytes[32]).toBe(17);
    expect(header.bytes[36]).toBe(12);
    // Three dimensions; their sizes after the fixed fields, then 1 for the rest of the room.
    expect(header.bytes.slice(40, 52)).toEqual([3, ...Array(11).fill(0)]);
    // The synapseTarget length of a new file: the free pointer, a head for each of 1001 nodes and
    // an 18-byte entry for each of their 3003 synapses, 62070 bytes.
    expect(header.bytes.slice(52, 60)).toEqual([0x76, 0xf2, 0, 0, 0, 0, 0, 0]);
    expect(header.bytes.slice(104, 120)).toEqual([
      7, 0, 0, 0, 11, 0, 0, 0, 13, 0, 0, 0, 1, 0, 0, 0,
    ]);
    expect(header.bytes.slice(356)).toEqual([1, 0, 0, 0]);
    expect(header.bytes.slice(72, 80)).toEqual([0xa8, 0xd6, 0x04, 0x7b, 0xe1, 0xc2, 0xa9, 0x3f]);
    expect(header.bytes.length).toBe(360);
    expect(header.bytes.slice(8, 12)).toEqual([9, 0, 0, 0]);
    // A new file: one channel, tick 0, and the whole network starts at neuron 0.
    expect(header.bytes.slice(68, 72)).toEqual([1, 0, 0, 0]);
    expect(header.bytes.slice(80, 96)).toEqual(Array(16).fill(0));
    const run = encodeHeader(parseSpace('7x11x13'), 3n, 0, 1, '1', 0, 258n, 3, 'ab');
    expect(run.bytes.slice(68, 72)).toEqual([3, 0, 0, 0]);
    expect(run.bytes.slice(80, 88)).toEqual([2, 1, 0, 0, 0, 0, 0, 0]);
    expect(run.bytes[96]).toBe(0xab);
    // Shard 1 of 3 of 1001 neurons starts at neuron 333 and says so.
    const part = encodeHeader(parseSpace('7x11x13'), 3n, 1, 3, '1', 0);
    expect(part.bytes.slice(88, 96)).toEqual([0x4d, 0x01, 0, 0, 0, 0, 0, 0]);
    // Every byte of the header belongs to one field.
    let at = 0;
    for (const field of HEADER_FIELDS) {
      expect(field.from).toBe(at);
      at = field.to;
    }
    expect(at).toBe(360);
    expect(HEADER_FIELDS.find(field => field.name === 'first neuron')).toMatchObject({
      from: 88,
      to: 96,
    });
    expect(() => encodeHeader(parseSpace('9'), 3n, 0, 1, '1', 0, 0n, 17)).toThrow(/1 to 16/);
    expect(encodeHeader(parseSpace('1000'), 3n, 0, 1, '1', 0).bytes[36]).toBe(8);
  });

  it('refuses an empty or misnumbered shard', () => {
    expect(() => encodeHeader(parseSpace('2'), 3n, 0, 3, '1', 0)).toThrow(/would be empty/);
    expect(() => encodeHeader(parseSpace('9'), 3n, 3, 3, '1', 0)).toThrow(/numbered from 0/);
  });
});

describe('plan', () => {
  // The cases of the tests of rust/src/domain/plan/, on a GPU with a 3 GiB buffer and no shared memory.
  const radeon = { maxBuffer: 3221225472n, maxBinding: 3221225472n, shared: false };
  const budgets = (gpu: bigint, ram: bigint) => ({ gpuBudget: gpu, ramBudget: ram, totalRam: 0n });

  it('keeps a small graph on the GPU', () => {
    const space = parseSpace('1000');
    const got = plan({
      nodes: space.total,
      edges: 3n,
      edge: space.edge,
      dimensions: space.used,
      ...radeon,
      ...budgets(3n * G, 8n * G),
    });
    expect(got).toMatchObject({ tier: 'gpu', cap: 1000n, chunks: 1n });
  });

  it('rounds a ram-tier chunk down to a multiple of 4', () => {
    const space = parseSpace('10000x5000x1x1x2');
    const got = plan({
      nodes: space.total,
      edges: 3n,
      edge: space.edge,
      dimensions: space.used,
      ...radeon,
      ...budgets(500n << 20n, 8n * G),
    });
    expect(got).toMatchObject({ tier: 'ram', cap: 6_591_048n, chunks: 16n });
  });

  it('streams from the file when the graph exceeds RAM', () => {
    const space = parseSpace('1000x1000x500x1x2');
    const got = plan({
      nodes: space.total,
      edges: 3n,
      edge: space.edge,
      dimensions: space.used,
      ...radeon,
      ...budgets(512n << 20n, 8n * G),
    });
    expect(got).toMatchObject({ tier: 'file', cap: 6_754_460n, chunks: 149n });
  });

  it('leaves room on the GPU for the synapses a tick changes', () => {
    const space = parseSpace('7x11x13');
    const at = (gpu: bigint) =>
      plan({
        nodes: space.total,
        edges: 3n,
        edge: space.edge,
        dimensions: space.used,
        ...radeon,
        ...budgets(gpu, 8n * G),
      });
    // 17 + 3·12 bytes and 3·4 for the list of the synapses a tick changes, and in a small chunk
    // a staging record of 12 bytes for each synapse.
    expect(at(101n * 60n)).toMatchObject({ gpuPerNode: 65n, cap: 60n });
    expect(at(101n * 60n - 1n)).toMatchObject({ cap: 56n });
    expect(at(100n).error).toMatch(/one node needs 101 bytes/);
    // A large chunk's staging buffer is 16 MiB in whole records, and at least one record.
    expect(stagingRecords(12n, 3n, 1n << 30n)).toBe((16n << 20n) / 12n);
    expect(stagingRecords(10n, 1n, 1n)).toBe(1n);
  });

  it('leaves room on the GPU for the edits of a model with change', () => {
    const space = parseSpace('1000');
    const at = (gpu: bigint, changes: bigint) =>
      plan({
        nodes: space.total,
        edges: 3n,
        edge: space.edge,
        dimensions: space.used,
        changes,
        ...radeon,
        ...budgets(gpu, 8n * G),
      });
    // 77 bytes per neuron of a small chunk, and two edit records of 8 words with CHANGES = 2.
    expect(at(141n * 400n, 2n)).toMatchObject({ gpuPerNode: 117n, cap: 400n });
    expect(at(141n * 400n - 1n, 2n)).toMatchObject({ cap: 396n });
    expect(at(141n * 400n, 0n)).toMatchObject({ cap: 732n });
    expect(at(140n, 2n).error).toMatch(/one node needs 141 bytes/);
    // The edit outbox is one buffer: the binding cap bounds it like the synapses.
    const small = plan({
      nodes: space.total,
      edges: 3n,
      edge: space.edge,
      dimensions: space.used,
      changes: 16n,
      maxBuffer: 3n * G,
      maxBinding: 6400n,
      shared: false,
      ...budgets(3n * G, 8n * G),
    });
    expect(small).toMatchObject({ cap: 12n });
  });

  it('leaves room on the GPU for the synapses a model with connect adds', () => {
    // The case of `a_model_that_connects_leaves_room_for_its_connects` in rust/src/domain/plan/.
    const space = parseSpace('1000');
    const at = (gpu: bigint, changes: bigint, connects: boolean) =>
      plan({
        nodes: space.total,
        edges: 3n,
        edge: space.edge,
        dimensions: space.used,
        changes,
        connects,
        ...radeon,
        ...budgets(gpu, 8n * G),
      });
    // 77 bytes per neuron of a small chunk, and a connect record of 2 words with connect.
    expect(at(85n * 400n, 0n, true)).toMatchObject({ gpuPerNode: 61n, cap: 400n });
    expect(at(85n * 400n - 1n, 0n, true)).toMatchObject({ cap: 396n });
    expect(at(85n * 400n, 0n, false)).toMatchObject({ cap: 440n });
    expect(at(84n, 0n, true).error).toMatch(/one node needs 85 bytes/);
    // With an edit outbox too: 77 + 32 + 8.
    expect(at(116n, 1n, true).error).toMatch(/one node needs 117 bytes/);
  });

  it('holds a tick of synapses to add in host memory, in every tier', () => {
    // The case of `a_tick_of_connects_is_held_in_host_memory` in rust/src/domain/plan/.
    expect(CONNECT_HOST_BYTES).toBe(56n);
    const space = parseSpace('1000');
    const at = (ram: bigint, changes: bigint, section = 0n) =>
      plan({
        nodes: space.total,
        edges: 3n,
        edge: space.edge,
        dimensions: space.used,
        changes,
        connects: true,
        // A section whose lists the GPU holds no view of (`ListSizes::section_only`).
        lists: section > 0n ? { section, largestView: () => 0n } : undefined,
        ...radeon,
        ...budgets(3n * G, ram),
      });
    const whole = 41_000n + 1000n * 2n * 41n;
    expect(at(whole, 0n)).toMatchObject({ connects: 56_000n, tier: 'file', cap: 544n });
    expect(at(whole + 56_000n, 0n)).toMatchObject({ tier: 'gpu' });
    const four = 4n * 3n * 41n;
    expect(at(four, 0n).error).toBe(
      "a tick's synapses to add (connect) and one node need 56000 + 123 bytes of host memory, more than the RAM budget of 492 (pass --ram-budget)",
    );
    expect(at(four + 56_000n, 0n)).toMatchObject({ tier: 'file', cap: 4n });
    expect(at(four + 56_000n, 1n).error).toMatch(
      /a tick's edits of synapses \(CHANGES = 1\), its synapses to add \(connect\) and one node need 104000 \+ 123 bytes/,
    );
    expect(at(four + 104_000n, 1n)).toMatchObject({ tier: 'file', cap: 4n });
    expect(at(24_600n, 0n, 12_300n).error).toMatch(
      /what a barrier holds of it, kept for the run, a tick's synapses to add \(connect\) and one node need 24600 \+ 56000 \+ 123 bytes/,
    );
  });

  it('holds a tick of edits in host memory, in every tier', () => {
    const space = parseSpace('1000');
    const at = (ram: bigint, changes: bigint) =>
      plan({
        nodes: space.total,
        edges: 3n,
        edge: space.edge,
        dimensions: space.used,
        changes,
        ...radeon,
        ...budgets(3n * G, ram),
      });
    // 41 bytes per neuron, 41 000 for the graph; 1000 · 48 bytes of edits with CHANGES = 1.
    const whole = 41_000n + 1000n * 2n * 41n;
    expect(at(whole, 0n)).toMatchObject({ tier: 'gpu', edits: 0n });
    expect(at(whole, 1n)).toMatchObject({ tier: 'file', cap: 608n, edits: 48_000n });
    expect(at(whole + 48_000n, 1n)).toMatchObject({ tier: 'gpu' });
    // A budget for 4 neurons of the file tier refuses a model with change.
    const four = 4n * 3n * 41n;
    expect(at(four, 0n)).toMatchObject({ tier: 'file', cap: 4n });
    expect(at(four, 1n).error).toBe(
      "a tick's edits of synapses (CHANGES = 1) and one node need 48000 + 123 bytes of host memory, more than the RAM budget of 492 (pass --ram-budget)",
    );
    expect(at(four + 48_000n, 1n)).toMatchObject({ tier: 'file', cap: 4n });
  });

  it('keeps the section whole in RAM, and the view of a chunk on the GPU', () => {
    // `the_lists_shrink_the_budgets` in rust/src/domain/plan/.
    const space = parseSpace('1000');
    const at = (gpu: bigint, ram: bigint, lists?: Lists, changes = 0n) =>
      plan({
        nodes: space.total,
        edges: 3n,
        edge: space.edge,
        dimensions: space.used,
        changes,
        lists,
        ...radeon,
        ...budgets(gpu, ram),
      });
    const [gpu, ram] = [77n * 400n, 41_000n + 400n * 2n * 41n];
    expect(at(gpu, ram)).toMatchObject({ tier: 'ram', cap: 400n, views: 0n });
    // A list of one entry of 14 bytes for each neuron: a section of 8 + 8000 + 14 000 bytes, kept
    // whole in RAM with room to double; the GPU holds the view of a chunk of 400, 8 + 3200 + 5600
    // bytes, and as much again.
    const lists = uniformLists(1000n, 14n);
    expect(lists.section).toBe(22_008n);
    expect(listSizes(Array(1000).fill(14n))).toMatchObject({ section: 22_008n });
    const [views, reserved] = [2n * 8808n, 2n * 22_008n];
    expect(viewCapacity(lists, 400n)).toBe(views);
    expect(at(gpu + views, ram + reserved, lists)).toMatchObject({
      tier: 'ram',
      cap: 400n,
      chunks: 3n,
      views,
      section: reserved,
    });
    expect(at(gpu + views - 1n, ram + reserved, lists)).toMatchObject({
      cap: 396n,
      views: 2n * (8n + 22n * 396n),
    });
    expect(at(gpu + views, ram + 22_008n, lists)).toMatchObject({ tier: 'file' });
    expect(at(gpu + views, ram, lists)).toMatchObject({
      tier: 'file',
      cap: 240n,
      chunks: 5n,
      views: 2n * (8n + 22n * 240n),
    });
    expect(at(gpu, reserved - 1n, lists).error).toBe(
      'the synapseTarget section, room for it to double and what a barrier holds of it, kept in RAM for the run, need 44016 bytes of host memory, more than the RAM budget of 44015 (pass --ram-budget, or split the network into shards with --shard)',
    );
    const one = 2n * (8n + 8n + 14n);
    expect(at(one + 76n, ram, lists).error).toBe(
      'the incoming lists of one node and room for them to double, on the GPU with its chunk, and one node need 60 + 77 bytes, more than the GPU budget of 136 (pass --gpu-budget)',
    );
    expect(at(one + 77n, ram, lists)).toMatchObject({ cap: 1n });
    expect(at(gpu, reserved, lists).error).toBe(
      'the synapseTarget section, room for it to double and what a barrier holds of it, kept for the run, and one node need 44016 + 123 bytes of host memory, more than the RAM budget of 44016 (pass --ram-budget)',
    );
    expect(at(gpu, reserved, lists, 1n).error).toMatch(/need 44016 \+ 48000 \+ 123 bytes/);
  });

  it('holds the largest view of a chunk on the GPU, not the section', () => {
    // `the_gpu_budget_holds_the_largest_view_not_the_section` in rust/src/domain/plan/: every synapse
    // in the list of neuron 0, 600 entries of 14 bytes, and none elsewhere.
    const space = parseSpace('1000');
    const perRecord: bigint[] = Array(1000).fill(0n);
    perRecord[0] = 8400n;
    const lists = listSizes(perRecord);
    const section = 8n + 8000n + 8400n;
    expect(lists.section).toBe(section);
    const at = (gpu: bigint) =>
      plan({
        nodes: space.total,
        edges: 3n,
        edge: space.edge,
        dimensions: space.used,
        lists,
        ...radeon,
        ...budgets(gpu, 8n * G),
      });
    const views = 2n * (8n + 3200n + 8400n);
    expect(views < 2n * section).toBe(true);
    expect(at(77n * 400n + views)).toMatchObject({ tier: 'ram', cap: 400n, chunks: 3n, views });
    expect(at(77n * 400n + views - 1n)).toMatchObject({ cap: 396n });
    const whole = 77n * 1000n + 2n * section;
    expect(at(whole)).toMatchObject({ tier: 'gpu', cap: 1000n, views: 2n * section });
    expect(at(whole - 1n)).toMatchObject({ tier: 'ram', cap: 996n });
  });

  it('runs lists that pass a binding in chunks', () => {
    // `a_network_whose_lists_pass_a_binding_runs_in_chunks` in rust/src/domain/plan/.
    const space = parseSpace('1000');
    const at = (lists: Lists) =>
      plan({
        nodes: space.total,
        edges: 3n,
        edge: space.edge,
        dimensions: space.used,
        lists,
        maxBuffer: 3n * G,
        maxBinding: 40_000n,
        shared: false,
        ...budgets(3n * G, 8n * G),
      });
    const lists = uniformLists(1000n, 42n);
    expect(lists.section > 40_000n).toBe(true);
    expect(at(lists)).toMatchObject({
      tier: 'ram',
      cap: 396n,
      chunks: 3n,
      views: 2n * (8n + 50n * 396n),
    });
    const perRecord: bigint[] = Array(1000).fill(0n);
    perRecord[7] = 30_000n;
    expect(at(listSizes(perRecord)).error).toBe(
      "the incoming lists of one node and room for them to double, on the GPU with its chunk, need 60032 bytes, more than the GPU's per-buffer limit of 40000",
    );
  });

  it('keeps the section twice in RAM on shared memory', () => {
    // `on_shared_memory_the_section_is_kept_twice_in_ram` in rust/src/domain/plan/.
    const space = parseSpace('1000');
    const at = (gpu: bigint, ram: bigint, lists?: Lists) =>
      plan({
        nodes: space.total,
        edges: 3n,
        edge: space.edge,
        dimensions: space.used,
        lists,
        ...radeon,
        shared: true,
        ...budgets(gpu, ram),
      });
    const [gpu, ram] = [77n * 400n, 41_000n + 400n * (2n * 41n + 53n)];
    expect(at(gpu, ram)).toMatchObject({ tier: 'ram', cap: 400n });
    const lists = uniformLists(1000n, 14n);
    const [views, section] = [17_616n, 22_008n];
    expect(at(gpu + views, ram + 4n * section, lists)).toMatchObject({
      tier: 'ram',
      cap: 400n,
      sectionRam: 88_032n,
    });
    expect(at(gpu + views, ram + 2n * section, lists)).toMatchObject({ tier: 'file' });
    expect(at(gpu, 4n * section - 1n, lists).error).toBe(
      'the synapseTarget section, room for it to double and what a barrier holds of it, kept in RAM for the run, need 88032 bytes of host memory (its GPU copy is RAM too), more than the RAM budget of 88031 (pass --ram-budget, or split the network into shards with --shard)',
    );
    expect(at(gpu, 4n * section, lists).error).toMatch(/need 88032 \+ 176 bytes/);
  });

  it('refuses sections past the RAM budget by their lengths', () => {
    // `sections_past_the_ram_budget_are_refused_by_their_lengths` in rust/src/domain/plan/.
    const line = { nodes: 1000n, edges: 3n, dimensions: 1 };
    // What a section and its room take: twice, and twice again on shared memory.
    const alone = listReserve(22_008n, { ...line, shared: false }, STILL_BARRIER);
    const shared = listReserve(22_008n, { ...line, shared: true }, STILL_BARRIER);
    expect([alone, shared]).toEqual([44_016n, 88_032n]);
    expect(sectionsInRamError([], false, 0n)).toBeUndefined();
    expect(sectionsInRamError([alone], false, 44_016n)).toBeUndefined();
    expect(sectionsInRamError([shared], true, 88_032n)).toBeUndefined();
    expect(sectionsInRamError([alone], false, 44_015n)).toBe(
      plan({
        nodes: 1000n,
        edges: 3n,
        edge: 8n,
        dimensions: 1,
        lists: uniformLists(1000n, 14n),
        ...radeon,
        ...budgets(3n * G, 44_015n),
      }).error,
    );
    expect(sectionsInRamError([400n, 800n], true, 1199n)).toBe(
      'the synapseTarget sections of the parts, room for them to double and what a barrier holds of them, kept in RAM for the run, need 1200 bytes, more than the budget of 1199 (pass --ram-budget)',
    );
  });

  it('keeps room for what a barrier holds of the lists', () => {
    // `a_run_keeps_room_for_what_its_barriers_hold` in rust/src/domain/plan/: 1000 neurons of 3
    // synapses in a line, a section of 22 008 bytes.
    expect([MOVE_HOST_BYTES, EDITED_HOST_BYTES, CONNECT_LIST_BYTES]).toEqual([208n, 96n, 144n]);
    expect([LOCATED_ENTRY_BYTES, DENSE_LOCATED_BYTES, DESTINATION_RECORD_BYTES]).toEqual([
      88n,
      4n,
      33n,
    ]);
    const line = { nodes: 1000n, edges: 3n, dimensions: 1, shared: false };
    const alone = fileBarrier(1000n, 3n);
    expect(alone).toEqual({ ...STILL_BARRIER, moves: 3000n, pastRoom: 1n });
    expect(listsBound(22_008n, 14n, alone)).toBe(86_016n);
    const reserve = 86_016n + 3000n * 4n + 3000n * 208n;
    expect(listReserve(22_008n, line, alone)).toBe(722_016n);
    expect(reserve).toBe(722_016n);
    expect(listReserve(22_008n, { ...line, shared: true }, alone)).toBe(reserve + 86_016n);
    expect(listReserve(22_008n, line, fileBarrier(1000n, 3n, 2n))).toBe(reserve + 2000n * 96n);
    expect(listReserve(22_008n, line, fileBarrier(1000n, 3n, 0n, true))).toBe(
      44_016n + 56_000n + 3000n * 4n + 3000n * 208n + 1000n * 144n,
    );
    // Barriers that change no list keep the section and its room; `create` keeps the section it
    // builds, nothing more, on shared memory too.
    expect(listReserve(22_008n, line, STILL_BARRIER)).toBe(44_016n);
    expect(listReserve(0n, line, NO_BARRIER)).toBe(0n);
    expect(listReserve(22_008n, { ...line, shared: true }, NO_BARRIER)).toBe(22_008n);
    expect(listsBound(22_008n, 14n, NO_BARRIER)).toBe(22_008n);
    // A part's map holds the entries its lists may hold (`a_part_keeps_a_map_of_its_entries`).
    expect(listReserve(22_008n, { ...line, part: true }, alone)).toBe(
      86_016n + 5572n * 88n + 3000n * 208n,
    );
    // A replica takes the network's changes and keeps its log's batches
    // (`a_replica_keeps_room_for_the_network_and_its_log`).
    const replica = replicaBarrier(1000n, 2000n, 3n, 2n, 3n, 1n);
    expect(replica).toEqual({
      ticks: true,
      moves: 6000n,
      edits: 2000n,
      connects: 0n,
      pastRoom: 2n,
      log: 3n,
      logged: 4n * 12_000n * 33n,
    });
    const bound = 212_016n;
    expect(listsBound(22_008n, 14n, replica)).toBe(bound);
    const kept = bound + ((bound - 8008n) / 14n) * 88n + 6000n * 208n + 2000n * 96n + 1_584_000n;
    expect(listReserve(22_008n, { ...line, part: true }, replica)).toBe(kept);
    expect(sectionsInRamError([kept], false, kept - 1n, 3n)).toBe(
      `the synapseTarget section, room for it to double and what a barrier holds of it, and the changes of destination of the batches of the last 3 ticks (the network file's log), kept in RAM for the run, need ${kept} bytes of host memory, more than the RAM budget of ${kept - 1n} (pass --ram-budget, or set a shorter log in the network file)`,
    );
    // The chunks get what the lists leave (`the_plan_gives_the_chunks_what_the_barriers_leave`).
    const at = (ram: bigint) =>
      plan({
        nodes: 1000n,
        edges: 3n,
        edge: 8n,
        dimensions: 1,
        lists: uniformLists(1000n, 14n),
        barrier: alone,
        ...radeon,
        ...budgets(3n * G, ram),
      });
    expect(at(reserve + 1000n * 123n)).toMatchObject({ tier: 'gpu', chunks: 1n });
    expect(at(reserve - 1n).error).toMatch(/need 722016 bytes of host memory/);
  });

  it('plans the chunks of create in what the section leaves', () => {
    // `create_plans_its_chunks_in_what_the_section_leaves` in rust/src/domain/plan/: every synapse of
    // a whole network leads into the file, an entry of 14 bytes each.
    const section = 8n + 8n * 1000n + 3000n * 14n;
    const at = (ram: bigint) =>
      plan({
        nodes: 1000n,
        edges: 3n,
        edge: 8n,
        dimensions: 1,
        lists: uniformLists(1000n, 42n),
        barrier: NO_BARRIER,
        ...radeon,
        ...budgets(3n * G, ram),
      });
    // 41 bytes a node, in two copies of the gpu tier's chunk.
    const whole = section + 1000n * 41n + 1000n * 2n * 41n;
    expect(at(whole)).toMatchObject({ tier: 'gpu', sectionRam: section });
    expect(at(whole - 1n)).toMatchObject({ tier: 'file' });
    expect(at(section - 1n).error).toBe(
      `the synapseTarget section of the new file, built in RAM, needs ${section} bytes of host memory, more than the RAM budget of ${section - 1n} (pass --ram-budget, or split the network into shards with --shard)`,
    );
    expect(at(section + 122n).error).toBe(
      `the synapseTarget section the new file is built with, and one node need ${section} + 123 bytes of host memory, more than the RAM budget of ${section + 122n} (pass --ram-budget)`,
    );
  });

  it('finds the largest view of uneven lists, the last chunk short', () => {
    // `list_sizes_give_the_largest_view` in rust/src/domain/synapse_target/: lists of 0, 2, 2, 0 and 3
    // entries of 14 bytes.
    const lists = listSizes([0n, 28n, 28n, 0n, 42n]);
    expect([0n, 1n, 2n, 3n, 4n, 5n, 9n].map(lists.largestView)).toEqual([
      0n,
      58n,
      80n,
      102n,
      138n,
      146n,
      146n,
    ]);
    expect(uniformLists(5n, 14n).largestView(2n)).toBe(8n + 16n + 28n);
  });

  it('counts the GPU buffers against the RAM on shared memory', () => {
    const space = parseSpace('10000x5700x1x1x2');
    const input = {
      nodes: space.total,
      edges: 3n,
      edge: space.edge,
      dimensions: space.used,
      ...budgets(512n << 20n, 8n * G),
    };
    expect(plan({ ...input, ...radeon })).toMatchObject({ tier: 'ram' });
    expect(plan({ ...input, ...radeon, shared: true })).toMatchObject({
      tier: 'file',
      cap: 6_754_460n,
      chunks: 17n,
    });
  });

  it('says which budget is too small', () => {
    const space = parseSpace('1');
    const base = { nodes: 1n, edges: 3n, edge: space.edge, dimensions: space.used, ...radeon };
    expect(plan({ ...base, ...budgets(10n, 8n * G) }).error).toMatch(/GPU budget/);
    expect(plan({ ...base, ...budgets(3n * G, 100n) }).error).toMatch(/RAM budget/);
  });
});

describe('dispatch', () => {
  it('spreads workgroups over a grid past the per-dimension limit', () => {
    expect(dispatch(65536, 256, 65535)).toMatchObject({
      invocations: 16384,
      groups: 64,
      x: 64,
      y: 1,
    });
    expect(dispatch(100_000_000, 256, 65535)).toMatchObject({ groups: 97657, x: 65535, y: 2 });
    expect(() => dispatch(0, 256, 65535)).toThrow();
    expect(() => dispatch(4_000_000_000, 1, 10)).toThrow(/exceed/);
  });
});

describe('stitch', () => {
  const parts: Part[] = [0, 1, 2].map(k => ({
    machine: ['fra', 'iad', 'sgp'][k],
    shard: k,
    first: 128 * k,
    count: 128,
    name: `net.${k}of3.bin`,
  }));

  it('cuts a range into one piece for each part', () => {
    expect(
      pieces(parts, 384, 100, 200).map(piece => [piece.part?.machine, piece.first, piece.count]),
    ).toEqual([
      ['fra', 100, 28],
      ['iad', 0, 128],
      ['sgp', 0, 44],
    ]);
  });

  it('leaves a gap where nobody holds the neurons', () => {
    const held = [parts[0], parts[2]];
    expect(pieces(held, 384, 100, 200).map(piece => [piece.part?.machine, piece.count])).toEqual([
      ['fra', 28],
      [undefined, 128],
      ['sgp', 44],
    ]);
  });
});

describe('synapseTarget', () => {
  // The walkthrough of rust/src/domain/synapse_target/: a space of 5 neurons in one dimension, so an
  // entry is 2 + 4 + 8 = 14 bytes, and these appends (source, target, index).
  const built = () => {
    const targets = new SynapseTargets([5], 5);
    const appends: [number, number, number][] = [
      [3, 0, 0],
      [1, 2, 0],
      [4, 0, 1],
      [2, 0, 0],
      [0, 4, 1],
      [3, 2, 1],
    ];
    const linked = appends.map(([source, to, index]) => targets.append(to, source, index));
    return { targets, linked };
  };
  const firsts = (targets: SynapseTargets, record: number) =>
    targets.entries(record).map(entry => [entry.source, entry.index]);

  it('links each list in the order of its appends', () => {
    const { targets, linked } = built();
    expect(entryBytes(1)).toBe(14);
    expect(headsBytes(5)).toBe(48);
    expect(targets.used()).toBe(132);
    expect([0, 1, 2, 3, 4].map(record => targets.read(targets.headOf(record)))).toEqual([
      48, 0, 62, 0, 104,
    ]);
    expect(targets.read(48 + 6)).toBe(76);
    expect(linked[2]).toEqual({ entry: 76, link: 54 });
    expect(firsts(targets, 0)).toEqual([
      [3, 0],
      [4, 1],
      [2, 0],
    ]);
    expect(firsts(targets, 2)).toEqual([
      [1, 0],
      [3, 1],
    ]);
    expect(targets.entries(1)).toEqual([]);
  });

  it('leaves a hole where an entry is removed, and never moves the free pointer back', () => {
    const { targets } = built();
    expect(targets.remove(0, 4, 1)).toEqual({ entry: 76, link: 54 });
    expect(targets.read(48 + 6)).toBe(90);
    expect(targets.bytes.slice(76, 90)).toEqual(Array(14).fill(0));
    expect(targets.used()).toBe(132);
    expect(targets.remove(0, 3, 0)).toEqual({ entry: 48, link: 8 });
    expect(targets.read(8)).toBe(90);
    expect(targets.remove(0, 4, 0)).toBeUndefined();
    expect([targets.liveBytes(), targets.holesBytes()]).toEqual([4 * 14, 2 * 14]);
  });

  it('takes the last change of a synapse in the order of the edits', () => {
    const changes = [
      { source: 4, index: 1, destination: 3 },
      { source: 4, index: 1, by: [2, 0] as [number, number], destination: 1 },
      { source: 4, index: 1, by: [2, 1] as [number, number], destination: 2 },
    ];
    expect(finalDestinations(changes)).toMatchObject([{ source: 4, index: 1, destination: 2 }]);
    expect(finalDestinations([...changes].reverse())).toMatchObject([{ destination: 2 }]);
  });

  it('compacts at a barrier whose holes outweigh the entries, and not before', () => {
    // `a_barrier_compacts_when_holes_outweigh_entries`: the first 3 neurons of the space.
    const targets = new SynapseTargets([5], 3);
    for (const [source, to, index] of [
      [3, 0, 0],
      [4, 0, 1],
      [2, 0, 0],
      [1, 2, 0],
    ]) {
      targets.append(to, source, index);
    }
    const moves = (pairs: [number, number, number][]) =>
      pairs.map(([source, index, destination]) => ({ source, index, destination }));
    expect(
      targets.applyBarrier(
        moves([
          [4, 1, 1],
          [3, 0, 1],
        ]),
      ).compacted,
    ).toBe(false);
    // Holes equal to the entries stay.
    expect(
      targets.applyBarrier(
        moves([
          [4, 1, 2],
          [3, 0, 2],
        ]),
      ).compacted,
    ).toBe(false);
    expect([targets.holesBytes(), targets.liveBytes()]).toEqual([4 * 14, 4 * 14]);
    // One more hole outweighs them.
    expect(targets.applyBarrier(moves([[2, 0, 1]])).compacted).toBe(true);
    expect(targets.holesBytes()).toBe(0);
    expect(targets.used()).toBe(headsBytes(3) + 4 * 14);
    expect(firsts(targets, 1)).toEqual([[2, 0]]);
    expect(firsts(targets, 2)).toEqual([
      [1, 0],
      [3, 0],
      [4, 1],
    ]);
    // A move out of the file only removes, and a connect joins after its source's synapses.
    const used = targets.used();
    targets.applyBarrier(moves([[1, 0, 4]]), [{ source: 3, to: 2 }]);
    expect(targets.used()).toBe(used + 14);
    expect(firsts(targets, 2)).toEqual([
      [3, 0],
      [4, 1],
      [3, NO_INDEX],
    ]);
  });

  it('views a chunk in the layout of the section, compact', () => {
    const { targets } = built();
    targets.remove(0, 4, 1);
    targets.append(2, 4, NO_INDEX);
    const view = new SynapseTargets([5], 3, 1);
    view.bytes = targets.view(1, 3);
    expect(view.used()).toBe(8 + 8 * 3 + 3 * 14);
    expect(view.bytes.length).toBe(view.used());
    expect([0, 1, 2].map(j => view.read(view.headOf(j)))).toEqual([0, 32, 0]);
    expect(firsts(view, 1)).toEqual(firsts(targets, 2));
    // The view of every record is the section compacted.
    const whole = targets.clone();
    whole.compact();
    expect(whole.bytes).toEqual(targets.view(0, 5));
    expect(whole.holesBytes()).toBe(0);
  });
});

describe('neuron', () => {
  it('leaks a quarter, adds the drive and what arrived', () => {
    expect(neuronTick(40, 64, 10, 0)).toEqual({ potential: 40, fired: false });
    expect(neuronTick(40, 64, 10, 13)).toEqual({ potential: 53, fired: false });
    expect(neuronTick(7, 64, 0, 0)).toEqual({ potential: 6, fired: false });
  });

  it('fires at the threshold and starts again from 0', () => {
    expect(neuronTick(40, 64, 10, 24)).toEqual({ potential: 0, fired: true });
    expect(neuronTick(40, 64, 10, 23)).toEqual({ potential: 63, fired: false });
  });

  it('divides towards zero, as the shader does, below 0 too', () => {
    expect(neuronTick(-7, 64, 0, 0)).toEqual({ potential: -6, fired: false });
    expect(neuronTick(-40, 64, 10, 0)).toEqual({ potential: -20, fired: false });
  });

  it('settles at four times the drive when nothing arrives', () => {
    for (const drive of [0, 1, 7, 15]) {
      const run = neuronRun(0, 64, drive, 0, 200);
      expect(run[199]).toEqual({ potential: 4 * drive, fired: false });
      expect(run.some(tick => tick.fired)).toBe(false);
    }
  });

  it('fires by itself exactly when its drive is 16 or more: 8 of the 24 drives', () => {
    const alone = (drive: number) => neuronRun(0, 64, drive, 0, 200).some(tick => tick.fired);
    const firing = Array.from({ length: 24 }, (_, drive) => drive).filter(alone);
    expect(firing).toEqual([16, 17, 18, 19, 20, 21, 22, 23]);
  });
});
