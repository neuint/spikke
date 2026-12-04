# CLAUDE.md

Guidance for Claude Code (and humans) working in this repository.

## Project

`spikke` runs parallel computations on WebGPU from Rust, through the
[`wgpu`](https://crates.io/crates/wgpu) crate, with WGSL compute shaders. It is application code,
not a library: API-design rules below are strong recommendations, and
simplicity beats generality.

Given `NODES` and `EDGES` (edges per node) on the command line, it allocates
a node buffer of `12 * NODES` bytes (one 12-byte record per node) and an edge
buffer of `14 * NODES * EDGES` bytes (`EDGES` 14-byte records per node), and
runs `NODES` shader invocations, one per node.

- `shaders/compute.wgsl`: the compute shader, embedded with `include_str!`.
- `src/compute.rs`: host side of the job (buffers, dispatch, result check).
- `src/gpu.rs`: shared host code (adapter and device pick, pipeline build with
  shader diagnostics, buffer helpers, timed dispatch).
- `src/main.rs`: CLI.

## Commands

```bash
cargo build --release
cargo run --release -- info     # list WebGPU adapters
cargo run --release -- 1000 3   # 1000 nodes, 3 edges per node
cargo fmt
cargo clippy --release -- -D warnings
```

Before calling work done: `cargo fmt`, `cargo clippy` clean, and the job
exits 0 for small, odd and large sizes (e.g. `1 1`, `1000 3`,
`50000001 3`).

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
  `device.limits()` and return an error; never let wgpu's validation panic.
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
