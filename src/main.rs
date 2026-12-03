//! OpenCL parallel-computation samples.
//!
//!   cargo run --release -- info          # list platforms and devices
//!   cargo run --release -- all           # run every sample
//!   cargo run --release -- matmul saxpy  # run selected samples

mod gpu;
mod samples;

use std::process::ExitCode;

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
    if args.is_empty() || args.iter().any(|a| a == "-h" || a == "--help") {
        print_usage();
        return Ok(());
    }
    if args.iter().any(|a| a == "info") {
        return gpu::print_platforms();
    }

    let selected: Vec<&samples::Sample> = if args.iter().any(|a| a == "all") {
        samples::ALL.iter().collect()
    } else {
        args.iter()
            .map(|name| {
                samples::ALL
                    .iter()
                    .find(|s| s.name == name)
                    .ok_or_else(|| format!("unknown sample '{name}' (try --help)"))
            })
            .collect::<Result<_, _>>()?
    };

    let gpu = Gpu::try_new()?;
    println!("Using {}\n", gpu.describe()?);

    let mut failed = 0;
    for sample in selected {
        println!("[{}] {}", sample.name, sample.about);
        if let Err(err) = (sample.run)(&gpu) {
            println!("  FAILED: {err}");
            failed += 1;
        }
    }
    if failed > 0 {
        return Err(format!("{failed} sample(s) failed").into());
    }
    Ok(())
}

fn print_usage() {
    println!("usage: spikke <info | all | SAMPLE...>\n\nsamples:");
    for s in samples::ALL {
        println!("  {:<12} {}", s.name, s.about);
    }
}
