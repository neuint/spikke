# spikke

Creates and processes node/edge graphs larger than GPU memory and RAM on WebGPU, and (planned)
runs them as networks of neurons spread over several machines.

| Folder | What it is |
|---|---|
| [`rust/`](rust/) | The `spikke` binary: graph files, chunk streaming, the compute shaders. See [rust/README.md](rust/README.md). |
| [`web/`](web/) | The monitor's web page: replicas and traffic, the network in its space, any record as bytes. See [web/README.md](web/README.md). |
| [`docs/architecture/`](docs/architecture/) | The proposals. Start with `architecture-overview.html`. |

```bash
cd rust && cargo run --release -- 64x64x16 3 g.bin   # create a graph
cd web && npm install && npm start                    # the page, on example data
```
