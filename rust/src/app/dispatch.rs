//! Runs a parsed [`Command`]: one call into `commands` for each.

use crate::app::cli::Command;
use crate::app::usage;
use crate::commands::create;
use crate::commands::digest;
use crate::commands::key;
use crate::commands::monitor;
use crate::commands::replica;
use crate::commands::ticks;
use crate::engine::network_file;
use crate::platform::error;
use crate::platform::gpu;
use crate::platform::system;

/// Executes `command`.
pub fn run(command: Command) -> error::Result<()> {
    match command {
        Command::Help => {
            usage::print_usage();
            Ok(())
        }
        Command::Info => gpu::print_adapters(),
        Command::New {
            mut shape,
            network,
            out,
            options,
        } => {
            shape.network = match network {
                Some(network) => network,
                None => system::random_u64()?,
            };
            create::create(shape, &out, &options)
        }
        Command::Create {
            network,
            out,
            selection,
            options,
        } => create::create_from(&network, out.as_deref(), &selection, &options),
        Command::Process {
            paths,
            ticks,
            options,
        } => match paths.as_slice() {
            [path] => ticks::run_ticks(path, ticks, &options),
            _ => ticks::run_shards(&paths, ticks, &options),
        },
        Command::Monitor {
            paths,
            port,
            dev_origin,
            link,
        } => monitor::serve(&paths, port, dev_origin, link.as_ref()),
        Command::Replica {
            ticks,
            options,
            replica: settings,
        } => {
            // A network file without replicas is run in this process, every shard together.
            if network_file::read(&settings.network)?
                .manifest()
                .replicas
                .is_empty()
            {
                settings.check_one_process()?;
                ticks::run_network(&settings.network, ticks, &options)
            } else {
                replica::run(ticks, &options, &settings)
            }
        }
        Command::Sync { replica: settings } => replica::sync(&settings),
        Command::Digest { paths } => digest::digest(&paths),
        Command::Key { action, path } => key::key(action, &path),
    }
}
