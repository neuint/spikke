# Change glow in the 3D view: design

## Why

To watch a network change while a run goes on: where neurons and synapses change, and how the
changes spread or settle. The 3D view ("In its space" on the Network page) shows where neurons
are; this adds when and where they change.

## What the user gets

- Above the 3D view, a strip of toggles: **Neuron info** bytes 0–15 and **Synapse info** bytes
  0–4, each with All and None, and a **to** toggle. Any number of bytes may be on.
- A change lights up and **fades over a few seconds**: a place that keeps changing stays
  bright, a single change dies out.
  - A neuron whose node record changed in a selected neuron-info byte glows **green**.
  - A neuron one of whose synapses changed in a selected synapse-info byte glows **cyan** (a
    synapse is stored with its source, so its change shows there).
  - A synapse whose `to` changed (with **to** on) draws a **yellow line** from its source to its
    new target, fading the same way.
- Zoomed out, in the cloud, each cloud dot glows by the share of the neurons it stands for that
  changed (green and cyan alike), so a spreading change shows before zooming in. Zoomed in, each
  neuron glows by itself.
- The glow works only while a run is going and serves its records (any tier but `file`). Over
  a network nobody runs, or one in the `file` tier, the strip says why nothing glows.

## Goals, non-goals, anti-goals

- Goal: see change at a glance on networks up to about 250 000 neurons, live, from any angle and
  zoom, for one process or for replicas.
- Non-goal: every tick's changes. The page compares reads about a second apart; many ticks run
  between two.
- Non-goal: any change to the binary (run, replica server, monitor). Approach A below.
- Anti-goal: a view that flickers, or that turns into a solid block of colour when most neurons
  change (the built-in model changes every neuron's bytes 0–3 every tick): glows must stay
  readable then, see "Drawing".
- Anti-goal: slowing the view down. Turning and zooming must stay smooth with glows on.

## Approaches (picked: A)

- **A. Compare in the page.** Read the node and synapse sections about once a second through the
  existing `bytes` requests, compare with the read before, turn the differences into glows. No
  change to the binary; works for every running process and replica. Costs the transfer of
  every record each read (3.5 MB for 64 × 64 × 16, about 14 MB at the cap), in requests of at
  most 1 MiB.
- B. Compare in the run: a new `changes` request answered from the run's own previous copy.
  Small answers, scales to any size, but new code in the run, the replica server, the monitor
  and the mock, and memory and work in the run while watched. Later, if networks well past the
  cap need the glow.
- Dropped: the per-tick change list the GPU makes (`changed`, `EdgeChanges`): would make a tick
  depend on being watched, which the run must never do.

The user picked A.

## How it works

### Reading

- Sections `nodes` (17-byte records) and `edges` (`edgeBytes(D)` each, `edgesPerNode` per
  neuron), read with the network's pieces (`piecesOf`, one per part, from the machine that holds
  it; what nobody holds is skipped), split so no request passes `MAX_BYTES_PER_REQUEST`
  (1 MiB, `rust/src/engine/live/range.rs`).
- Every `READ_EVERY_MS` (1000) while: a part of the network runs, the "In its space" mode is
  shown, and at least one toggle is on. A read starts only when the one before has finished.
- **Up to `WATCH_ALL_NEURONS` (250 000) neurons:** every record, both sections. **Above:** only
  the neurons drawn one by one (zoomed in, at most 4096): the canvas tells the page which
  neurons are in view, as runs of consecutive indices; runs closer than a few records are
  merged, and a read is at most `MAX_WATCH_REQUESTS` (64) requests, the nearest to the centre
  of the view first. Above the cap the cloud has no glow.
- A read that failed, or a part that didn't answer (409 "inside a tick" or "file tier"), is not
  compared: its neurons keep the glow they had, and the next read compares with the last good
  one of that part. A change of network or of the section size forgets everything read.

### Comparing

Pure functions over two reads of the same records (byte arrays from record `first` on):

- Node records: neuron `n` changed when any selected byte of its info (record bytes 1–16; byte 0
  is the version, which no tick writes) differs.
- Edge records: the source neuron of edge `e` (`e / edgesPerNode`) changed when any selected info
  byte (the last 5 bytes of the record) differs; its `to` changed when the position bytes
  (bytes 1 to `2·D`) differ, giving the new target's index (only when inside the space).
- The toggles filter what a comparison counts; turning a byte on or off doesn't re-read.

### Glow

- Each change is a moment: the last time neuron `n` changed (neuron kind), the last time it had
  a synapse change (synapse kind), and the moves as `{ source, target, at }`.
- Brightness of a glow `= 1 − age / FADE_MS` (`FADE_MS` 3000), so it fades linearly to nothing.
  A neuron that changes in every read is at full brightness the whole time.
- Moves kept: the newest `MAX_MOVES_DRAWN` (500) still fading; older ones are dropped, so a
  model whose synapses all move (`drift.wesl`) still draws.
- The canvas redraws about 15 times a second while anything glows and stops when nothing does.

### Drawing (`spaceView`)

- `SpaceCanvas` takes the glows as props (the feature can't import another feature: the page
  passes them): for each neuron index the brightness of each kind, and the moves.
- Neurons mode: a glowing neuron gets a soft disc around its dot, green or cyan, alpha by
  brightness, under the dots (a neuron with both kinds shows both, cyan outside green). Drawn as
  batched paths by brightness band (a few bands, not one path per neuron), like the dots.
- Cloud mode: a cloud dot's glow is the mean brightness of the neurons of its grid cell (the
  cell of the steps `stepsFor` gives, from the dot's coordinates), per kind, drawn as its haze in
  the glow colour with the alpha scaled by that share.
- Moves: a yellow line from source to target, 1 px, alpha by brightness, under the selected
  neuron's lines (which stay as they are: solid, 1.6 px, with circles).
- Dense change (the built-in model): with every neuron glowing, the glow alpha is low enough
  that the dots and the selection stay readable (the cloud's own alpha is 0.07).

### Where the code goes (web)

- `features/changeGlow/`: the toggles' slice (`changeGlowSlice`: neuron bytes, synapse bytes,
  `to`), the reading and comparing hook (`useChangeGlow`: reads, compares, keeps the moments,
  gives brightness), pure utils for comparing, splitting requests and brightness, the
  `ChangeControls` component, constants. Its tests in `tests/` folders.
- `features/spaceView/`: the glow props of `SpaceCanvas`, painting glows and moves in
  `utils/paint.ts`, the cell glow of the cloud in `utils/drawing.ts` (or a file of its own), and
  a callback for the neurons in view when above the cap.
- `pages/Network/`: connects them; the strip shows in "In its space" only.
- `core/api/mockBaseQuery.ts`: the node and edge bytes of a running replica change with time in
  the mock (some neurons' info, some synapses' info and `to`), so `npm start` shows the glow.
- The guide's page section (`site/src/pages/Guide/sections/Looking.tsx`) gets a paragraph.

## Calls made while writing (the user can overrule any)

- Glow colours as agreed (green, cyan, yellow) though the page already uses green for firing
  neurons and yellow for the selection: the glow is a soft disc around a dot (firing is a larger
  solid dot) and moves are thin fading lines (the selection's are solid and thicker).
- Default toggles: everything on.
- `FADE_MS` 3000, `READ_EVERY_MS` 1000, `WATCH_ALL_NEURONS` 250 000, `MAX_MOVES_DRAWN` 500,
  `MAX_WATCH_REQUESTS` 64.
- Byte numbers in the toggles are info bytes (0 is the first byte after the version), the same
  numbering a model uses (`getNeuronU8(info, 0u)`).

## Left to the builder

The batching bands, the exact glow radius, how the in-view runs are merged and ordered, and the
toggles' layout within the design system's components (`@ds`).
