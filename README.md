# spikke

Creates networks of neurons (node/edge graphs) larger than GPU memory and RAM and runs ticks of
your neuron model over them on WebGPU, in one process or spread over several machines whose
replicas vote on every tick.

**Documentation: <https://neuint.github.io/spikke/>.** The
[guide](https://neuint.github.io/spikke/guide.html) explains everything that is built, from the
command line down to the bytes; the architecture pages are the designs it was built from.

| Folder | What it is |
|---|---|
| [`rust/`](rust/) | The `spikke` binary: graph files, chunk streaming, the compute shaders, replicas, the monitor's server. [rust/README.md](rust/README.md) says how to build, run and test it. |
| [`web/`](web/) | The web page of `spikke monitor`: replicas and traffic, the network in its space, any record as bytes. See [web/README.md](web/README.md). |
| [`site/`](site/) | The source of the documentation site (React, on the [`@neuint/system-ui`](https://github.com/neuint/system-ui) components): the front page, the interactive guide and the architecture pages. `npm run build` there writes it into `docs/`. |
| [`docs/`](docs/) | The documentation site as published at <https://neuint.github.io/spikke/>: the build of `site/` ([`guide.html`](docs/guide.html) is the interactive guide: how everything that is built works, from the space down to the shader). |
| [`docs/architecture/`](docs/architecture/) | The design proposals, built from `site/` too. Each says at its top what was built of it and where the code went another way. |

```bash
cd rust && cargo run --release -- 64x64x16 3 g.bin   # create a graph
cd web && npm install && npm start                    # the page, on example data
cd web && npm run build && cd ../rust && cargo run --release -- monitor g.bin   # the page, on g.bin
```
