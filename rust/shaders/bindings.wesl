// The resources of `process`, declared once and imported by every module that uses them. The host
// binds buffer `i` of its list to `@binding(i)` (see `Gpu::dispatch`).

import package::constants::DIMENSIONS_COUNT;
import package::structs::Params;

// The chunk's neuron records, `NEURON_SIZE` bytes each, packed into words.
@group(0) @binding(0) var<storage, read_write> nodes: array<u32>;
// The chunk's synapse records, `edgesPerNode` per neuron of `SYNAPSE_SIZE` bytes each.
@group(0) @binding(1) var<storage, read_write> edges: array<u32>;
@group(0) @binding(2) var<uniform> params: Params;
// Size of each dimension of the space. Neuron `i` of the graph is at the position whose
// coordinates are the digits of `i` in mixed radix, dimension 0 the least significant.
@group(0) @binding(3) var<storage, read> dimensions: array<u32, DIMENSIONS_COUNT>;
// Position of the chunk's first neuron.
@group(0) @binding(4) var<storage, read> firstPosition: array<u32, DIMENSIONS_COUNT>;
