//! What a replica finds out about the balance of its run from the ticks it measured: a shard
//! that holds the network back, one that waits for the others, and a replica slower than the
//! others of its shard.

use crate::domain::balance::sample::Sample;
use crate::domain::balance::sizes;
use crate::domain::balance::window::Window;

/// Where the judging replica is in the run.
#[derive(Clone, Copy, Debug)]
pub struct Place<'a> {
    /// Its shard.
    pub shard: u32,
    /// Its place in `Manifest::replicas`.
    pub replica: usize,
    /// The shard of each replica, in that order.
    pub shard_of: &'a [u32],
    /// The neurons of each shard.
    pub neurons: &'a [u64],
}

impl Place<'_> {
    /// The places of the other replicas of the judge's shard.
    fn others_of_shard(&self) -> impl Iterator<Item = usize> + '_ {
        let (own, shard) = (self.replica, self.shard);
        let replicas = self.shard_of.iter().enumerate();
        replicas
            .filter(move |(replica, of)| *replica != own && **of == shard)
            .map(|(replica, _)| replica)
    }
}

/// Something about the balance of the run that the replica should say. Times are microseconds.
#[derive(Clone, Debug, PartialEq)]
pub enum Finding {
    /// The replica's shard is committed later than the others: it holds too many neurons.
    HoldsBack {
        /// The typical time of its shard's tick to be committed.
        shard_time: u64,
        /// The average of the other shards' typical times.
        others_time: u64,
        /// The replica's own typical time to vote, when its shard has several replicas: whether
        /// the shard or one machine is slow.
        own_time: Option<u64>,
        /// The neurons every shard would hold to even the ticks.
        sizes: Vec<u64>,
    },
    /// The replica's shard waits for the others: it could hold more neurons.
    Waits {
        /// Its typical wait, of the typical time until every shard is committed.
        percent: u32,
        /// The neurons every shard would hold to even the ticks.
        sizes: Vec<u64>,
    },
    /// The replica is slower than the other replicas of its shard: the machine, not the size.
    Slower {
        /// Its typical time to vote, from a full window.
        own_time: Option<u64>,
        /// The average of the others' typical times, as it saw their votes arrive.
        others_time: Option<u64>,
        /// How many of the window's last ticks were committed before its vote or without it.
        without: usize,
    },
}

/// What holds for the replica at `place`, from the ticks of `window`. Times are judged only
/// from a full window; nothing to compare with is nothing to say.
#[must_use]
pub fn findings(window: &Window, place: &Place) -> Vec<Finding> {
    let mut found: Vec<Finding> = Vec::new();
    if let Some(times) = shard_times(window, place) {
        found.extend(holds_back(window, place, &times));
        found.extend(waits(window, place, &times));
    }
    found.extend(slower(window, place));
    found
}

/// The typical time of every shard's tick to be committed, from a full window.
fn shard_times(window: &Window, place: &Place) -> Option<Vec<u64>> {
    if !window.is_full() {
        return None;
    }
    let shards = 0..place.neurons.len();
    shards
        .map(|shard| window.typical(|sample| sample.committed.get(shard).copied()))
        .collect()
}

/// The shard's typical time is more than a quarter above the average of the others'.
fn holds_back(window: &Window, place: &Place, times: &[u64]) -> Option<Finding> {
    let shard_time: u64 = *times.get(place.shard as usize)?;
    let others = times.len().checked_sub(1).filter(|others| *others > 0)? as u128;
    let sum: u128 =
        times.iter().map(|time| u128::from(*time)).sum::<u128>() - u128::from(shard_time);
    if u128::from(shard_time) * 4 * others <= 5 * sum {
        return None;
    }
    let grouped = place.others_of_shard().next().is_some();
    Some(Finding::HoldsBack {
        shard_time,
        others_time: u64::try_from(sum / others).expect("an average of u64 times"),
        own_time: window
            .typical(|sample| Some(sample.voted))
            .filter(|_| grouped),
        sizes: sizes::suggested_sizes(place.neurons, times),
    })
}

/// The replica's typical wait is more than a third of the typical time until every shard is
/// committed, and in more than half of the ticks the shard committed last was another one.
fn waits(window: &Window, place: &Place, times: &[u64]) -> Option<Finding> {
    let waited: u128 = window.typical(|sample| Some(sample.waited()))?.into();
    let ready: u128 = window.typical(|sample| Some(sample.ready()))?.into();
    if waited * 3 <= ready {
        return None;
    }
    let for_others = window
        .samples()
        .filter(|sample| sample.last_shard() != place.shard)
        .count();
    if for_others * 2 <= window.size() {
        return None;
    }
    let percent: u128 = (waited * 100).checked_div(ready)?;
    Some(Finding::Waits {
        percent: u32::try_from(percent).unwrap_or(u32::MAX),
        sizes: sizes::suggested_sizes(place.neurons, times),
    })
}

/// The replica's typical time to vote is more than a quarter above the average of the others of
/// its shard, or more than half of the last ticks were committed without it.
fn slower(window: &Window, place: &Place) -> Option<Finding> {
    place.others_of_shard().next()?;
    let without = window.without();
    let own_time: Option<u64> = window
        .typical(|sample| Some(sample.voted))
        .filter(|_| window.is_full());
    // The others whose votes came in at least half of the ticks: one that is down has no time.
    let seen = |replica: usize| {
        let vote = |sample: &Sample| sample.votes.get(replica).copied().flatten();
        window
            .typical(vote)
            .filter(|_| window.having(vote) * 2 >= window.size())
    };
    let theirs: Vec<u128> = place
        .others_of_shard()
        .filter_map(seen)
        .map(u128::from)
        .collect();
    let (sum, count): (u128, u128) = (theirs.iter().sum(), theirs.len() as u128);
    let others_time: Option<u64> = match (own_time, sum.checked_div(count)) {
        (Some(_), Some(average)) => u64::try_from(average).ok(),
        _ => None,
    };
    let late = match (own_time, others_time) {
        (Some(own), Some(_)) => u128::from(own) * 4 * count > 5 * sum,
        _ => false,
    };
    (late || without * 2 > window.size()).then_some(Finding::Slower {
        own_time,
        others_time,
        without,
    })
}

#[cfg(test)]
mod tests;
