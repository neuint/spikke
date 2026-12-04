# Adapter selection by name (short design)

## Intent

Let the user choose which WebGPU adapter a run uses. Today every run takes wgpu's
high-performance adapter, so on a machine with two GPUs (e.g. AMD Radeon Pro 555X + Intel UHD
630) the other one can never be used. The adapter also sets the GPU limits that plan the chunks,
so a different adapter can change chunk size and tier.

## Goals

- `--adapter NAME` on both job commands: `spikke NODES EDGES [OUT] --adapter NAME` and
  `spikke PATH --adapter NAME`.
- NAME is part of the adapter's name, matched case-insensitively (the user's choice).
- Without the flag, behavior is unchanged: the high-performance adapter.

## Non-goals

- Selecting by the index `spikke info` prints (the user preferred the name).
- Several adapters in one run.

## Anti-goals

- A NAME that matches nothing or more than one adapter must never silently fall back to some
  adapter: the run is refused before anything is created or written.

## Decisions

- **Match target (my call):** NAME is matched against the adapter line `spikke info` prints
  (`describe_adapter`: name, backend, device type, driver), e.g.
  `AMD Radeon Pro 555X (Metal, DiscreteGpu)`. So `intel`, `integrated` or `metal` work, and a card
  listed under two backends (Vulkan and GL on Linux) can be narrowed with the backend name.
- **Exactly one match:**
  - none → `no adapter matches "NAME"` and the list of adapter lines;
  - several → `"NAME" matches K adapters` and the matching lines, with a hint to give more of
    the name.
- **Same enumeration:** `info` and `--adapter` enumerate adapters the same way (one shared
  function), so every line `info` shows can be selected.
- **`info --adapter …`** is refused with a clear error rather than ignored.
- `--adapter` given twice, or without a value, is refused like the other flags.
- The selected adapter gets the same device setup as today (its own limits, timestamp queries
  when available).

## Approaches considered

1. **Substring of the adapter line (chosen):** readable and stable in scripts when the
   numbering changes (e.g. an eGPU is plugged in).
2. **Index from `spikke info`:** shorter, but the numbering can shift; not what the user wanted.
3. **wgpu's `WGPU_ADAPTER_NAME` environment variable only:** already exists, but is hidden from
   `--help` and matches the name only.

## Left to the builder

Internal names and signatures, the exact error wording within the rules above, and test
layout. The matcher is a pure function over adapter lines so it is unit-testable without a GPU.
