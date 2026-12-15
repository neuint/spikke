//! Overwriting a file in place: "being written" before the first byte, complete after the
//! last sync.

use std::error::Error;

use crate::commands::ticks::in_ram;
use crate::commands::ticks::tick_run::TickRun;
use crate::domain::edge_changes::EdgeChanges;
use crate::domain::format::Status;
use crate::domain::plan::Plan;
use crate::engine::graph_file::GraphFile;
use crate::engine::sections::{self, Outcome};
use crate::engine::watch::Phase as RunPhase;
use crate::platform::error;
use crate::platform::interrupt::Interrupt;
use crate::platform::progress::Phase;
use crate::platform::size;

/// GPU and RAM tiers: loads both sections and runs the ticks in RAM, then writes the nodes and
/// the inboxes back over `file`. Until every tick has run the file is only read.
pub(super) fn overwrite_from_ram(
    run: &mut TickRun,
    file: &mut GraphFile,
    plan: &Plan,
    low_disk: bool,
    interrupt: &Interrupt,
) -> error::Result<()> {
    let shape = file.shape();
    let mut nodes = vec![0u8; size::to_usize(shape.node_section_bytes())];
    let mut edges = vec![0u8; size::to_usize(shape.edge_section_bytes())];
    if sections::load_sections(file, plan, &mut nodes, &mut edges, interrupt)? != Outcome::Finished
    {
        return Err(format!("interrupted: {} unchanged", file.path().display()).into());
    }
    let mut changes = EdgeChanges::new(shape.edge_count());
    in_ram::tick_in_ram(
        run,
        shape,
        plan,
        &mut nodes,
        &mut edges,
        &mut changes,
        interrupt,
    )?;
    if let Some(watch) = run.watch {
        watch.at(run.processor.tick(), RunPhase::Writing);
    }
    overwrite(file, plan.chunk_count, low_disk, interrupt, |file| {
        let phase = Phase::Overwriting;
        let outcome =
            sections::write_sections(file, plan, phase, &nodes, &edges, &changes, interrupt)?;
        if outcome == Outcome::Finished {
            run.edges_written += changes.count();
            run.save_state(file)?;
        }
        Ok(outcome)
    })
}

/// Prints the overwrite warning, marks `file` as being written, runs `write` (the chunk loop
/// that writes over it), then syncs and marks it complete.
///
/// A Ctrl-C before the status changes leaves the file unchanged. After that, an interrupt before
/// the last chunk is written, or an error, leaves the status at "being written", so the file is
/// refused from then on, and the error says it is corrupted. Once every chunk is written, a Ctrl-C
/// no longer stops the run: it syncs and marks the file complete. `steps` is how many chunk
/// steps `write` takes, for the message of an interrupted run.
pub(super) fn overwrite(
    file: &mut GraphFile,
    steps: u64,
    low_disk: bool,
    interrupt: &Interrupt,
    write: impl FnOnce(&mut GraphFile) -> error::Result<Outcome>,
) -> error::Result<()> {
    let shown = file.path().display().to_string();
    if interrupt.is_set() {
        return Err(format!("interrupted: {shown} unchanged").into());
    }
    let mut warning = format!(
        "WARNING: {shown} is now being overwritten. Interrupting (Ctrl-C, crash, power loss) \
         leaves it corrupted."
    );
    if low_disk {
        warning.push_str(" The disk may also fill up before it finishes.");
    }
    eprintln!("{warning}");
    // A Ctrl-C while the warning was printed still leaves the file untouched.
    if interrupt.is_set() {
        return Err(format!("interrupted: {shown} unchanged").into());
    }

    interrupt.start_overwrite(|| {
        file.set_status(Status::Writing).map_err(|err| {
            // The status may have reached the disk even if the sync failed.
            format!("{err}; {shown} may now be refused as interrupted (its data is unchanged)")
                .into()
        })
    })?;
    let corrupted = |err: Box<dyn Error>| format!("{err}; {shown} is corrupted");
    let outcome = write(file).map_err(corrupted)?;
    if let Outcome::Interrupted { chunks_done } = outcome {
        return Err(format!(
            "interrupted: {shown} is corrupted ({chunks_done} of {steps} chunks done)"
        )
        .into());
    }
    file.sync().map_err(corrupted)?;
    interrupt
        .complete_file(|| file.set_status(Status::Complete))
        .map_err(corrupted)?;
    Ok(())
}
