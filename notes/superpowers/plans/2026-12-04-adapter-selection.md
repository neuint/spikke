# Adapter Selection by Name Implementation Plan

> **For agentic workers:** REQUIRED SUB-SKILL: Use superpowers:subagent-driven-development (recommended) or superpowers:executing-plans to implement this plan task-by-task. Steps use checkbox (`- [ ]`) syntax for tracking.

**Goal:** `--adapter NAME` picks the WebGPU adapter whose `spikke info` line contains NAME
(case-insensitive) for both job commands.

**Architecture:** A pure matcher in `gpu.rs` chooses one index from the adapter lines. `Gpu`
construction and `print_adapters` share one enumeration function, so `info` lines and selection
always agree. `cli.rs` carries the name in `Options`; `run.rs` passes it to `Gpu::try_new`.

**Tech Stack:** Rust 2024, wgpu 30 (`Instance::enumerate_adapters`), pollster.

**Spec:** docs/superpowers/specs/2026-12-04-adapter-selection-design.md

**Branch:** work on `main` directly, no worktree (user's instruction). Do not push.

## Global Constraints

- The match target is the line `describe_adapter` produces (what `spikke info` prints after
  `Adapter N: `), e.g. `AMD Radeon Pro 555X (Metal, DiscreteGpu)`.
- The match is case-insensitive and on a substring; exactly one adapter must match, otherwise refuse
  before anything is created or written.
- If NAME equals one adapter's `name` exactly (case-insensitive), that adapter wins even if NAME
  is also part of other lines. This is the planner's call: a typed full name must work.
- Without `--adapter`, behavior is unchanged (`PowerPreference::HighPerformance`).
- `info --adapter …` is refused. `--adapter` twice, or without a value, or with an empty or
  whitespace-only value, is refused.
- CLAUDE.md rules apply:
  - conventional commits ending with `Co-Authored-By: Claude Opus 5.5 <noreply@anthropic.com>`;
  - no `unsafe`;
  - `cargo fmt`, `cargo clippy --release --all-targets -- -D warnings` and
    `cargo test --release` must be clean before calling it done.

## Review Focus

1. Two identical cards make identical lines. NAME then matches 2 and is refused as ambiguous,
   never silently picking the first. Pinned in Task 1 (`ambiguous_identical_lines`).
2. NAME in a different case from the adapter name still matches. Pinned in Task 1
   (`matches_case_insensitively`).
3. An empty `--adapter ""` would match everything. It is refused at parse time. Pinned in Task 2
   (`rejects_empty_adapter`).
4. A non-matching NAME must fail before OUT is created. Pinned in Task 2
   (`unknown_adapter_creates_nothing`).
5. `info --adapter x` must be refused, not ignored. Pinned in Task 2 (`rejects_adapter_with_info`).

---

### Task 1: Adapter matcher and selection in `gpu.rs`

**Files:**
- Modify: `src/gpu.rs` (`Gpu::try_new`, `print_adapters`, new helpers and tests)
- Modify: call sites of `Gpu::try_new()`: `src/chunk_processor.rs` tests, `src/gpu.rs` tests,
  `src/run.rs:107`. Pass `None` for now.

**Interfaces:**
- Produces:
  - `pub fn try_new(adapter: Option<&str>) -> Result<Gpu>`: with `None`, the current
    high-performance pick; with `Some(name)`, the single adapter that `match_adapter` picks from
    `adapters()`.
  - `fn adapters(instance: &Instance) -> Vec<Adapter>`: the one enumeration used by both
    `try_new` and `print_adapters` (`enumerate_adapters(Backends::all())` on the env-configured
    instance, as `print_adapters` does today).
  - `fn match_adapter(name: &str, adapters: &[(String, String)]) -> Result<usize>`:
    - Each tuple is (adapter `name`, `describe_adapter` line).
    - It returns the index, or an error whose text is exactly:
      - none: `no adapter matches "{name}"; the adapters are:` then one `\n  {line}` per adapter;
      - several: `"{name}" matches {k} adapters; give more of the name:` then one `\n  {line}`
        per match.
    - If there are no adapters at all: `no WebGPU adapter found`.

- [ ] **Step 1: Write the failing unit tests in `gpu.rs` `mod tests`** (no GPU needed)

```rust
fn list() -> Vec<(String, String)> {
    [("AMD Radeon Pro 555X", "AMD Radeon Pro 555X (Metal, DiscreteGpu)"),
     ("Intel(R) UHD Graphics 630", "Intel(R) UHD Graphics 630 (Metal, IntegratedGpu)")]
        .map(|(n, l)| (n.to_string(), l.to_string())).to_vec()
}
#[test] fn matches_part_of_name() { assert_eq!(match_adapter("intel", &list()).unwrap(), 1); }
#[test] fn matches_case_insensitively() { assert_eq!(match_adapter("rAdEoN", &list()).unwrap(), 0); }
#[test] fn matches_backend_and_type_text() {
    assert_eq!(match_adapter("integrated", &list()).unwrap(), 1);
}
#[test] fn no_match_lists_adapters() {
    let err = match_adapter("nvidia", &list()).unwrap_err().to_string();
    assert!(err.starts_with("no adapter matches \"nvidia\"; the adapters are:"), "{err}");
    assert!(err.contains("\n  AMD Radeon Pro 555X (Metal, DiscreteGpu)"), "{err}");
    assert!(err.contains("\n  Intel(R) UHD Graphics 630 (Metal, IntegratedGpu)"), "{err}");
}
#[test] fn several_matches_refused() {
    let err = match_adapter("metal", &list()).unwrap_err().to_string();
    assert!(err.starts_with("\"metal\" matches 2 adapters; give more of the name:"), "{err}");
}
#[test] fn ambiguous_identical_lines() {
    let twins = vec![list()[0].clone(), list()[0].clone()];
    assert!(match_adapter("amd", &twins).unwrap_err().to_string().contains("matches 2 adapters"));
}
#[test] fn exact_name_wins_over_substring() {
    let list = vec![("GPU".to_string(), "GPU (Vulkan, Cpu)".to_string()),
                    ("GPU Pro".to_string(), "GPU Pro (Vulkan, DiscreteGpu)".to_string())];
    assert_eq!(match_adapter("gpu", &list).unwrap(), 0);
}
#[test] fn no_adapters() {
    assert_eq!(match_adapter("x", &[]).unwrap_err().to_string(), "no WebGPU adapter found");
}
```

- [ ] **Step 2: Run** `rtk proxy cargo test --release --lib gpu::tests` and check that it FAILS to compile
  (`match_adapter` not found).
- [ ] **Step 3: Implement** `match_adapter`, `adapters`, and `try_new(adapter: Option<&str>)`.
  - `print_adapters` must use `adapters()`.
  - Update every `Gpu::try_new()` call to `Gpu::try_new(None)`.
  - Update the `try_new` doc comment, which mentions only the high-performance pick.
- [ ] **Step 4: Run** `rtk proxy cargo test --release` and check that everything PASSES. Then run
  `cargo clippy --release --all-targets -- -D warnings` and check that it is clean.
- [ ] **Step 5: Commit** `feat(gpu): pick an adapter by part of its name`

### Task 2: `--adapter` on the command line, docs

**Files:**
- Modify: `src/cli.rs` (`Options`, `parse`, tests)
- Modify: `src/run.rs` (`Setup::try_new` passes `options.adapter.as_deref()`; `print_usage`)
- Modify: `tests/cli.rs`, `README.md` (usage and options), `CLAUDE.md` (commands)

**Interfaces:**
- Consumes: `Gpu::try_new(adapter: Option<&str>)` from Task 1.
- Produces: `Options { adapter: Option<String>, .. }`.

- [ ] **Step 1: Write the failing parse tests in `cli.rs`**

```rust
#[test] fn parses_adapter_for_both_commands() {
    // `spikke 10 2 --adapter intel` → New with options.adapter == Some("intel")
    // `spikke g.bin --adapter "AMD Radeon"` → Process with options.adapter == Some("AMD Radeon")
}
#[test] fn rejects_adapter_with_info() {
    let err = parse(&args(&["info", "--adapter", "intel"])).unwrap_err().to_string();
    assert!(err.contains("--adapter"), "{err}");
}
#[test] fn rejects_empty_adapter() {
    for value in ["", "  "] {
        assert!(parse(&args(&["10", "2", "--adapter", value])).is_err());
    }
}
#[test] fn rejects_repeated_or_missing_adapter() {
    let twice = parse(&args(&["10", "2", "--adapter", "a", "--adapter", "b"])).unwrap_err();
    assert!(twice.to_string().contains("given more than once"), "{twice}");
    let missing = parse(&args(&["10", "2", "--adapter"])).unwrap_err();
    assert!(missing.to_string().contains("--adapter needs a NAME"), "{missing}");
}
```

- [ ] **Step 2: Write the failing CLI tests in `tests/cli.rs`**
  - `unknown_adapter_creates_nothing`: `spikke 10 2 OUT --adapter no-such-gpu-xyz` fails with
    `no adapter matches "no-such-gpu-xyz"`, and OUT does not exist.
  - `selected_adapter_is_used`: run `spikke info`, take the text after `Adapter 0: ` on its
    first `Adapter` line, then run `spikke 10 2 OUT --adapter <that line>`. It succeeds, and stdout
    contains `Using <that line>`. Passing the whole line works because the line is a substring of
    itself.
- [ ] **Step 3: Run** `rtk proxy cargo test --release` and check that the new tests FAIL.
- [ ] **Step 4: Implement**:
  - In `parse`, add `--adapter NAME`, following the `--ram-budget` pattern: refuse it given
    twice, with no value, or with an empty value. The empty-value error is `--adapter needs a NAME`.
  - `["info"]` with `options.adapter.is_some()` gives the error
    `--adapter only applies when running a job, not to info`.
  - `Setup::try_new` passes the name on.
  - Usage text: add `[--adapter NAME]` to both job lines, and add an option line:
    `--adapter NAME      use the adapter whose \`spikke info\` line contains NAME (any case);
    default: the high-performance one`.
  - Mirror the usage in README.md, and add one `--adapter` example to CLAUDE.md's Commands.
- [ ] **Step 5: Run** `cargo fmt`, `cargo clippy --release --all-targets -- -D warnings` and
  `rtk proxy cargo test --release`. All must be clean or PASS.
- [ ] **Step 6: Commit** `feat(cli): select the adapter with --adapter NAME`
