# Change glow in the 3D view: implementation plan

> **For agentic workers:** REQUIRED SUB-SKILL: Use superpowers:subagent-driven-development (recommended) or superpowers:executing-plans to implement this plan task-by-task. Steps use checkbox (`- [ ]`) syntax for tracking.

**Goal:** In the Network page's 3D view, neurons and synapses that change while a run goes on
glow and fade; the user picks which info bytes count, and whether moved synapses (`to`) show.

**Architecture:** The page reads the node and synapse sections about once a second with the
monitor's existing `bytes` requests (per piece, so a part that doesn't answer is not compared),
compares each read with the one before (pure code in `domain/change`), keeps the moment of the
last change of every neuron (`features/changeGlow`), and the 3D view (`features/spaceView`) paints
a fading glow from those moments. No change to the binary.

**Tech Stack:** React 19, TypeScript, Redux Toolkit + RTK Query, Vanilla Extract, vitest, biome;
`@neuint/system-ui` through `@ds`.

**Spec:** `notes/superpowers/specs/2026-12-16-change-glow-design.md`

## Global Constraints

- Web layers (`CLAUDE.md`, "Web application"): a feature never imports another feature; the
  page connects them. `domain/` has no React. Imports use the aliases (`@domain/*`, `@features/*`,
  `@ds`, `@core`, `@testing`). Components only from `@ds`.
- Conventions: components `Name.component.tsx` + `Name.css.ts` (+ `Name.props.d.ts`); a slice in
  its own folder with `xSlice.ts`, `xSlice.types.d.ts`, `xSlice.selectors.ts`, `tests/`,
  `index.ts`; tests in a `tests/` folder beside what they test.
- Values: `READ_EVERY_MS = 1000`, `FADE_MS = 3000`, `WATCH_ALL_NEURONS = 250_000`,
  `MAX_MOVES_DRAWN = 500`, `MAX_WATCH_REQUESTS = 64`; requests of at most
  `MAX_BYTES_PER_REQUEST` bytes (`@core`, 1 MiB, as `rust/src/engine/live/range.rs`).
- Byte numbering: neuron info bytes 0–15 are record bytes 1–16; synapse info bytes 0–4 are the
  last 5 record bytes; record byte 0 (the version) is never compared.
- Colours from `@ds` tokens: neuron glow `colors.primary` (green), synapse glow
  `colors.highlight` (cyan), moves `colors.warning` (yellow).
- Defaults: every neuron byte, every synapse byte and `to` on.
- The monitor only reads: no request may change a file or a run (nothing here adds a request).
- Done means, in `web/`: `npm run check`, `npm run typecheck`, `npm test` clean, `npm run build`;
  in `site/`: the same four; then `cargo build --release` in `rust/` (embeds `web/build`).

## Review Focus

1. A part that doesn't answer (409 inside a tick, `file` tier, unreachable) or answers late:
   nothing of it glows, and its next good read is compared with its last good one, never with
   zeros. Test: Task 2 `answers of a part that failed are null` and Task 4
   `a piece that was not read is not compared`.
2. A network of several parts where only some run: only the running parts are read. Test: Task 6
   `reads only the parts that run`.
3. Switching network, replica or section size: nothing read before is compared with the new
   reads. Test: Task 4 `forgets everything when the key changes`.
4. A `to` outside the space (a damaged record): no move, no crash. Test: Task 1
   `a target outside the space is no move`.
5. Every toggle off: no reads at all, and glows go. Test: Task 6 `reads nothing with every toggle off`.

---

### Task 1: Comparing two reads (`domain/change`)

**Files:**
- Create: `web/src/domain/change/index.ts`, `web/src/domain/change/types/index.d.ts`,
  `web/src/domain/change/constants/index.ts`, `web/src/domain/change/utils/compare.ts`
- Test: `web/src/domain/change/utils/tests/compare.test.ts`

**Interfaces:**
- Produces (from `@domain/change`):
  - `type Move = { source: number; target: number }` (neuron indices in the network)
  - `type Changes = { neurons: number[]; sources: number[]; moves: Move[] }`
  - `type ChangeMoments = { neuron: ReadonlyMap<number, number>; synapse: ReadonlyMap<number, number>; moves: readonly (Move & { at: number })[] }` (times in ms since the epoch)
  - `const FADE_MS = 3000`, `const MAX_MOVES_DRAWN = 500`
  - `changedNeurons(before: number[], after: number[], first: number, infoBytes: readonly number[]): number[]`
    — node records from network neuron `first` on; indices of neurons any of whose selected
    info bytes differ. Compares only whole records present in both.
  - `changedSynapses(before: number[], after: number[], first: number, sizes: Sizes, edgesPerNode: number, infoBytes: readonly number[], watchTo: boolean): { sources: number[]; moves: Move[] }`
    — edge records from neuron `first`'s first edge on; `sources` without repeats, in order.

- [ ] **Step 1: Write the failing tests** in `compare.test.ts`:
  - `finds the neurons whose selected info bytes changed`: two records of 17 bytes for neurons
    10 and 11; neuron 10 differs in info byte 2 (record byte 3), neuron 11 in info byte 9;
    `changedNeurons(before, after, 10, [2])` → `[10]`; `[2, 9]` → `[10, 11]`; `[]` → `[]`;
    a difference in record byte 0 only → `[]`.
  - `finds the sources of synapses whose selected info bytes changed`: `sizes = [4, 4]`
    (records of 10 bytes: version, 2 × u16, 5 info), `edgesPerNode = 2`, edges of neurons 6
    and 7 (`first = 6`); edge 1 (neuron 6) differs in info byte 4 (record byte 9), edge 2
    (neuron 7) in info byte 0 → with `[0, 4]` sources `[6, 7]`, with `[0]` `[7]`.
  - `finds the moves of synapses whose to changed`: edge 3 (neuron 7) `to` (1, 2) → (3, 1);
    `watchTo = true` → `moves` `[{ source: 7, target: 3 + 1 * 4 }]`; `watchTo = false` → `[]`.
  - `a target outside the space is no move`: new `to` (9, 0) with `sizes [4, 4]` → `moves` `[]`.
  - `compares only the records both reads have`: `after` one record shorter → no index past it.
- [ ] **Step 2: Run** `cd web && npx vitest run src/domain/change` — FAIL (module missing).
- [ ] **Step 3: Implement** the types, constants and both functions; record sizes from
  `NODE_BYTES` and `edgeBytes(sizes.length)` of `@domain/record`, the target index with
  `indexOf`/`isInside` of `@domain/space` (decode the `to` bytes as u16 LE, as `decodeSynapse`).
  `domain/change/index.ts` re-exports all of it.
- [ ] **Step 4: Run** the same command — PASS.
- [ ] **Step 5: Commit** `feat(web): compare two reads of records for changes`

### Task 2: Reading pieces one by one (`readBytes`, `domain/network`)

**Files:**
- Modify: `web/src/domain/network/utils/network.ts` (+ export in `domain/network/index.ts`)
- Modify: `web/src/features/readBytes/api/bytes.api.ts`, `web/src/features/readBytes/index.ts`
- Test: `web/src/domain/network/utils/tests/network.test.ts`, `web/src/features/readBytes/api/tests/bytes.api.test.ts` (create)

**Interfaces:**
- Produces:
  - `splitPieces(pieces: Piece[], maxRecords: number): Piece[]` in `@domain/network` — each
    piece cut into runs of at most `maxRecords` records, in order, gaps (`part: null`) kept whole.
  - `useGetPiecesQuery(request: StitchedRequest)` in `@features/readBytes`, endpoint
    `getPieces: build.query<(number[] | null)[], StitchedRequest>` — one answer per piece, in
    order: its bytes, or `null` for a gap, a failed request, or an answer shorter than
    `count * recordBytes`.

- [ ] **Step 1: Write the failing tests**:
  - `splits pieces into requests of at most so many records`: a piece of 10 records from 3 with
    `maxRecords = 4` → firsts `[3, 7, 11]`, counts `[4, 4, 2]`, same part; a gap of 9 stays one.
  - `answers of a part that failed are null` (in `bytes.api.test.ts`: `createStore()` from
    `@core/store` and `bytesApi.endpoints.getPieces.initiate(…)`; the tests answer from the mock data, so the
    failing piece names a replica the mock doesn't have): three pieces, the middle one failing →
    `[bytes, null, bytes]`; a gap → `null`.
- [ ] **Step 2: Run** `npx vitest run src/domain/network src/features/readBytes` — FAIL.
- [ ] **Step 3: Implement** `splitPieces` and the `getPieces` endpoint (reuse `bytesQuery`).
- [ ] **Step 4: Run** — PASS.
- [ ] **Step 5: Commit** `feat(web): read the pieces of a section one answer each`

### Task 3: The toggles (`features/changeGlow` slice and strip)

**Files:**
- Create: `web/src/features/changeGlow/store/{changeGlowSlice.ts, changeGlowSlice.types.d.ts, changeGlowSlice.selectors.ts, index.ts, tests/changeGlowSlice.test.ts}`
- Create: `web/src/features/changeGlow/components/ChangeControls/{ChangeControls.component.tsx, ChangeControls.css.ts, ChangeControls.props.d.ts, index.ts}`
- Create: `web/src/features/changeGlow/index.ts`, `web/src/features/changeGlow/constants/index.ts`
- Modify: `web/src/core/store/store.ts` (register the reducer), `web/src/designSystem/index.ts`
  (re-export `Checkbox`)

**Interfaces:**
- Produces:
  - `ChangeGlowState = { neuronBytes: number[]; synapseBytes: number[]; to: boolean }`, sorted
    byte lists; initial: `0..15`, `0..4`, `true`.
  - actions `toggleNeuronByte(byte: number)`, `toggleSynapseByte(byte: number)`,
    `setNeuronBytes(bytes: number[])`, `setSynapseBytes(bytes: number[])`, `setTo(on: boolean)`;
    `selectChangeGlow(state)`.
  - constants `NEURON_INFO_BYTES_SHOWN = 16`, `SYNAPSE_INFO_BYTES_SHOWN = 5`, `READ_EVERY_MS = 1000`,
    `WATCH_ALL_NEURONS = 250_000`, `MAX_WATCH_REQUESTS = 64`.
  - `ChangeControls` props: `{ state: ChangeGlowState; status: string | null; onNeuronByte(byte: number): void; onSynapseByte(byte: number): void; onNeuronBytes(bytes: number[]): void; onSynapseBytes(bytes: number[]): void; onTo(on: boolean): void }`
    — two rows (Neuron info, Synapse info), each with All / None buttons and a `Checkbox` per
    byte labelled with its number; a `to` checkbox on the synapse row; `status` (why nothing
    glows) as a soft line under them when not null. Swatches in the glow colours beside each row.

- [ ] **Step 1: Write the failing slice test** `starts with everything on and toggles bytes`:
  initial state as above; `toggleNeuronByte(3)` removes 3, again adds it back in order;
  `setSynapseBytes([])` → `[]`; out-of-range or non-integer bytes are ignored
  (`toggleNeuronByte(16)`, `toggleSynapseByte(1.5)` change nothing); `setTo(false)`.
- [ ] **Step 2: Run** `npx vitest run src/features/changeGlow` — FAIL.
- [ ] **Step 3: Implement** the slice, the selector, the store registration, and the component.
- [ ] **Step 4: Run** — PASS; `npm run typecheck` clean.
- [ ] **Step 5: Commit** `feat(web): choose which bytes of a change glow`

### Task 4: Moments of the last changes (`useChangeGlow`)

**Files:**
- Create: `web/src/features/changeGlow/utils/moments.ts`, `web/src/features/changeGlow/hooks/useChangeGlow.ts`
- Test: `web/src/features/changeGlow/utils/tests/moments.test.ts`

**Interfaces:**
- Consumes: Task 1 (`changedNeurons`, `changedSynapses`, `ChangeMoments`, `FADE_MS`,
  `MAX_MOVES_DRAWN`), Task 3 (`ChangeGlowState`).
- Produces:
  - `type Read = { key: string; first: number; bytes: number[] | null }` — one piece's answer:
    `key` names the piece (network id, section, part, first record), `first` its first network
    neuron.
  - `noteRead(moments: ChangeMoments, before: Map<string, Read>, reads: Read[], compare: (before: Read, after: Read) => Changes, now: number): ChangeMoments`
    — compares each read with the last good read of the same key (none → nothing), skips
    `bytes: null` (keeping that key's last good read), sets each changed neuron's moment to
    `now`, appends moves at `now`, drops moments older than `FADE_MS` and moves past the newest
    `MAX_MOVES_DRAWN`; updates `before` in place.
  - `useChangeGlow(args: { network: string; nodeReads: Read[]; edgeReads: Read[]; sizes: Sizes; edgesPerNode: number; state: ChangeGlowState }): ChangeMoments`
    — runs `noteRead` when new reads arrive (`changedNeurons` with `state.neuronBytes` for nodes,
    `changedSynapses` with `state.synapseBytes` and `state.to` for edges); forgets everything
    when `network` or `sizes` change; returns empty moments when every toggle is off.

- [ ] **Step 1: Write the failing tests** in `moments.test.ts`:
  - `notes the moment of each change`: a read, then one where neuron 4 changed → neuron 4 at
    `now`; a third read at `now + 1000` with no change keeps `now`.
  - `a piece that was not read is not compared`: read A, then `bytes: null`, then A' differing
    from A in neuron 2 → neuron 2 noted (compared with A, not with zeros or nothing).
  - `forgets moments past FADE_MS and moves past MAX_MOVES_DRAWN`: a change at 0, a read at
    `FADE_MS + 1` → gone; 600 moves → the newest 500 kept.
  - `forgets everything when the key changes`: reads keyed `n1/...`, then `n2/...` → nothing
    compared across them.
- [ ] **Step 2: Run** `npx vitest run src/features/changeGlow` — FAIL.
- [ ] **Step 3: Implement** `noteRead` and the hook (state in a `useRef` for `before`, the
  moments in `useState`; export the hook and the `Read` type from `features/changeGlow/index.ts`).
- [ ] **Step 4: Run** — PASS.
- [ ] **Step 5: Commit** `feat(web): keep the moments neurons and synapses changed`

### Task 5: Painting the glow (`features/spaceView`)

**Files:**
- Create: `web/src/features/spaceView/utils/glow.ts`
- Modify: `web/src/features/spaceView/utils/paint.ts`, `web/src/features/spaceView/components/SpaceCanvas/SpaceCanvas.component.tsx`, `SpaceCanvas.props.d.ts`
- Test: `web/src/features/spaceView/utils/tests/glow.test.ts`

**Interfaces:**
- Consumes: `ChangeMoments`, `FADE_MS` from `@domain/change`; `Drawing`, `DrawingKind` (`utils/drawing.ts`), `stepsFor` (`utils/scene.ts`).
- Produces:
  - `brightness(at: number | undefined, now: number): number` — `1 − (now − at) / FADE_MS`,
    clamped to 0..1; 0 for `undefined`.
  - `pointGlows(drawing: Drawing, sizes: Sizes, slice: Slice, moments: ChangeMoments, now: number): { neuron: number; synapse: number }[]`
    — one per point of the drawing. Neurons kind: the point's own brightness per kind. Cloud
    kind: the mean brightness over the neurons of the point's grid cell (the block of
    `stepsFor(sizes, slice, MAX_NEURONS_DRAWN)` steps from the point's coordinates, clipped to
    the space; sliced dimensions hold only the slice coordinate), computed by walking the
    moments, not the cells.
  - `SpaceCanvas` props gain `moments?: ChangeMoments` and `onNeuronsInView?: (runs: NeuronRange[]) => void`
    (called, at most every 250 ms, with the runs of consecutive indices of a Neurons drawing,
    nearest to the centre of the view first; not called for a cloud).
  - `paintDrawing(context, drawing, missing, outputs, glows)` gains `glows: { neuron: number; synapse: number }[]`
    and paints, under the dots, a disc per glowing point (cyan radius `radius * 3.2`, green
    `radius * 2.2`, alpha `0.55 * brightness` for neurons, `0.35 * share` for a cloud), batched
    in 4 brightness bands per colour; `paintMoves(context, moves, place, now)` draws each move
    as a 1 px `colors.warning` line, alpha `0.8 * brightness`, before the selection's lines.
  - While any moment is younger than `FADE_MS`, the canvas redraws every 66 ms
    (`requestAnimationFrame`, throttled), and stops when none is.

- [ ] **Step 1: Write the failing tests** in `glow.test.ts`:
  - `fades linearly to nothing`: `brightness(1000, 1000)` 1, `(1000, 1000 + FADE_MS / 2)` 0.5,
    `(1000, 1000 + FADE_MS)` 0, `(undefined, …)` 0.
  - `a neuron drawn on its own glows by itself`: a Neurons drawing of neurons 3 and 5 of
    `[8, 8]`, neuron 5 changed at `now` → `[{ neuron: 0, synapse: 0 }, { neuron: 1, synapse: 0 }]`.
  - `a cloud dot glows by the share of its cell that changed`: `sizes [8, 8]`, a cloud of steps
    `[2, 2]` (use `stepsFor` with a limit of 16), the 4 neurons of the cell at (2, 4): two
    changed at `now`, one of them also a synapse source → that point `{ neuron: 0.5, synapse: 0.25 }`, every other point 0.
- [ ] **Step 2: Run** `npx vitest run src/features/spaceView` — FAIL.
- [ ] **Step 3: Implement** `glow.ts`, the painting, the props and the redraw loop.
- [ ] **Step 4: Run** — PASS; `npm run check` and `npm run typecheck` clean.
- [ ] **Step 5: Commit** `feat(web): paint the glow of changes in the 3D view`

### Task 6: Reading and connecting (`pages/Network`, mock data)

**Files:**
- Create: `web/src/pages/Network/useChangeReads.ts`, `web/src/pages/Network/tests/useChangeReads.test.ts`
- Modify: `web/src/pages/Network/useNetworkPage.ts`, `web/src/pages/Network/Network.page.tsx`,
  `web/src/core/api/mockBaseQuery.ts`

**Interfaces:**
- Consumes: Tasks 2–5.
- Produces:
  - `changePieces(network: Network, section: Section, recordBytes: number, inView: NeuronRange[] | null): Piece[]`
    (exported from `useChangeReads.ts` for the test) — every record (`inView` null) while
    `network.nodeCount <= WATCH_ALL_NEURONS`, else the in-view runs (gaps under 8 records merged,
    at most `MAX_WATCH_REQUESTS` pieces, in the order given); only pieces of parts that run
    (others dropped); split by `splitPieces` to at most `MAX_BYTES_PER_REQUEST / recordBytes`
    records.
  - `sectionsToRead(network: Network | undefined, showsSpace: boolean, state: ChangeGlowState): { nodes: boolean; edges: boolean }`
    (exported for the test) — `nodes` when the space is shown, some part runs and a neuron byte
    is on; `edges` likewise with a synapse byte on or `to`.
  - `useChangeReads(network: Network | undefined, showsSpace: boolean, state: ChangeGlowState, inView: NeuronRange[] | null): { nodeReads: Read[]; edgeReads: Read[]; status: string | null }`
    — two `useGetPiecesQuery` calls (`Section.Neurons`, `Section.Synapses`) polling every
    `READ_EVERY_MS`, each skipped unless `sectionsToRead` says to read it. `status`: `'Nothing glows: no part of this network runs.'`, `'Nothing glows: …
    in the file tier …'` (every running part's `tier === 'file'`), `'Too large to watch whole:
    zoom in until neurons are drawn one by one.'` (above the cap with no runs in view), else null.
  - `useNetworkPage` returns `changeGlow` (state), `changeStatus`, `moments`, `onNeuronsInView`
    and the toggle handlers; `Network.page.tsx` shows `ChangeControls` above `ViewControls` and
    passes `moments` and `onNeuronsInView` to `SpaceCanvas`.
  - Mock: in `recordBytes` of a running replica, with `tick` as computed there: info bytes 0–3
    of neurons with `hash(index, 7) % 5 === 0` are `hash(index + tick, i) & 255`; info byte 0
    of synapses with `hash(index, 8) % 7 === 0` is `hash(index + tick, 3) & 255`; the `to` of
    synapses with `hash(index, 9) % 11 === 0` is `hash(index + tick, 99) % nodeCount`.

- [ ] **Step 1: Write the failing tests** in `useChangeReads.test.ts`:
  - `reads every record of a network under the cap, in requests of at most 1 MiB`: one running
    part of 100 000 neurons, `NODE_BYTES` → pieces covering 0..100 000 with counts ≤
    `floor(2**20 / 17)`.
  - `reads only the parts that run`: two parts, the second not running → no piece of it.
  - `reads the neurons in view above the cap`: 300 000 neurons, runs `[{first: 10, end: 20}, {first: 25, end: 30}, {first: 500, end: 510}]` →
    pieces `10..30` (merged) then `500..510`; 100 runs → 64 pieces; `inView` null → none.
  - `reads nothing with every toggle off`: `sectionsToRead` with empty byte lists and `to` off
    → `{ nodes: false, edges: false }`; only `to` on → `{ nodes: false, edges: true }`; the words
    shown (`showsSpace` false) or no part running → both false.
- [ ] **Step 2: Run** `npx vitest run src/pages/Network` — FAIL.
- [ ] **Step 3: Implement** `useChangeReads`, the page wiring, the mock change.
- [ ] **Step 4: Run** `npm test`, `npm run check`, `npm run typecheck` — clean. Then `npm start`
  and look at the Network page of a running mock replica: some neurons glow and fade, moves draw
  and fade, toggles change what glows; zoomed in, neurons glow one by one.
- [ ] **Step 5: Commit** `feat(web): glow the changes of a running network in the 3D view`

### Task 7: Guide and builds

**Files:**
- Modify: `site/src/pages/Guide/sections/Looking.tsx` (a paragraph after the one on the cloud)
- Modify (build output): `docs/`, and `web/build` embedded by `cargo build --release`

- [ ] **Step 1:** Add the paragraph: what glows in which colour, that it compares reads about a
  second apart (not ticks), the 3 s fade, the byte toggles and their numbering, the 250 000
  neuron cap and the `file` tier.
- [ ] **Step 2: Run** in `site/`: `npm run check`, `npm run typecheck`, `npm test`,
  `npm run build` — clean; in `web/`: `npm run build`; in `rust/`: `cargo build --release`.
- [ ] **Step 3: Commit** `docs(site): describe the change glow` with `docs/`.
