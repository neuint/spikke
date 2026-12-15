//! Creates and processes node/edge graphs larger than GPU memory and RAM, streaming chunks of
//! consecutive nodes through a WebGPU (wgpu) compute shader and storing them in one graph file.
//!
//!   cargo run --release -- info                # list adapters
//!   cargo run --release -- SPACE EDGES [OUT]   # new graph, e.g. 64x64x16 3; EDGES per node
//!   cargo run --release -- monitor PATH…       # web page over graph files
//!   cargo run --release -- --help              # all options

mod app;
mod commands;
mod domain;
mod engine;
mod platform;

use std::process::ExitCode;

use crate::app::cli;
use crate::app::dispatch;

fn main() -> ExitCode {
    let args: Vec<String> = std::env::args().skip(1).collect();
    match cli::parse(&args).and_then(dispatch::run) {
        Ok(()) => ExitCode::SUCCESS,
        Err(err) => {
            eprintln!("error: {err}");
            ExitCode::FAILURE
        }
    }
}
