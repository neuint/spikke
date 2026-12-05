# CLAUDE.md

Guidance for Claude Code (and humans) working in this repository.

## Project

`spikke` creates and processes node/edge graphs larger than GPU memory and RAM, on WebGPU from
Rust through the [`wgpu`](https://crates.io/crates/wgpu) crate, with a WGSL compute shader. It
is application code, not a library: API-design rules below are strong recommendations, and
simplicity beats generality. macOS and Linux only (`std::os::unix::fs::FileExt`).

A graph has `NODES` 12-byte node records and `EDGES` 14-byte edge records per node, stored in one
binary graph file (format v1: 64-byte header, then the node and edge sections; see README).
`spikke NODES EDGES [OUT]` creates a graph file; `spikke PATH` processes one in place. Chunks of
consecutive nodes are streamed through the GPU from RAM (`gpu`/`ram` tiers) or from the file
(`file` tier), as planned from the GPU limits and the RAM and GPU budgets.

- `shaders/graph.wesl`: the compute shader, in WESL (WGSL plus `import package::module::item;`).
  `build.rs` compiles it and the modules it imports into `$OUT_DIR/graph.wgsl` with the `wesl`
  crate; `chunk_processor.rs` embeds that with `include_str!`. Shader files are `.wesl`, and
  `wesl.toml` is the project file wgsl-analyzer needs to resolve the imports in the editor.
- `src/main.rs`: entry point (parse, run, print errors).
- `src/cli.rs`: command-line parsing into a `Command`.
- `src/run.rs`: runs a command: safety checks, plan output, the chunk loops of each tier
  (host reads and writes in 64 MiB slices, `IO_SLICE_BYTES`), new files and in-place
  overwrites.
- `src/plan.rs`: tier and chunk-size planning (pure, no I/O).
- `src/format.rs`: file header encode/decode/validation and section layout.
- `src/graph_file.rs`: positioned section reads and writes, status flag, fsync, and the advisory
  lock (`flock`) that keeps two runs off one file.
- `src/chunk_processor.rs`: GPU step for one chunk (upload, dispatch, read back, check).
- `src/gpu.rs`: shared host code (adapter and device pick, pipeline build with
  shader diagnostics, buffer helpers, timed dispatch).
- `src/system.rs`: total RAM and free disk space.
- `src/interrupt.rs`: Ctrl-C: the stop flag checked between steps, and the file state a second
  Ctrl-C cleans up or reports before it quits.
- `src/progress.rs`: progress bars on stderr and byte formatting.
- `tests/cli.rs`: end-to-end tests of the binary.

The file format version (`VERSION` in `format.rs`) must be bumped on any change to the file
layout, so older files are refused instead of misread.

Overwriting a user's file is the dangerous path: the status flag is set to "being written" and
synced before the first data write, and cleared only after the final sync. Keep that order.
Status changes go through `Interrupt` (`create_file`, `start_overwrite`, `complete_file`), so a
second Ctrl-C reports or removes the file according to the status it really has.

## Commands

```bash
cargo build --release
cargo run --release -- info             # list WebGPU adapters
cargo run --release -- 1000 3 g.bin     # new graph: 1000 nodes, 3 edges per node
cargo run --release -- g.bin            # process g.bin in place
cargo run --release -- g.bin --adapter intel   # on the adapter whose info line contains "intel"
cargo test --release                    # needs a GPU adapter
cargo fmt
cargo clippy --release --all-targets -- -D warnings
```

Before calling work done: `cargo fmt`, `cargo clippy --release --all-targets -- -D warnings`
clean, and `cargo test --release` passing.

Test-only environment hooks (for the integration tests; never set them in real runs):

- `SPIKKE_TEST_FREE_DISK_BYTES=<n>` replaces the measured free disk space.
- `SPIKKE_TEST_INTERRUPT_AFTER_CHUNKS=<k>` acts as Ctrl-C right after chunk step `k`. The file
  tier counts one step per chunk (read, processed and written back); the gpu and ram tiers count
  each chunk once when processed and once when written, so `k = 2n` lands after the last write.
- `SPIKKE_TEST_QUIT_AFTER_CHUNKS=<k>` acts as two Ctrl-Cs (a forced quit) right after chunk step
  `k`, counted the same way.

## Commit messages

Every commit subject follows `<type>: <message>`
([Conventional Commits](https://www.conventionalcommits.org/)), optionally
with a scope: `<type>(<scope>): <message>`.

- Types: `feat` (new feature), `fix` (bug fix), `docs`, `style` (formatting
  only), `refactor`, `perf`, `test`, `build` (Cargo, dependencies), `ci`,
  `chore`, `revert`.
- Message: imperative, lower case, no trailing period, subject ≤ 72 chars.
- Breaking change: `!` after the type (`feat!: …`) and a `BREAKING CHANGE:`
  line in the body.
- Examples: `feat(compute): fill node records`,
  `fix(gpu): fall back to wall-clock timing without timestamp queries`,
  `docs: describe buffer layout in README`.

## WebGPU conventions

- The device gets the **adapter's own limits**, not WebGPU's portable
  defaults, because buffers grow with the node and edge counts. Check sizes against
  `device.limits()` and return an error; never let wgpu's validation panic. Create buffers with
  `Gpu::buffer` and upload with `Gpu::upload`: they run inside out-of-memory and validation error
  scopes, so a failed allocation is an error, not a panic.
- Optional features (such as `TIMESTAMP_QUERY`) must have a fallback.
- Dispatch `gpu::group_count(n, WORKGROUP_SIZE)` workgroups. `Gpu::dispatch`
  spreads them over a 2D grid past 65 535, so shaders use the flat index
  `gid.x + gid.y * num_workgroups.x * WORKGROUP_SIZE` and guard `if (i < n)`.
- Storage arrays are `u32` words, but the 14-byte edge records aren't
  word-aligned: neighbouring edges share a word. Writes to a shared word
  from different invocations race; use atomics or give each invocation whole
  words.
- Workgroup barriers must be in uniform control flow: every invocation
  reaches them.
- Pass compile-time constants as WGSL `override` constants through
  `Gpu::pipeline` (`&[("WORKGROUP_SIZE", 256.0)]`), with a default in the
  shader.
- Scalars go in a uniform params struct: `#[repr(C)]` + `bytemuck::Pod` in
  Rust, field for field the same as the WGSL struct.
- Check GPU output on the host and report GPU time from `Gpu::dispatch`.
  Compare floats with a tolerance, never `==`.

## Rust style guide

Follows the [Google Rust Style Guide](https://google.github.io/styleguide/rustguide.html)
([source](https://raw.githubusercontent.com/google/styleguide/refs/heads/gh-pages/rustguide.md)),
which builds on the official
[Rust Style Guide](https://doc.rust-lang.org/nightly/style-guide/) and
[Rust API Guidelines](https://rust-lang.github.io/api-guidelines/). Summary of
the rules that apply here (Chrome-, Android- and Fuchsia-only rules left out);
read the source for the reasoning.

### Code organization

- Name a leaf module and its file after its main item (`Foo` → `foo.rs`).
- Non-leaf modules (`mod.rs`) hold only `mod` declarations, re-exports and a
  small amount of glue code. Put real logic in leaf modules.
- No glob imports, except `use super::*` in inline `mod tests`.
- A `use` imports from one module only: `use a::b::{C, D};` yes,
  `use a::{b::C, E};` no.
- Import traits inside the function that uses them, unless used throughout
  the file.
- Call free functions from other modules qualified by module:
  `use std::mem;` + `mem::swap(..)`, not `use std::mem::swap;`.
- Import types and use them unqualified (`Buffer`, not `memory::Buffer`),
  unless the name is ambiguous (`io::Error`) or would need renaming.

### Formatting

- `rustfmt` is authoritative; settings are in `rustfmt.toml` (100 columns).
- `#[rustfmt::skip]` only for deliberate manual alignment (e.g. matrices) or
  generated code, never for personal taste.

### Ownership and inputs/outputs

- Prefer unique ownership and borrows over `Rc`/`Arc`, and borrows over
  `.clone()`, unless borrowing gets unreasonably complex.
- Take the most flexible borrowed form: `&[T]` not `&Vec<T>`, `&str` not
  `&String`, `&T` not `&Box<T>`, `Option<&T>` not `&Option<T>`.
- Returning `Vec<T>` and accepting `&[T]` is fine in application code; don't
  generalize to iterators or `impl Into<T>` without a need.
- Use an `enum` instead of a `bool` parameter when the meaning isn't obvious
  at the call site.

### Errors

- `Option` when the reason for failure is obvious; `Result` when the caller
  needs to know why (wgpu calls, I/O); `panic!` only for bugs and broken
  invariants.
- Prefer `expect("why this can't fail")` over `unwrap()`.
- Prefer pattern matching (`if let`, `let … else`) over check-then-unwrap.
- Give `assert!` a message that explains why the condition should hold or
  includes the bad value; don't just restate the condition.
- Never use `panic::catch_unwind`.

### Types and traits

- Use a newtype instead of a type alias when the meaning differs, when it's
  easy to mix values up, or when it needs its own API.
- Prefer named fields over tuples (newtypes and very local tuples excepted).
- Add trait impls when needed; use `#[derive]` over manual impls; implement
  standard traits (`FromStr`, `Default`, …) instead of look-alike methods.
- Define a trait only for generics, `impl Trait`/`dyn Trait`, or an extension
  trait (named `…Ext`). Don't use traits just to organize code.
- If you implement `len()`, implement `is_empty()` too.

### Naming

- Follow std naming: `as_`/`to_`/`into_` conversions, `foo()`/`foo_mut()`/
  `set_foo()`/`take_foo()`/`replace_foo()`/`with_foo()` accessors.
- Constructors: `new()`, `new_with_foo()`; one that returns `Result` is
  `try_new()`. Conversions: `from_foo()` paired with a `From` impl.
- No abbreviations that an outsider wouldn't know, and no dropped letters
  (`count`, not `cnt`). Well-known ones (`gpu`, `cpu`, `id`) are fine.
- Descriptive lifetime names; single letters only for simple input/output
  relationships. Generic parameter names hint at the bound.

### Documentation

- `///` on public items, `//!` at the top of a module, `//` for
  implementation notes. Markdown, full sentences.
- Say something the code doesn't: skip comments that repeat the name.
- Document panics, and invariants of anything `unsafe`.

### Unsafe

- Avoid `unsafe` unless safe code can't do it. `wgpu` and `bytemuck` cover
  everything here with safe APIs, so the crate has no `unsafe`; keep it that
  way unless there is no alternative.
- Every `unsafe` block gets a `// SAFETY:` comment explaining why it is sound;
  every `unsafe fn` gets a `# Safety` doc section.

### Other

- No unstable features; builds on stable Rust.
- Add explicit types where inference hides them, especially after `.into()`,
  `.parse()`, `.collect()` and long iterator chains. Prefer annotating the
  variable over a turbofish.
- Use short combinator chains where they help (`any`, `sum`); write a `for`
  loop when a chain gets long, branches or mutates outside state. Don't build
  chains in a `for` header; avoid `for_each`.
- Use `format!`/`write!` to join more than two strings or fill in templates.
- `#[must_use]` on functions whose result must not be ignored (unless the
  return type already is, like `Result`).
- Operator overloading only for its math/logic meaning.
- No code that runs before `main()`.
