# spikke

A compute job in Rust on [WebGPU](https://www.w3.org/TR/webgpu/), using the
[`wgpu`](https://crates.io/crates/wgpu) crate (Metal on macOS, Vulkan or DX12 elsewhere) and a
WGSL compute shader.

```bash
cargo run --release -- NODES EDGES   # e.g. 1000 3: 1000 nodes, 3 edges per node
cargo run --release -- info          # list WebGPU adapters and their limits
WGPU_BACKEND=vulkan cargo run --release -- 1000 3  # force a backend
```

## What it does

Given `NODES` and `EDGES` (edges per node), it:

1. allocates the node buffer: `12 * NODES` bytes, one 12-byte record per node;
2. allocates the edge buffer: `14 * NODES * EDGES` bytes, `EDGES` 14-byte records per node
   (rounded up to a multiple of 4, which storage buffers require);
3. runs `NODES` shader invocations, one per node. Invocation `i` owns node record `i` and edge
   records `i * EDGES .. (i + 1) * EDGES`.

For now the shader is a placeholder: it writes each node's index into its node record, and the
host checks that all `NODES` invocations ran.

## Layout

```
shaders/compute.wgsl  the compute shader
src/
  main.rs             CLI: parses NODES and EDGES
  compute.rs          the job: buffers, dispatch, result check
  gpu.rs              shared host code: adapter/device pick, pipeline build (shader
                      diagnostics on error), buffer helpers, timed dispatch
```

## Notes

- The device takes the adapter's own limits, so buffer sizes are bounded by the hardware (e.g.
  3 GiB per storage buffer on a Radeon Pro 555X). Sizes past the limit are reported as errors.
- More than 65 535 workgroups are spread over a 2D grid, so `NODES` can go well past 16.7 million.
- The 14-byte edge records aren't word-aligned, so neighbouring edges share a `u32` word in the
  shader. Writes to them from different invocations need atomics or care.
- Timestamp queries are optional. Intel and AMD GPUs on macOS don't have them, so times there
  are wall-clock (submit to completion) and include submit overhead.
