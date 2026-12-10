# spikke web

The page that `spikke monitor` will serve: the replicas on this machine and their traffic, the
network drawn in its space (4 and 5 dimensions projected into 3), and any range of neurons,
synapses, inboxes and outputs as bytes. Design: `../docs/architecture/web-monitor-proposal.html`.

**The monitor does not exist yet.** Without `PUBLIC_MONITOR_URL` the page answers its own requests
from generated example data, so every screen can be used and developed now. The requests have the
paths the monitor will serve; pointing the page at a real monitor is one environment variable.

```bash
npm install
npm start            # dev server on example data
npm run build        # production build into build/
npm test
npm run check        # lint and format check
npm run typecheck
cp .env.template .env   # then set PUBLIC_MONITOR_URL to use a real monitor
```

## Structure

```
src/
  app/            entry point, providers, routing
  pages/          Machine, Network, Bytes: one folder per route
  features/       listReplicas, traffic, readBytes, byteInspector, spaceView
  domain/         space (positions, projection), record (layout, decoding), replica, traffic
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
