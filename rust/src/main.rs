//! Creates and processes node/edge graphs larger than GPU memory and RAM, streaming chunks of
//! consecutive nodes through a WebGPU (wgpu) compute shader and storing them in one graph file.
//!
//!   cargo run --release -- info                # list adapters
//!   cargo run --release -- SPACE EDGES [OUT]   # new graph, e.g. 64x64x16 3; EDGES per node
//!   cargo run --release -- monitor PATH…       # web page over graph files
//!   cargo run --release -- --help              # all options

mod chunk_processor;
mod cli;
mod digest;
mod events;
mod format;
mod gpu;
mod graph_file;
mod identity;
mod inputs;
mod interrupt;
mod link;
mod live;
mod manifest;
mod model;
mod monitor;
mod monitor_server;
mod plan;
mod progress;
mod recorder;
mod replica;
mod run;
#[cfg(test)]
mod shader_tests;
mod system;
mod traffic;
mod vote;
mod watch;
mod web_assets;

use std::process::ExitCode;

fn main() -> ExitCode {
    let args: Vec<String> = std::env::args().skip(1).collect();
    match cli::parse(&args).and_then(run::run) {
        Ok(()) => ExitCode::SUCCESS,
        Err(err) => {
            eprintln!("error: {err}");
            ExitCode::FAILURE
        }
    }
}
