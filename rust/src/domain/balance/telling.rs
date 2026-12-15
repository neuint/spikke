//! Saying what was found: the text of a warning, and whether a finding is news or was told
//! before with much the same number.

use crate::domain::balance::findings::{Finding, Place};

/// Up to this many shards, a warning names the size of each; past it, only the replica's own.
const SHARDS_LISTED: usize = 16;

/// The number each kind of finding was last told with.
#[derive(Debug, Default)]
pub struct Told {
    holds_back: Option<u64>,
    waits: Option<u64>,
    slower: Option<u64>,
}

impl Told {
    /// Whether `finding` should be said: it is told when it first holds, and again when the
    /// number it leads with differs by more than a tenth from what was last told. That number
    /// is the suggested size of the replica's own shard, or for a slower replica the ratio of
    /// its time to the others'. A slower replica without times has no such number: it is told
    /// once, and again with the times when there are some.
    pub fn is_news(&mut self, finding: &Finding, place: &Place) -> bool {
        let own_size = |sizes: &[u64]| sizes.get(place.shard as usize).copied().unwrap_or(0);
        let (told, now): (&mut Option<u64>, u64) = match finding {
            Finding::HoldsBack { sizes, .. } => (&mut self.holds_back, own_size(sizes)),
            Finding::Waits { sizes, .. } => (&mut self.waits, own_size(sizes)),
            Finding::Slower {
                own_time: Some(own),
                others_time: Some(others),
                ..
            } => {
                // In thousandths, so that 2.1 times and 2.4 times are told apart.
                let ratio = u128::from(*own) * 1000 / u128::from(*others).max(1);
                (&mut self.slower, u64::try_from(ratio).unwrap_or(u64::MAX))
            }
            // The count of ticks committed without it climbs while the window fills: no news.
            Finding::Slower { .. } => (&mut self.slower, 0),
        };
        let news = match *told {
            None => true,
            Some(before) => u128::from(now.abs_diff(before)) * 10 > u128::from(before),
        };
        if news {
            *told = Some(now);
        }
        news
    }
}

/// The warning for `finding`, held by the replica `name` at `place`, judged from the last
/// `window` ticks.
#[must_use]
pub fn describe(finding: &Finding, place: &Place, name: &str, window: usize) -> String {
    let shard = place.shard;
    match finding {
        Finding::HoldsBack {
            shard_time,
            others_time,
            own_time,
            sizes,
        } => {
            let own = match own_time {
                Some(own) => format!("; replica {name} itself votes after {}", time(*own)),
                None => String::new(),
            };
            format!(
                "shard {shard} holds the network back: its ticks take {}, the other shards' {} \
                 on average (last {window} ticks){own}. It should hold fewer neurons. {}",
                time(*shard_time),
                time(*others_time),
                even(sizes, place)
            )
        }
        Finding::Waits { percent, sizes } => format!(
            "shard {shard} waited for the other shards {percent}% of the time (last {window} \
             ticks): it could hold more neurons. {}",
            even(sizes, place)
        ),
        Finding::Slower {
            own_time,
            others_time,
            without,
        } => {
            let what = match (own_time, others_time) {
                (Some(own), Some(others)) => {
                    let missed = match without {
                        0 => String::new(),
                        missed => format!(", and {missed} of them were committed without it"),
                    };
                    format!(
                        "its ticks take {}, theirs {} on average (last {window} ticks){missed}",
                        time(*own),
                        time(*others)
                    )
                }
                _ => format!("{without} of the last {window} ticks were committed without it"),
            };
            format!(
                "replica {name} is slower than the other replicas of shard {shard}: {what}. \
                 This machine is slow for the shard: the shard's size is not the cause."
            )
        }
    }
}

/// The sizes that would even the ticks, beside those the shards have now.
fn even(sizes: &[u64], place: &Place) -> String {
    use std::fmt::Write;

    let own = place.shard as usize;
    let mut text = String::from("Sizes that would even the ticks: ");
    if sizes.len() > SHARDS_LISTED || sizes.len() != place.neurons.len() {
        let (size, now) = (sizes.get(own).copied().unwrap_or(0), place.neurons.get(own));
        let _ = write!(
            text,
            "shard {own} {size} (now {}), ",
            now.copied().unwrap_or(0)
        );
        let others = sizes.len().saturating_sub(1);
        let _ = write!(
            text,
            "with the other {others} shards resized by their speed."
        );
        return text;
    }
    let suggested: Vec<String> = sizes
        .iter()
        .enumerate()
        .map(|(shard, size)| format!("shard {shard} {size}"))
        .collect();
    let now: Vec<String> = place.neurons.iter().map(u64::to_string).collect();
    let _ = write!(text, "{} (now {}).", suggested.join(", "), now.join(", "));
    text
}

/// A time in microseconds, as a reader takes it in.
fn time(micros: u64) -> String {
    match micros {
        0..100 => format!("{micros} µs"),
        100..10_000 => format!("{:.1} ms", micros as f64 / 1000.0),
        _ => format!("{} ms", micros.saturating_add(500) / 1000),
    }
}

#[cfg(test)]
mod tests;
