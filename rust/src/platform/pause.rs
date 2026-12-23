//! A wait that its caller can end early and use: `--delay`, the wait before every tick.

use std::thread;
use std::time::{Duration, Instant};

use crate::platform::error;

/// How long a wait sleeps between two looks.
const LOOK_EVERY: Duration = Duration::from_millis(20);

/// Waits `time`, calling `look` at once and then every [`LOOK_EVERY`] until the time is over:
/// `look` does what its caller has to do meanwhile and says whether the wait is over early (a
/// Ctrl-C). No time is no wait, and no look.
pub fn wait(time: Duration, mut look: impl FnMut() -> error::Result<bool>) -> error::Result<()> {
    let started = Instant::now();
    loop {
        let left = time.saturating_sub(started.elapsed());
        if left.is_zero() || look()? {
            return Ok(());
        }
        thread::sleep(left.min(LOOK_EVERY));
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    use std::time::Instant;

    #[test]
    fn waits_the_whole_time_and_looks_meanwhile() {
        let (started, mut looks) = (Instant::now(), 0u32);
        wait(Duration::from_millis(120), || {
            looks += 1;
            Ok(false)
        })
        .expect("a wait");
        assert!(
            started.elapsed() >= Duration::from_millis(120),
            "waited only {:?}",
            started.elapsed()
        );
        assert!(looks >= 2, "looked {looks} time(s) in 120 ms");
    }

    #[test]
    fn ends_at_the_look_that_says_it_is_over() {
        let (started, mut looks) = (Instant::now(), 0u32);
        wait(Duration::from_secs(3600), || {
            looks += 1;
            Ok(looks == 3)
        })
        .expect("a wait");
        assert_eq!(looks, 3, "no look after the one that ended the wait");
        assert!(
            started.elapsed() < Duration::from_secs(60),
            "an hour's wait wasn't ended: {:?}",
            started.elapsed()
        );
    }

    #[test]
    fn no_time_is_no_wait_and_no_look() {
        let mut looks = 0u32;
        wait(Duration::ZERO, || {
            looks += 1;
            Ok(false)
        })
        .expect("a wait");
        assert_eq!(looks, 0);
    }

    #[test]
    fn an_error_of_a_look_ends_the_wait_with_it() {
        let started = Instant::now();
        let error = wait(Duration::from_secs(3600), || Err("the look failed".into()))
            .expect_err("an error")
            .to_string();
        assert_eq!(error, "the look failed");
        assert!(started.elapsed() < Duration::from_secs(60));
    }
}
