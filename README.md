# spikke

Parallel-computation samples in Rust on [WebGPU](https://www.w3.org/TR/webgpu/), using the
[`wgpu`](https://crates.io/crates/wgpu) crate (Metal on macOS, Vulkan or DX12 elsewhere) and
WGSL compute shaders.

```bash
cargo run --release -- info          # list WebGPU adapters
cargo run --release -- all           # run every sample
cargo run --release -- matmul saxpy  # run selected samples
WGPU_BACKEND=vulkan cargo run --release -- all  # force a backend
```

## Layout

```
shaders/            WGSL compute shaders, embedded at compile time with include_str!
  vector_add.wgsl   c = a + b, one invocation per element
  saxpy.wgsl        y = alpha * x + y, in place
  reduction.wgsl    parallel sum: grid-stride loop + workgroup-memory tree reduction
  matmul.wgsl       tiled matrix multiply, 2D dispatch with workgroup-memory tiles
src/
  main.rs           CLI: picks samples to run
  gpu.rs            shared host code: adapter/device pick, pipeline build (shader
                    diagnostics on error), buffer helpers, timed dispatch
  samples/
    mod.rs          sample registry
    support.rs      CPU-vs-GPU comparison, test data
    *.rs            one host-side driver per shader
```

## How a sample works

1. Build the compute pipeline with `Gpu::pipeline`, setting the shader's `override`
   constants (workgroup size, tile size).
2. Upload inputs with `Gpu::storage_from`, allocate outputs with `Gpu::storage`, and put
   scalars in a `#[repr(C)]` params struct passed with `Gpu::uniform`.
3. Run it with `Gpu::dispatch`: buffer `i` is bound to `@group(0) @binding(i)`, and the
   workgroup count is `gpu::group_count(n, size)` (the shader guards with `if (i < n)`).
4. Read the result back with `Gpu::read` and compare with a plain CPU version.
5. Report GPU time from timestamp queries, or wall-clock time where the adapter has none.

Coding conventions and the Rust style guide are in `CLAUDE.md`.

To add a sample: put the shader in `shaders/`, add a module in `src/samples/` with
`pub fn run(gpu: &Gpu) -> Result<()>`, and register it in `samples::ALL`.

## Notes

- `Gpu::try_new` asks for the high-performance adapter, with WebGPU's default limits so the
  samples run on any implementation (e.g. at most 256 invocations per workgroup).
- Timestamp queries are optional. Intel and AMD GPUs on macOS don't have them, so timings
  there are wall-clock (submit to completion) and include submit overhead.
