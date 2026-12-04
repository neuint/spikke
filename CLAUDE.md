# CLAUDE.md

Guidance for Claude Code (and humans) working in this repository.

## Project

`spikke` runs parallel computations on WebGPU from Rust, through the
[`wgpu`](https://crates.io/crates/wgpu) crate, with WGSL compute shaders. It is application code,
not a library: API-design rules below are strong recommendations, and
simplicity beats generality.

- `shaders/*.wgsl`: WGSL compute shaders, embedded with `include_str!`.
- `src/gpu.rs`: shared host code (adapter and device pick, pipeline build with
  shader diagnostics, buffer helpers, timed dispatch).
- `src/samples/`: one host-side driver per shader; `mod.rs` holds the registry.
- `src/main.rs`: CLI.

## Commands

```bash
cargo build --release
cargo run --release -- info     # list WebGPU adapters
cargo run --release -- all      # run all samples (each checks against CPU)
cargo fmt
cargo clippy --release -- -D warnings
```

Before calling work done: `cargo fmt`, `cargo clippy` clean, and
`cargo run --release -- all` exits 0.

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
- Examples: `feat(samples): add prefix-sum shader`,
  `fix(gpu): fall back to wall-clock timing without timestamp queries`,
  `docs: describe WebGPU default limits in README`.

## WebGPU conventions

- Stay within WebGPU's **default limits** (`Limits::default()`), so samples
  run on any implementation: at most 256 invocations per workgroup, 65 535
  workgroups per dimension, 128 MiB per storage binding.
- Optional features (such as `TIMESTAMP_QUERY`) must have a fallback.
- Dispatch `gpu::group_count(n, size)` workgroups; every shader guards with
  `if (i < n)` or equivalent.
- Workgroup barriers must be in uniform control flow: every invocation reaches
  them (pad edge tiles with zeros instead of returning early).
- Workgroup-memory reductions need a power-of-two workgroup size.
- Pass compile-time constants as WGSL `override` constants through
  `Gpu::pipeline` (`&[("TILE", 16.0)]`), with a default in the shader.
- Scalars go in a uniform params struct: `#[repr(C)]` + `bytemuck::Pod` in
  Rust, field for field the same as the WGSL struct.
- Every sample verifies GPU output against a CPU reference and reports GPU
  time from `Gpu::dispatch`. Compare floats with a tolerance, never `==`.
- New sample: shader in `shaders/`, module in `src/samples/` exposing
  `pub fn run(gpu: &Gpu) -> gpu::Result<()>`, entry in `samples::ALL`.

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
