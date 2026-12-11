# CLAUDE.md

Guidance for Claude Code (and humans) working in this repository.

## Layout

Two applications in one repository:

- `rust/`: the `spikke` binary (Cargo project). Everything from "Project" to "Rust style guide"
  below is about it; run every `cargo` command from `rust/`.
- `web/`: the monitor's web page (React, TypeScript, Rsbuild). See "Web application" at the end.
- `docs/architecture/`: the proposals (HTML). `architecture-overview.html` joins them.
- `docs/guide.html`: the interactive guide to everything that is built, from the space down to
  the shader. Its calculators repeat the rules of `format.rs`, `plan.rs` and `gpu.rs` in
  JavaScript: change them together.

## Project

`spikke` creates and processes node/edge graphs larger than GPU memory and RAM, on WebGPU from
Rust through the [`wgpu`](https://crates.io/crates/wgpu) crate, with a WGSL compute shader. It
is application code, not a library: API-design rules below are strong recommendations, and
simplicity beats generality. macOS and Linux only (`std::os::unix::fs::FileExt`).

A graph's nodes live in a space of up to 5 dimensions (sizes up to 65 536, `SPACE` like
`64x64x16`), one node per point, numbered in mixed radix with dimension 0 the least significant.
A node record is 17 bytes (version byte + 16 info bytes) and an edge record 16 bytes (version
byte + "to", the target's position as 5 × u16, + 5 info bytes), `EDGES` per node. Positions and
an edge's "from" aren't stored: they follow from the record's index. All in one binary graph file
(format v3: 80-byte header with the dimension sizes, the shard and the network id, then the node
and edge sections; see README). A file holds one shard of a network: a run of consecutive nodes,
`Shape::first_node` on; record `r` of the file is node `first_node + r`.
`spikke SPACE EDGES [OUT]` creates a graph file; `spikke PATH` processes one in place. Chunks of
consecutive nodes are streamed through the GPU from RAM (`gpu`/`ram` tiers) or from the file
(`file` tier), as planned from the GPU limits and the RAM and GPU budgets.

- `rust/shaders/graph.wesl`: the compute shader, in WESL (WGSL plus `import package::module::item;`).
  `build.rs` compiles it and the modules it imports into `$OUT_DIR/graph.wgsl` with the `wesl`
  crate; `chunk_processor.rs` embeds that with `include_str!`. Shader files are `.wesl`, and
  `wesl.toml` is the project file wgsl-analyzer needs to resolve the imports in the editor.
  `navigate.wesl` holds the record and space helpers, `bindings.wesl` the buffers (declared once,
  imported elsewhere), `constants.wesl` the record layout (must match `format.rs`).
- `rust/shaders/navigate_test.wesl`: test entry points for the helpers, compiled by `build.rs` to
  `$OUT_DIR/navigate_test.wgsl` and run by `src/shader_tests.rs`.
- `rust/src/main.rs`: entry point (parse, run, print errors).
- `rust/src/cli.rs`: command-line parsing into a `Command`.
- `rust/src/run.rs`: runs a command: safety checks, plan output, the chunk loops of each tier
  (host reads and writes in 64 MiB slices, `IO_SLICE_BYTES`), new files and in-place
  overwrites.
- `rust/src/plan.rs`: tier and chunk-size planning (pure, no I/O).
- `rust/src/format.rs`: file header encode/decode/validation, section layout, `Dimensions` and
  positions.
- `rust/src/graph_file.rs`: positioned section reads and writes, status flag, fsync, and the advisory
  lock (`flock`) that keeps two runs off one file.
- `rust/src/chunk_processor.rs`: GPU step for one chunk (upload, dispatch, read back, check).
- `rust/src/gpu.rs`: shared host code (adapter and device pick, pipeline build with
  shader diagnostics, buffer helpers, timed dispatch).
- `rust/src/monitor.rs`: what `spikke monitor` answers, as a function from request to
  response: the embedded page, the file list, byte ranges; the token, `Host` and `Origin` checks;
  the peers' files and requests passed on to them (through the `Peers` trait, faked in tests).
- `rust/src/monitor_server.rs`: the monitor's HTTP loop (`tiny_http`, one thread) and the token;
  with `--identity`, the socket peers connect to (a thread per connection).
- `rust/src/identity.rs`: a machine's Ed25519 key pair (`spikke key new`) and public keys.
- `rust/src/link.rs`: the encrypted link between machines: TLS 1.3 (`rustls`) where each side
  accepts only the keys of its peers file, carrying one `GET` and its answer per connection.
- `rust/src/web_assets.rs`: the web build embedded by `build.rs` from `web/build`, and the page
  served without one.
- `rust/src/shader_tests.rs`: GPU tests of the `navigate.wesl` helpers, each through one entry point
  of `navigate_test.wesl`, compared with the host's computation.
- `rust/src/system.rs`: total RAM and free disk space.
- `rust/src/interrupt.rs`: Ctrl-C: the stop flag checked between steps, and the file state a second
  Ctrl-C cleans up or reports before it quits.
- `rust/src/progress.rs`: progress bars on stderr and byte formatting.
- `rust/tests/cli.rs`: end-to-end tests of the binary.

The file format version (`VERSION` in `format.rs`) must be bumped on any change to the file
layout, so older files are refused instead of misread.

Overwriting a user's file is the dangerous path: the status flag is set to "being written" and
synced before the first data write, and cleared only after the final sync. Keep that order.
Status changes go through `Interrupt` (`create_file`, `start_overwrite`, `complete_file`), so a
second Ctrl-C reports or removes the file according to the status it really has.

## Commands

```bash
cd rust
cargo build --release
cargo run --release -- info             # list WebGPU adapters
cargo run --release -- 64x64x16 3 g.bin # new graph: a 64 × 64 × 16 space, 3 edges per node
cargo run --release -- g.bin            # process g.bin in place
cargo run --release -- g.bin --adapter intel   # on the adapter whose info line contains "intel"
cargo run --release -- 64x64x16 3 part.bin --shard 0/2   # only the first half of that network
cargo run --release -- monitor g.bin    # web page over graph files; needs web/build to show the page
cargo run --release -- key new a.key    # a key pair, to link monitors on different machines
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
- Storage arrays are `u32` words, but the 17-byte node records aren't
  word-aligned: neighbouring nodes share a word. Writes to a shared word from
  different invocations race; use atomics or give each invocation whole words
  (`process` takes 4 nodes = 17 words, plus their 16-byte edges, per
  invocation).
- Declare bindings once, in `bindings.wesl`, and import them. naga's Metal
  backend can't pass a storage array where a function expects a value array
  (`Position`): copy it element by element (`getFirstPosition`).
- `target` is a reserved word in WGSL; don't use it as a name.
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

## Web application

`web/` is the page `spikke monitor` serves (see `docs/architecture/web-monitor-proposal.html`).
`rust/build.rs` embeds `web/build` in the binary, so after a change to the page run
`npm run build` and then build spikke again. `PUBLIC_MONITOR_URL` picks the data source: empty
(the production build) asks the server that served the page; `mock` (the default of `npm start`
and of the tests) answers from generated example data (`src/core/api/mockBaseQuery.ts`); a URL
asks that monitor, which must be started with `--dev-origin`. The request paths and answer shapes
of `mockBaseQuery.ts` and `rust/src/monitor.rs` must stay the same.

The monitor only reads, and must stay that way: no request may change a file or a run. It never
holds a file lock between requests.

The browser's side of the monitor stays on `127.0.0.1` behind the token. Machines reach each
other only over the link (`link.rs`): never add a second way in, and never let a peer's answer
reach the browser as anything but JSON or bytes. Monitors are equals: a peer is answered about
this machine's own files only (`/peer/…`), so a request is never passed on twice. The page puts
the shards of a network together (`domain/network`); a record index in a request counts within
one file, a neuron index on the page within the whole network.

```bash
cd web
npm install
npm start            # dev server
npm run build        # production build into web/build
npm test             # vitest
npm run check        # biome: lint and format check
npm run typecheck
```

Before calling web work done: `npm run check`, `npm run typecheck` and `npm test` clean.

Layers in `web/src`, each allowed to import only from those listed:

- `app/`: entry point, providers, routing. Imports anything.
- `pages/`: one folder per route (`X.page.tsx`, `useXPage.ts`, `X.css.ts`, `index.ts`). A page
  composes features and holds no logic of its own beyond its hook. Imports anything below.
- `features/`: one capability each (`api/`, `store/`, `components/`, `hooks/`, `utils/`,
  `constants/`, `index.ts` as the public API). Imports domain, shared, core, design system. A
  feature doesn't import another feature; the page connects them.
- `domain/`: entities and pure logic (`space`, `record`, `replica`, `network`, `traffic`), no React. Imports
  shared and core. `domain/record/constants` must match `rust/src/format.rs`.
- `designSystem/`: the components of `@neuint/system-ui`, re-exported as `@ds`, and the tokens
  (its palette) for the app's own layout. Import components from `@ds`, never from the package.
  Add a component of our own only when the library has none; no Tailwind, no other UI library.
- `shared/`: generic helpers. Imports core.
- `core/`: store, the one API (`monitorApi`, features inject endpoints), routes, page layout.
  `core/store/store.ts` lists the feature reducers; nothing else in core imports a feature.

Conventions: components are `Name.component.tsx` with styles in `Name.css.ts` (Vanilla Extract,
design tokens only, for layout and what the library doesn't cover) and props in `Name.props.d.ts`; a Redux slice has its own folder with
`xSlice.ts`, `xSlice.types.d.ts`, `xSlice.selectors.ts`, `tests/`, `index.ts`; data from the API
goes into the store unprocessed and is shaped in selectors, hooks or domain utilities; tests sit
in a `tests/` folder next to what they test; imports use the aliases (`@core`, `@domain/*`,
`@features/*`, `@ds`, `@shared/*`, `@pages/*`, `@testing`).
