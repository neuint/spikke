# spikke

Creates networks of neurons (node/edge graphs) larger than GPU memory and RAM and runs ticks of
your neuron model over them: in Rust on [WebGPU](https://www.w3.org/TR/webgpu/) through the
[`wgpu`](https://crates.io/crates/wgpu) crate (Metal on macOS, Vulkan elsewhere), with a compute
shader written in WESL. A network can be split into shards that run in one process or in
processes of their own on several machines, where replicas of a shard vote on every tick.
macOS and Linux only.

This file says how to build, run and test. **How everything works, down to the bytes, is in
[the guide](https://neuint.github.io/spikke/guide.html)** (its source is `../site/`); each line
of the table below links to the section that has the details.

## Build and run

```bash
cargo build --release
cargo run --release -- info                        # list the GPUs that can be used
cargo run --release -- 64x64x16 3 g.bin            # new graph: a 64 × 64 × 16 space, 3 edges per node
cargo run --release -- g.bin --ticks 100           # run 100 ticks of it, in place
cargo run --release -- digest g.bin                # the tick and a SHA-256 of its state
cargo run --release -- monitor g.bin               # look at it in a browser (needs ../web/build)
cargo run --release -- --help                      # every command and option
```

The page of `spikke monitor` is embedded when the binary is built:
`(cd ../web && npm install && npm run build)`, then `cargo build --release`.

## Commands

```
spikke SPACE EDGES [OUT] [--model FILE] [--setup FILE]… [--shard K/N] [--network ID]
                         [--ram-budget SIZE] [--gpu-budget SIZE] [--adapter NAME]
spikke PATH… [--ticks NUMBER] [--model FILE] [--ram-budget SIZE] [--gpu-budget SIZE]
             [--adapter NAME] [--allow-low-disk]
             [--input FILE] [--record FILE] [--record-outputs FILE]
             [--record-nodes FIRST..END]
spikke PATH --manifest FILE --identity FILE [--listen ADDRESS] [--ticks NUMBER] [--model FILE]
            [--ram-budget SIZE] [--gpu-budget SIZE] [--adapter NAME] [--allow-low-disk]
            [--input FILE] [--record FILE] [--record-outputs FILE]
            [--record-nodes FIRST..END]
spikke sync PATH --manifest FILE --identity FILE
spikke digest PATH…
spikke info
spikke key new FILE | spikke key show FILE
spikke monitor [PATH…] [--port NUMBER] [--dev-origin URL]
               [--identity FILE [--listen ADDRESS] [--peers FILE] [--name NAME]]
```

| To | Run | Details in the guide |
|---|---|---|
| Create a network | `spikke 64x64x16 3 g.bin` | [The space](https://neuint.github.io/spikke/guide.html#space), [Records](https://neuint.github.io/spikke/guide.html#records), [The file](https://neuint.github.io/spikke/guide.html#file) |
| Run ticks of it, in place | `spikke g.bin --ticks 100` | [A tick](https://neuint.github.io/spikke/guide.html#tick), [Planning: tiers and chunks](https://neuint.github.io/spikke/guide.html#plan), [The four run flows](https://neuint.github.io/spikke/guide.html#flow) |
| Know what happens to your file, and on Ctrl-C | | [Safety and Ctrl-C](https://neuint.github.io/spikke/guide.html#safety), [Every refusal](https://neuint.github.io/spikke/guide.html#errors) |
| Use your own neurons and synapses | `--model my.wesl` | [Writing a model](https://neuint.github.io/spikke/guide.html#model) |
| Have several kinds of neuron and synapse, or change the new records | `--setup kinds.wesl` | [Versions and set-up files](https://neuint.github.io/spikke/guide.html#setup) |
| Feed signals in, record the neurons | `--input in.txt --record out.rec` | [Signals in, records out](https://neuint.github.io/spikke/guide.html#feeds) |
| Split a network into parts | `--shard 0/2`, `--network ID` | [Shards and networks](https://neuint.github.io/spikke/guide.html#shards) |
| Run the parts in one process | `spikke p0.bin p1.bin --ticks 100` | [Shards run together](https://neuint.github.io/spikke/guide.html#together) |
| Run the parts in processes or on machines of their own, with copies that check each other | `spikke p0.bin --manifest run.manifest --identity 0a.key`, `spikke sync …` | [Replicas, votes and quorum](https://neuint.github.io/spikke/guide.html#replicas) |
| Check that two runs agree | `spikke digest PATH…` | [A tick](https://neuint.github.io/spikke/guide.html#tick) |
| Look at files and running replicas in a browser | `spikke monitor PATH…` | [The monitor](https://neuint.github.io/spikke/guide.html#monitor), [The web page](https://neuint.github.io/spikke/guide.html#page) |
| See the files of other machines too | `spikke key new`, `--identity`, `--listen`, `--peers` | [The encrypted link](https://neuint.github.io/spikke/guide.html#link), [One network from many machines](https://neuint.github.io/spikke/guide.html#stitch) |
| Understand the GPU side | | [The host side](https://neuint.github.io/spikke/guide.html#host), [Bytes in words](https://neuint.github.io/spikke/guide.html#words), [Dispatch](https://neuint.github.io/spikke/guide.html#dispatch), [The shader](https://neuint.github.io/spikke/guide.html#shader) |
| Look up an option, an error or a word | | [Every command and option](https://neuint.github.io/spikke/guide.html#cli), [Every refusal](https://neuint.github.io/spikke/guide.html#errors), [Words used](https://neuint.github.io/spikke/guide.html#glossary) |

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

`tests/cli.rs` runs the binary end to end; `src/shader_tests.rs` runs the shader's helpers on the
GPU and compares them with the host. The environment variables that the tests use to force a
case (`SPIKKE_TEST_…`) are listed in `../CLAUDE.md` and in the guide's command reference; never
set them in a real run.

## Where the code is

`src/` is the binary and `shaders/` the compute shader (`.wesl` files, compiled with the model
when a run starts and again by `build.rs`, so a mistake stops the build). `../CLAUDE.md` says
what every file holds and the rules the code keeps;
[Where the code is](https://neuint.github.io/spikke/guide.html#modules) in the guide maps the
files to the levels it explains.

## License

Licensed under either of [Apache License, Version 2.0](LICENSE-APACHE) or
[MIT license](LICENSE-MIT), at your option.

Unless you explicitly state otherwise, any contribution intentionally submitted for inclusion in
this project, as defined in the Apache-2.0 license, shall be dual licensed as above, without any
additional terms or conditions.
