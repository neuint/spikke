# spikke

Creates and processes node/edge graphs larger than GPU memory and RAM on WebGPU, and (planned)
runs them as networks of neurons spread over several machines.

| Folder | What it is |
|---|---|
| [`rust/`](rust/) | The `spikke` binary: graph files, chunk streaming, the compute shaders. See [rust/README.md](rust/README.md). |
| [`web/`](web/) | The web page of `spikke monitor`: replicas and traffic, the network in its space, any record as bytes. See [web/README.md](web/README.md). |
| [`docs/`](docs/) | The documentation site, published at <https://neuint.github.io/spikke/>. [`guide.html`](docs/guide.html) is the interactive guide: how everything that is built works, from the space down to the shader. |
| [`docs/architecture/`](docs/architecture/) | The proposals. Start with `architecture-overview.html`. |

```bash
cd rust && cargo run --release -- 64x64x16 3 g.bin   # create a graph
cd web && npm install && npm start                    # the page, on example data
cd web && npm run build && cd ../rust && cargo run --release -- monitor g.bin   # the page, on g.bin
```
