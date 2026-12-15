//! The sizes that would even the ticks: a network's neurons shared out among its shards in
//! proportion to how fast each computes.

/// The neurons each shard would hold if the network's were shared out by speed: a shard's speed
/// is its neurons over the time its tick takes (a time of 0 counts as 1). Whole neurons that add
/// up to what the shards hold now, at least one each.
///
/// It is an estimate: the times include the delay of the link, and a tick's time is not exactly
/// in proportion to its neurons.
#[must_use]
pub fn suggested_sizes(neurons: &[u64], times: &[u64]) -> Vec<u64> {
    let total: u64 = neurons.iter().sum();
    let speeds: Vec<f64> = neurons
        .iter()
        .zip(times)
        .map(|(neurons, time)| *neurons as f64 / (*time).max(1) as f64)
        .collect();
    let all: f64 = speeds.iter().sum();
    if speeds.len() != neurons.len() || all <= 0.0 {
        return neurons.to_vec();
    }
    let shares: Vec<f64> = speeds
        .iter()
        .map(|speed| total as f64 * speed / all)
        .collect();
    let mut sizes: Vec<u64> = shares
        .iter()
        .map(|share| (share.floor() as u64).max(1))
        .collect();
    // What rounding down left goes to the largest remainders, the lower shard first among
    // equals; a shard raised to its one neuron has had more than its share already.
    let remainder = |shard: usize| -> f64 {
        if shares[shard] < 1.0 {
            0.0
        } else {
            shares[shard].fract()
        }
    };
    let mut order: Vec<usize> = (0..sizes.len()).collect();
    order.sort_by(|a, b| remainder(*b).total_cmp(&remainder(*a)));
    let mut given: u64 = sizes.iter().sum();
    let mut next = order.iter().cycle();
    while given < total {
        let Some(shard) = next.next() else { break };
        sizes[*shard] += 1;
        given += 1;
    }
    // Raising a shard to one neuron passed the total: the largest gives it up.
    while given > total {
        let Some(largest) = largest(&sizes).filter(|shard| sizes[*shard] > 1) else {
            break;
        };
        sizes[largest] -= 1;
        given -= 1;
    }
    sizes
}

/// The shard that holds the most, the lowest of equals.
fn largest(sizes: &[u64]) -> Option<usize> {
    let most = sizes.iter().max()?;
    sizes.iter().position(|size| size == most)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn sizes_are_shared_out_by_speed() {
        assert_eq!(
            suggested_sizes(&[300, 300, 400], &[100, 200, 100]),
            [353, 176, 471]
        );
        assert_eq!(
            suggested_sizes(&[10, 10], &[1, 1000]),
            [19, 1],
            "at least one each"
        );
        assert_eq!(
            suggested_sizes(&[5, 5], &[0, 0]),
            [5, 5],
            "no time is no difference"
        );
        assert_eq!(suggested_sizes(&[7], &[3]), [7]);
    }

    #[test]
    fn the_sizes_always_add_up_to_the_network() {
        // Two shards far slower than the third are raised to a neuron each, which the third
        // gives up.
        assert_eq!(suggested_sizes(&[1, 1, 1], &[1000, 1000, 1]), [1, 1, 1]);
        assert_eq!(suggested_sizes(&[2, 2, 2], &[5000, 5000, 1]), [1, 1, 4]);
        // Equal remainders go to the lower shards first.
        assert_eq!(suggested_sizes(&[4, 3, 3], &[4, 3, 3]), [4, 3, 3]);
        for (neurons, times) in [
            (
                vec![40_000u64, 20_000, 5_536],
                vec![212_000u64, 95_000, 95_000],
            ),
            (vec![1, 999_999], vec![7, 3]),
            (vec![3; 50], (1..=50).collect()),
        ] {
            let sizes = suggested_sizes(&neurons, &times);
            assert_eq!(
                sizes.iter().sum::<u64>(),
                neurons.iter().sum::<u64>(),
                "{sizes:?}"
            );
            assert!(sizes.iter().all(|size| *size >= 1), "{sizes:?}");
        }
        // Nothing to share, or times that are not those of the shards: the sizes stay.
        assert_eq!(suggested_sizes(&[], &[]), [0u64; 0]);
        assert_eq!(suggested_sizes(&[4, 4], &[1]), [4, 4]);
    }
}
