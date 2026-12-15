//! Ctrl-C handling. The first Ctrl-C says at once that the run is stopping and sets a flag that
//! the chunk loops check between steps. A second one quits at once: it first removes an
//! incomplete new file, or says whether the file being processed in place is unchanged or
//! corrupted.

use std::cell::Cell;
use std::env;
use std::fs;
use std::io;
use std::mem;
use std::path::{Path, PathBuf};
use std::process;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Mutex, MutexGuard, PoisonError};

use crate::platform::error;

/// Test-only hook: act as if Ctrl-C was pressed right after this many chunk steps. A step is a
/// chunk processed or a chunk written in the gpu and ram tiers, and a chunk processed and written
/// back in the file tier.
const INTERRUPT_AFTER_CHUNKS: &str = "SPIKKE_TEST_INTERRUPT_AFTER_CHUNKS";

/// Test-only hook: act as if Ctrl-C was pressed twice right after this many chunk steps.
const QUIT_AFTER_CHUNKS: &str = "SPIKKE_TEST_QUIT_AFTER_CHUNKS";

/// Exit status of a process killed by SIGINT, by shell convention.
const SIGINT_EXIT_STATUS: i32 = 130;

/// What the first Ctrl-C prints. True in every phase: each loop stops before its next step, and
/// once the last chunk is written the run finishes instead.
const STOPPING: &str = "stopping after the current step… (press Ctrl-C again to quit now)";

/// The file of the run, as far as a forced quit is concerned.
#[derive(Debug, Default)]
enum FileState {
    /// No file has been created or opened for processing yet.
    #[default]
    None,
    /// A new file that isn't complete yet; a forced quit removes it.
    New(PathBuf),
    /// An existing file whose status still says "complete".
    Unchanged(PathBuf),
    /// Existing files whose status says "being written": one, or the parts of a network that
    /// are changed together.
    Overwriting(Vec<PathBuf>),
    /// A file whose status was set back to "complete" at the end of the run.
    Complete(PathBuf),
}

/// State shared with the Ctrl-C handler thread.
#[derive(Debug, Default)]
struct Shared {
    stop: AtomicBool,
    file: Mutex<FileState>,
}

impl Shared {
    fn file(&self) -> MutexGuard<'_, FileState> {
        // A panic while holding the lock can't leave the state half-changed: every change is
        // a single assignment.
        self.file.lock().unwrap_or_else(PoisonError::into_inner)
    }

    /// Handles one Ctrl-C: the first sets the flag and says so; the second cleans up and exits.
    fn ctrl_c(&self) {
        if !self.stop.swap(true, Ordering::SeqCst) {
            eprintln!("{STOPPING}");
            return;
        }
        // The lock is held until the exit, so the main thread can't change the file's state
        // (or its status flag, see `Interrupt::change_file`) in between.
        let file = self.file();
        match &*file {
            FileState::None => eprintln!("interrupted: nothing was written"),
            FileState::New(path) => match fs::remove_file(path) {
                Ok(()) => eprintln!("interrupted: {} was not created", path.display()),
                Err(e) if e.kind() == io::ErrorKind::NotFound => {
                    eprintln!("interrupted: {} was not created", path.display());
                }
                Err(e) => eprintln!(
                    "interrupted: removing the incomplete {} failed: {e}",
                    path.display()
                ),
            },
            FileState::Unchanged(path) => eprintln!("interrupted: {} unchanged", path.display()),
            FileState::Overwriting(paths) => {
                for path in paths {
                    eprintln!("interrupted: {} is corrupted", path.display());
                }
            }
            FileState::Complete(path) => eprintln!("interrupted: {} is complete", path.display()),
        }
        process::exit(SIGINT_EXIT_STATUS);
    }
}

/// Whether the user asked the run to stop, and what a forced quit must clean up.
pub struct Interrupt {
    shared: Arc<Shared>,
    steps_done: Cell<u64>,
    interrupt_after: Option<u64>,
    quit_after: Option<u64>,
}

/// Reads a test hook's step count, if it is set.
fn hook(name: &str) -> error::Result<Option<u64>> {
    match env::var(name) {
        Ok(text) => Ok(Some(
            text.parse().map_err(|e| format!("{name}={text}: {e}"))?,
        )),
        Err(_) => Ok(None),
    }
}

impl Interrupt {
    /// Installs the Ctrl-C handler. Can be called once per process.
    pub fn install() -> error::Result<Interrupt> {
        let interrupt = Interrupt {
            shared: Arc::default(),
            steps_done: Cell::new(0),
            interrupt_after: hook(INTERRUPT_AFTER_CHUNKS)?,
            quit_after: hook(QUIT_AFTER_CHUNKS)?,
        };
        let shared = Arc::clone(&interrupt.shared);
        ctrlc::set_handler(move || shared.ctrl_c())
            .map_err(|e| format!("installing the Ctrl-C handler: {e}"))?;
        Ok(interrupt)
    }

    /// A flag no Ctrl-C handler sets: for the steps of a tick that a first Ctrl-C must not stop
    /// (the run stops when the tick is whole), and for unit tests (only one handler can be
    /// installed per process).
    pub fn without_handler() -> Interrupt {
        Interrupt {
            shared: Arc::default(),
            steps_done: Cell::new(0),
            interrupt_after: None,
            quit_after: None,
        }
    }

    /// Sets the flag as a first Ctrl-C would, without the message, for unit tests.
    #[cfg(test)]
    pub fn set_for_test(&self) {
        self.shared.stop.store(true, Ordering::SeqCst);
    }

    /// Records that one more chunk step finished (see [`INTERRUPT_AFTER_CHUNKS`]); the test hooks
    /// trigger here.
    pub fn chunk_done(&self) {
        let done = self.steps_done.get() + 1;
        self.steps_done.set(done);
        if self.interrupt_after == Some(done) {
            self.shared.ctrl_c();
        }
        if self.quit_after == Some(done) {
            self.shared.ctrl_c();
            self.shared.ctrl_c();
        }
    }

    /// Whether Ctrl-C was pressed, for a run that answers it by ending early at a point where
    /// its state is whole (the end of a tick). Clears the flag, so the steps that still follow
    /// (writing the file) run; a Ctrl-C after this is a first one again.
    #[must_use]
    pub fn take_stop(&self) -> bool {
        self.shared.stop.swap(false, Ordering::SeqCst)
    }

    /// Whether Ctrl-C was pressed (or a test hook fired).
    #[must_use]
    pub fn is_set(&self) -> bool {
        self.shared.stop.load(Ordering::SeqCst)
    }

    /// Runs `step` while a forced quit waits, then, if it succeeded, sets the file state with
    /// `next`. Steps that change a file's status go through here, so a forced quit always reports
    /// the status the file really has.
    fn change_file<T>(
        &self,
        step: impl FnOnce() -> error::Result<T>,
        next: impl FnOnce(FileState) -> FileState,
    ) -> error::Result<T> {
        let mut file = self.shared.file();
        let value = step()?;
        *file = next(mem::take(&mut *file));
        Ok(value)
    }

    /// Runs `create`, which creates the new file at `path`; from then on a forced quit removes it.
    pub fn create_file<T>(
        &self,
        path: &Path,
        create: impl FnOnce() -> error::Result<T>,
    ) -> error::Result<T> {
        self.change_file(create, |_| FileState::New(path.to_path_buf()))
    }

    /// Notes that the existing file at `path` is processed in place and is still unchanged.
    pub fn note_existing_file(&self, path: &Path) {
        *self.shared.file() = FileState::Unchanged(path.to_path_buf());
    }

    /// Runs `mark`, which sets the existing file's status to "being written"; from then on a
    /// forced quit says the file is corrupted.
    pub fn start_overwrite(&self, mark: impl FnOnce() -> error::Result<()>) -> error::Result<()> {
        self.change_file(mark, |state| match state {
            FileState::Unchanged(path) => FileState::Overwriting(vec![path]),
            other => other,
        })
    }

    /// Runs `mark`, which sets the status of the existing file at `path` to "being written",
    /// when several files are changed together: from then on a forced quit says that this file
    /// is corrupted too.
    pub fn start_overwrite_of(
        &self,
        path: &Path,
        mark: impl FnOnce() -> error::Result<()>,
    ) -> error::Result<()> {
        self.change_file(mark, |state| {
            let mut paths = match state {
                FileState::Overwriting(paths) => paths,
                _ => Vec::new(),
            };
            paths.push(path.to_path_buf());
            FileState::Overwriting(paths)
        })
    }

    /// Runs `mark`, which sets the status of the file at `path`, one of several changed
    /// together, back to "complete"; a forced quit no longer names it.
    pub fn complete_file_of(
        &self,
        path: &Path,
        mark: impl FnOnce() -> error::Result<()>,
    ) -> error::Result<()> {
        self.change_file(mark, |state| match state {
            FileState::Overwriting(mut paths) => {
                paths.retain(|other| other != path);
                if paths.is_empty() {
                    FileState::Complete(path.to_path_buf())
                } else {
                    FileState::Overwriting(paths)
                }
            }
            other => other,
        })
    }

    /// Runs `mark`, which sets the file's status to "complete"; from then on a forced quit leaves
    /// the file alone.
    pub fn complete_file(&self, mark: impl FnOnce() -> error::Result<()>) -> error::Result<()> {
        self.change_file(mark, |state| match state {
            FileState::New(path) => FileState::Complete(path),
            FileState::Overwriting(mut paths) => match paths.pop() {
                Some(path) => FileState::Complete(path),
                None => FileState::None,
            },
            other => other,
        })
    }
}
