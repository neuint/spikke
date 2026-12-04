//! WebGPU (wgpu) compute job.
//!
//!   cargo run --release -- info          # list adapters
//!   cargo run --release -- NODES EDGES   # EDGES = edges per node

#[allow(dead_code)] // wired up in Task 6
mod chunk_processor;
#[allow(dead_code)] // wired up in Task 6
mod cli;
mod compute;
#[allow(dead_code)] // wired up in Task 6
mod format;
mod gpu;
#[allow(dead_code)] // wired up in Task 6
mod graph_file;
#[allow(dead_code)] // wired up in Task 6
mod plan;

use std::process::ExitCode;

use compute::Args;
use gpu::Gpu;

fn main() -> ExitCode {
    let args: Vec<String> = std::env::args().skip(1).collect();
    match run(&args) {
        Ok(()) => ExitCode::SUCCESS,
        Err(err) => {
            eprintln!("error: {err}");
            ExitCode::FAILURE
        }
    }
}

fn run(args: &[String]) -> gpu::Result<()> {
    match args {
        [] => print_usage(),
        [flag] if flag == "-h" || flag == "--help" => print_usage(),
        [command] if command == "info" => return gpu::print_adapters(),
        [nodes, edges] => {
            let args = Args {
                nodes: parse_positive("NODES", nodes)?,
                edges_per_node: parse_positive("EDGES", edges)?,
            };
            let gpu = Gpu::try_new()?;
            println!("Using {}", gpu.describe());
            compute::run(&gpu, args)?;
        }
        _ => return Err("expected two arguments, NODES and EDGES (try --help)".into()),
    }
    Ok(())
}

fn parse_positive(name: &str, value: &str) -> gpu::Result<u32> {
    match value.parse::<u32>() {
        Ok(parsed) if parsed > 0 => Ok(parsed),
        _ => Err(format!(
            "{name} must be a whole number from 1 to {}, got '{value}'",
            u32::MAX
        )
        .into()),
    }
}

fn print_usage() {
    println!(
        "usage: spikke NODES EDGES\n       spikke info\n\n\
         NODES  number of nodes; one shader invocation per node\n\
         EDGES  edges per node\n\n\
         Allocates 12 bytes per node and 14 bytes per edge (12*NODES and\n\
         14*NODES*EDGES bytes), then runs NODES invocations."
    );
}
