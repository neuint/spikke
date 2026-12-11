# spikke web

The page that `spikke monitor` serves: the machines the monitor reaches, the networks their
files make up, the replicas with their traffic (the last 30 seconds, and by the minute for a
day) and what happened in their runs as it happens, a whole network drawn in its space (4 and more
dimensions projected into 3) or listed as the 32-bit words the GPU holds it in, with the bytes
that change marked, whichever machines hold its shards, and any range of neurons,
synapses, inboxes and outputs as bytes. Design: `../docs/architecture/web-monitor-proposal.html`.

The production build is embedded in the `spikke` binary and served by `spikke monitor PATH…`.
What the monitor answers, how a running replica is shown and how the page puts the shards of a
network together is in [the guide](https://neuint.github.io/spikke/guide.html#monitor); this
file is about working on the page.

```bash
npm install
npm start            # dev server on generated example data
npm run build        # production build into build/; then rebuild spikke to embed it
npm test
npm run check        # lint and format check
npm run typecheck
```

`PUBLIC_MONITOR_URL` picks where the answers come from:

| Value                   | Answers from                    | Used by                                     |
| ----------------------- | ------------------------------- | ------------------------------------------- |
| empty                   | the server that served the page | the production build                        |
| `mock`                  | generated example data          | `npm start` (`.env.development`), the tests |
| `http://127.0.0.1:7700` | that monitor                    | development against real files              |

To develop against real files:

```bash
(cd ../rust && cargo run --release -- monitor g.bin --port 7700 --dev-origin http://localhost:3000)
echo 'PUBLIC_MONITOR_URL=http://127.0.0.1:7700' > .env.development.local
npm start            # then open http://localhost:3000/?token=<the token the monitor printed>
```

## Structure

```
src/
  app/            entry point, providers, routing
  pages/          Machine, Network, Bytes: one folder per route
  features/       listMachines, listReplicas, traffic, events, readBytes, byteInspector, spaceView,
                  wordView
  domain/         space (positions, projection), record (layout, decoding), replica, network,
                  traffic, event
  designSystem/   @neuint/system-ui re-exported as @ds, plus the tokens the app's own layout uses
  shared/         formatting helpers
  core/           store, the monitor API and its example-data stand-in, routes, page layout
  testing/        renderWithProviders
```

The components (Button, Card, Table, Tabs, Badge, Input, Slider, Text, Spinner) come from
[`@neuint/system-ui`](https://github.com/neuint/system-ui). Import them from `@ds`, not from the
package, so the library is named in one place. It has one dark theme, and so has the app;
`designSystem/tokens/colors.ts` repeats its palette for the hex view, the charts and the canvas.

Pages compose features; features use domain logic and the design system; domain is pure
TypeScript with no React. `domain/record/constants` repeats the record layout of
`../rust/src/format.rs` and must be changed together with it.

## What is not there yet

- The network screen draws at most 4 096 neurons as points on a 2D canvas. Cells for large
  spaces and WebGPU drawing are in the proposal, not in the code.
- Traffic per message type, signal batches and the side-by-side compare of two replicas.
- Live updates use polling once a second; the proposal's event stream replaces it.
- The header of a file as bytes, and the view of a file whose status says "being written".
