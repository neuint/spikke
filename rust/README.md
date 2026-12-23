# spikke

Creates node/edge graphs larger than GPU memory and RAM and runs ticks of your node model
over them: in Rust on [WebGPU](https://www.w3.org/TR/webgpu/) through the
[`wgpu`](https://crates.io/crates/wgpu) crate (Metal on macOS, Vulkan elsewhere), with a compute
shader written in WESL. A network can be split into shards of any sizes that run in one process
or in processes of their own on several machines, where replicas of a shard vote on every tick;
one YAML file, the network file, describes such a network and its run for every machine.
macOS and Linux only.

This file says how to build, run and test. **How everything works, down to the bytes, is in
[the guide](https://neuint.github.io/spikke/)** (its source is `../site/`); each line
of the table below links to the section that has the details. For a first run, the guide's
[quick start](https://neuint.github.io/spikke/#quick) has a small model and the commands that
create and run a network with it in one process.

## Build and run

```bash
cargo build --release
cargo run --release -- info                        # list the GPUs that can be used
cargo run --release -- 64x64x16 3 g.bin            # new graph: a 64 × 64 × 16 space, 3 edges per node
cargo run --release -- g.bin --ticks 100           # run 100 ticks of it, in place
cargo run --release -- digest g.bin                # the tick and a SHA-256 of its state
cargo run --release -- create net.yaml --shard 1   # the shard file of a network that net.yaml describes
cargo run --release -- run net.yaml --shard 1 --ticks 100   # this machine's replica of its run
cargo run --release -- run live.yaml --ticks 1000000  # a network file without replicas: every shard here, with its WebSocket
cargo run --release -- monitor g.bin               # look at it in a browser (needs ../web/build)
cargo run --release -- --help                      # every command and option
```

The page of `spikke monitor` is embedded when the binary is built:
`(cd ../web && npm install && npm run build)`, then `cargo build --release`.

## Commands

```
spikke SPACE EDGES [OUT] [--model FILE] [--setup FILE]… [--shard K/N] [--network ID]
                         [--ram-budget SIZE] [--gpu-budget SIZE] [--adapter NAME]
spikke create NETWORK [OUT] [--shard K] [--replica NAME]
                            [--ram-budget SIZE] [--gpu-budget SIZE] [--adapter NAME]
spikke PATH… [--ticks NUMBER] [--delay MILLISECONDS] [--model FILE]
             [--ram-budget SIZE] [--gpu-budget SIZE] [--adapter NAME] [--allow-low-disk]
             [--input FILE] [--record FILE] [--record-outputs FILE]
             [--record-nodes FIRST..END]
spikke run NETWORK [FILE] [--shard K] [--replica NAME] [--identity FILE]
                          [--listen ADDRESS] [--ticks NUMBER] [--delay MILLISECONDS]
                          [--ram-budget SIZE] [--gpu-budget SIZE] [--adapter NAME]
                          [--allow-low-disk] [--input FILE] [--record FILE]
                          [--record-outputs FILE] [--record-nodes FIRST..END]
spikke sync NETWORK [FILE] [--shard K] [--replica NAME] [--identity FILE]
spikke digest PATH…
spikke info
spikke key new FILE | spikke key show FILE
spikke monitor [PATH…] [--port NUMBER] [--dev-origin URL]
               [--identity FILE [--listen ADDRESS] [--peers FILE] [--name NAME]]
```

| To | Run | Details in the guide |
|---|---|---|
| Create a network | `spikke 64x64x16 3 g.bin` | [The space](https://neuint.github.io/spikke/#space), [Records](https://neuint.github.io/spikke/#records), [The file](https://neuint.github.io/spikke/#file) |
| Run ticks of it, in place | `spikke g.bin --ticks 100` | [A tick](https://neuint.github.io/spikke/#tick), [Planning: tiers and chunks](https://neuint.github.io/spikke/#plan), [The four run flows](https://neuint.github.io/spikke/#flow) |
| Know what happens to your file, and on Ctrl-C | | [Safety and Ctrl-C](https://neuint.github.io/spikke/#safety), [Every refusal](https://neuint.github.io/spikke/#errors) |
| Use your own nodes and edges | `--model my.wesl` | [Writing a model](https://neuint.github.io/spikke/#model), [A model, step by step](https://neuint.github.io/spikke/#example) |
| Have several kinds of node and edge, or change the new records | `--setup kinds.wesl` | [Versions and set-up files](https://neuint.github.io/spikke/#setup) |
| Feed signals in, record the nodes | `--input in.txt --record out.rec` | [Signals in, records out](https://neuint.github.io/spikke/#feeds) |
| Split a network into equal parts | `--shard 0/2`, `--network ID` | [Shards and networks](https://neuint.github.io/spikke/#shards) |
| Describe a whole network in one file: shards of any sizes, the model, the replicas and their machines | `net.yaml`, `spikke create net.yaml` | [The network file](https://neuint.github.io/spikke/#netfile) |
| Run the parts in one process | `spikke p0.bin p1.bin --ticks 100` | [Shards run together](https://neuint.github.io/spikke/#together) |
| Send signals into a running network and get its outputs as they come, over a WebSocket | `inputs`, `outputs`, `socket` in `net.yaml`, `spikke run net.yaml` | [Live signals over a WebSocket](https://neuint.github.io/spikke/#socket) |
| Slow a run down, to watch it or to give a client time to answer every tick | `--delay 250`, `delay` in `net.yaml` | [A delay before every tick](https://neuint.github.io/spikke/#delay) |
| Run the parts in processes or on machines of their own, with copies that check each other | `spikke run net.yaml --shard 0`, `spikke sync net.yaml --shard 0` | [Replicas, votes and quorum](https://neuint.github.io/spikke/#replicas) |
| Hear when a shard is too large or too small for its machine | a warning of `spikke run`, with the sizes that would even the ticks | [A run that diagnoses itself](https://neuint.github.io/spikke/#balance) |
| Check that two runs agree | `spikke digest PATH…` | [A tick](https://neuint.github.io/spikke/#tick) |
| Look at files and running replicas in a browser | `spikke monitor PATH…` | [The monitor](https://neuint.github.io/spikke/#monitor), [The web page](https://neuint.github.io/spikke/#page) |
| See the files of other machines too | `spikke key new`, `--identity`, `--listen`, `--peers` | [The encrypted link](https://neuint.github.io/spikke/#link), [One network from many machines](https://neuint.github.io/spikke/#stitch) |
| Understand the GPU side | | [The host side](https://neuint.github.io/spikke/#host), [Bytes in words](https://neuint.github.io/spikke/#words), [Dispatch](https://neuint.github.io/spikke/#dispatch), [The shader](https://neuint.github.io/spikke/#shader) |
| Look up an option, an error or a word | | [Every command and option](https://neuint.github.io/spikke/#cli), [Every refusal](https://neuint.github.io/spikke/#errors), [Words used](https://neuint.github.io/spikke/#glossary) |

Three things to know before the first run:

- **`spikke PATH` overwrites your file in place.** It prints a warning first, and marks the
  file so that an interrupted write is refused later instead of misread.
- **Ctrl-C while ticks run ends the run at the end of the tick** and writes what was reached; a
  second Ctrl-C quits at once.
- **A file runs only with the model that created it**, and a model must use integers, so that
  every machine computes the same bytes.

## Tests and checks

```bash
cargo test --release                                   # needs a GPU adapter
cargo fmt
cargo clippy --release --all-targets -- -D warnings
```

`tests/cli.rs` runs the binary end to end; `src/engine/shader_tests/` runs the shader's helpers
on the GPU and compares them with the host; `tests/structure.rs` reads `src/` as text and holds
its layers. The environment variables that the tests use to force a case (`SPIKKE_TEST_…`) are
listed in `../CLAUDE.md` and in the guide's command reference; never set them in a real run.

## Where the code is

`src/` is the binary and `shaders/` the compute shader (`.wesl` files, compiled with the model
when a run starts and again by `build.rs`, so a mistake stops the build): `shaders/model.wesl`
the built-in model, `shaders/core/` the rest. `src/` is five layers,
a folder each, and a layer uses only itself and the layers after it:

| Folder      | Holds                                                                        |
| ----------- | ---------------------------------------------------------------------------- |
| `app/`      | The command line: arguments into a command, and the call of that command.    |
| `commands/` | What the binary does, a module a command: create, ticks, replica, monitor, … |
| `engine/`   | Running a graph on this machine: its file, the plan, a chunk on the GPU.     |
| `domain/`   | The rules as pure code: the format, the plan, votes, the network file, …     |
| `platform/` | The machine: GPU device, the encrypted link, keys, Ctrl-C, RAM and disk.     |

A folder's `mod.rs` is its contents page (what the folder is for, and each of its files with what
it is for), so start there; no file is longer than 300 lines. `../CLAUDE.md` says what every
folder holds and the rules the code keeps;
[Where the code is](https://neuint.github.io/spikke/#modules) in the guide maps the
files to the levels it explains.

## License

Licensed under either of [Apache License, Version 2.0](LICENSE-APACHE) or
[MIT license](LICENSE-MIT), at your option.

Unless you explicitly state otherwise, any contribution intentionally submitted for inclusion in
this project, as defined in the Apache-2.0 license, shall be dual licensed as above, without any
additional terms or conditions.
