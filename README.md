# spikke

OpenCL parallel-computation samples in Rust, using the [`opencl3`](https://crates.io/crates/opencl3) crate.

```bash
cargo run --release -- info          # list OpenCL platforms and devices
cargo run --release -- all           # run every sample
cargo run --release -- matmul saxpy  # run selected samples
```

## Layout

```
kernels/            OpenCL C kernels, embedded at compile time with include_str!
  vector_add.cl     c = a + b, one work-item per element
  saxpy.cl          y = alpha * x + y, in place
  reduction.cl      parallel sum: grid-stride loop + local-memory tree reduction
  matmul.cl         tiled matrix multiply, 2D NDRange with local-memory tiles
src/
  main.rs           CLI: picks samples to run
  gpu.rs            shared host code: device pick, context/queue, program build
                    (build log on error), buffer helpers, kernel profiling
  samples/
    mod.rs          sample registry
    support.rs      CPU-vs-GPU comparison, test data
    *.rs            one host-side driver per kernel
```

## How a sample works

1. Build the kernel source with `Gpu::build_program`.
2. Upload inputs with `Gpu::buffer_from`, allocate outputs with `Gpu::buffer`.
3. Set arguments and enqueue with `ExecuteKernel`, global size rounded up to a
   multiple of the local size (the kernel guards with `if (i < n)`).
4. Read the result back with `Gpu::read` and compare with a plain CPU version.
5. Report device-side time from the event's profiling counters.

Coding conventions and the Rust style guide are in `CLAUDE.md`.

To add a sample: put the kernel in `kernels/`, add a module in
`src/samples/` with `pub fn run(gpu: &Gpu) -> Result<()>`, and register it in
`samples::ALL`.

## Notes

- `Gpu::new` takes the first GPU found, falling back to any OpenCL device.
- macOS ships OpenCL 1.2 only (deprecated by Apple, but still working), so the
  kernels stick to 1.2 features.
