//! Byte-counting progress bars on stderr, one per phase of a run, and byte formatting.
//!
//! `indicatif` hides the bars when stderr isn't a terminal, so redirected output and test
//! captures stay clean.

use std::fmt::{self, Write};
use std::time::Duration;

use indicatif::{ProgressBar, ProgressState, ProgressStyle};

/// `{done}`, `{total}` and `{rate}` are formatted with [`human_bytes`], like the plan lines.
const TEMPLATE: &str = "{prefix:<11} [{bar:20}] {percent:>3}%  {done} / {total}  {rate}  ETA {eta}";

/// What a progress bar is counting.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Phase {
    /// Reading an existing file into RAM.
    Loading,
    /// Running chunks through the GPU while nothing is being written.
    Processing,
    /// Writing a new file.
    Writing,
    /// Writing over an existing file.
    Overwriting,
}

impl fmt::Display for Phase {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(match self {
            Phase::Loading => "loading",
            Phase::Processing => "processing",
            Phase::Writing => "writing",
            Phase::Overwriting => "overwriting",
        })
    }
}

/// A progress bar for one phase, counting bytes.
pub struct Progress {
    bar: ProgressBar,
}

impl Progress {
    /// Shows a bar for `phase` that is complete at `total_bytes`.
    #[must_use]
    pub fn start(phase: Phase, total_bytes: u64) -> Progress {
        let style = ProgressStyle::with_template(TEMPLATE)
            .expect("the template is a valid constant")
            .progress_chars("#-")
            .with_key("done", |state: &ProgressState, out: &mut dyn Write| {
                // The bar renders into a `String`, which can't fail.
                let _ = out.write_str(&human_bytes(state.pos()));
            })
            .with_key("total", |state: &ProgressState, out: &mut dyn Write| {
                let _ = out.write_str(&human_bytes(state.len().unwrap_or(0)));
            })
            .with_key("rate", |state: &ProgressState, out: &mut dyn Write| {
                let _ = write!(out, "{}/s", human_bytes(state.per_sec() as u64));
            });
        let bar = ProgressBar::new(total_bytes)
            .with_style(style)
            .with_prefix(phase.to_string());
        Progress { bar }
    }

    /// Counts `bytes` more as done.
    pub fn advance(&self, bytes: u64) {
        self.bar.inc(bytes);
    }

    /// Leaves the bar at its final state. A bar dropped without this (on an error) stays where it
    /// stopped.
    pub fn finish(self) {
        self.bar.finish();
    }
}

/// Formats a byte count in decimal units with one decimal: `116.9 GB`, `54.1 KB`, `512 B`.
#[must_use]
pub fn human_bytes(bytes: u64) -> String {
    const UNITS: [&str; 6] = ["KB", "MB", "GB", "TB", "PB", "EB"];
    if bytes < 1000 {
        return format!("{bytes} B");
    }
    let mut value = bytes as f64 / 1000.0;
    let mut unit = 0;
    // Move up while the value would print as 1000.0 or more.
    while value >= 999.95 && unit + 1 < UNITS.len() {
        value /= 1000.0;
        unit += 1;
    }
    format!("{value:.1} {}", UNITS[unit])
}

/// Formats a duration as in the run summary: `3.2s` under a minute, then whole seconds as
/// `4m 46s` or `2h 3m 4s`.
#[must_use]
pub fn human_duration(duration: Duration) -> String {
    let seconds = duration.as_secs_f64();
    // Past this, one decimal would round up to 60.0s.
    if seconds < 59.95 {
        return format!("{seconds:.1}s");
    }
    let total = seconds.round() as u64;
    let (hours, minutes, seconds) = (total / 3600, total / 60 % 60, total % 60);
    if hours > 0 {
        format!("{hours}h {minutes}m {seconds}s")
    } else {
        format!("{minutes}m {seconds}s")
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn human_bytes_uses_decimal_units() {
        assert_eq!(human_bytes(0), "0 B");
        assert_eq!(human_bytes(512), "512 B");
        assert_eq!(human_bytes(999), "999 B");
        assert_eq!(human_bytes(1000), "1.0 KB");
        assert_eq!(human_bytes(54_054), "54.1 KB");
        assert_eq!(human_bytes(999_999), "1.0 MB");
        assert_eq!(human_bytes(116_900_000_000), "116.9 GB");
        assert_eq!(human_bytes(u64::MAX), "18.4 EB");
    }

    #[test]
    fn human_duration_uses_minutes_past_a_minute() {
        assert_eq!(human_duration(Duration::ZERO), "0.0s");
        assert_eq!(human_duration(Duration::from_millis(3_249)), "3.2s");
        assert_eq!(human_duration(Duration::from_millis(59_940)), "59.9s");
        assert_eq!(human_duration(Duration::from_millis(59_960)), "1m 0s");
        assert_eq!(human_duration(Duration::from_secs(286)), "4m 46s");
        assert_eq!(human_duration(Duration::from_millis(286_600)), "4m 47s");
        assert_eq!(human_duration(Duration::from_secs(3_600)), "1h 0m 0s");
        assert_eq!(human_duration(Duration::from_secs(7_384)), "2h 3m 4s");
    }

    #[test]
    fn phases_display_lowercase() {
        assert_eq!(Phase::Loading.to_string(), "loading");
        assert_eq!(Phase::Processing.to_string(), "processing");
        assert_eq!(Phase::Writing.to_string(), "writing");
        assert_eq!(Phase::Overwriting.to_string(), "overwriting");
    }
}
