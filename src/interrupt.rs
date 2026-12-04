//! Ctrl-C handling: the first Ctrl-C sets a flag that the chunk loops check between chunks; a
//! second one exits at once.

use std::cell::Cell;
use std::env;
use std::process;
use std::sync::Arc;
use std::sync::atomic::{AtomicBool, Ordering};

use crate::gpu;

/// Test-only hook: act as if Ctrl-C was pressed right after this many chunk steps. A step is a
/// chunk processed or a chunk written in the gpu and ram tiers, and a chunk processed and written
/// back in the file tier.
const INTERRUPT_AFTER_CHUNKS: &str = "SPIKKE_TEST_INTERRUPT_AFTER_CHUNKS";

/// Exit status of a process killed by SIGINT, by shell convention.
const SIGINT_EXIT_STATUS: i32 = 130;

/// Whether the user asked the run to stop.
pub struct Interrupt {
    flag: Arc<AtomicBool>,
    chunks_done: Cell<u64>,
    stop_after: Option<u64>,
}

impl Interrupt {
    /// Installs the Ctrl-C handler. Can be called once per process.
    pub fn install() -> gpu::Result<Interrupt> {
        let stop_after: Option<u64> = match env::var(INTERRUPT_AFTER_CHUNKS) {
            Ok(text) => Some(
                text.parse()
                    .map_err(|e| format!("{INTERRUPT_AFTER_CHUNKS}={text}: {e}"))?,
            ),
            Err(_) => None,
        };
        let flag = Arc::new(AtomicBool::new(false));
        let handler_flag = Arc::clone(&flag);
        ctrlc::set_handler(move || {
            if handler_flag.swap(true, Ordering::SeqCst) {
                process::exit(SIGINT_EXIT_STATUS);
            }
        })
        .map_err(|e| format!("installing the Ctrl-C handler: {e}"))?;
        Ok(Interrupt {
            flag,
            chunks_done: Cell::new(0),
            stop_after,
        })
    }

    /// A flag no Ctrl-C handler sets, for unit tests (only one handler can be installed per
    /// process).
    #[cfg(test)]
    pub fn without_handler() -> Interrupt {
        Interrupt {
            flag: Arc::new(AtomicBool::new(false)),
            chunks_done: Cell::new(0),
            stop_after: None,
        }
    }

    /// Records that one more chunk step finished (see [`INTERRUPT_AFTER_CHUNKS`]); the test hook
    /// triggers here.
    pub fn chunk_done(&self) {
        let done = self.chunks_done.get() + 1;
        self.chunks_done.set(done);
        if self.stop_after == Some(done) {
            self.flag.store(true, Ordering::SeqCst);
        }
    }

    /// Whether Ctrl-C was pressed (or the test hook fired).
    #[must_use]
    pub fn is_set(&self) -> bool {
        self.flag.load(Ordering::SeqCst)
    }
}
