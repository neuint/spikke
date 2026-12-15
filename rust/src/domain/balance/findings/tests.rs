use super::*;
use crate::domain::balance::testing;
use crate::domain::balance::testing::Run;

/// The sizes that even 300, 300 and 400 neurons whose ticks take 100, 200 and 100 ms.
const EVEN: [u64; 3] = [353, 176, 471];

#[test]
fn a_shard_slower_than_the_others_holds_the_network_back() {
    let run: Run = testing::one_each();
    let slow = testing::window(
        100,
        100,
        &testing::sample(200, &[100, 200, 100], &[100, 200, 100]),
    );
    assert_eq!(
        findings(&slow, &run.place(1)),
        [Finding::HoldsBack {
            shard_time: 200_000,
            others_time: 100_000,
            own_time: None,
            sizes: EVEN.to_vec(),
        }]
    );
    // A quarter above is not more than a quarter: 125 against 100 is no finding, 126 is.
    let at = |own: u64| {
        testing::window(
            100,
            100,
            &testing::sample(own, &[100, own, 100], &[100, own, 100]),
        )
    };
    assert_eq!(findings(&at(125), &run.place(1)), []);
    assert!(matches!(
        findings(&at(126), &run.place(1))[..],
        [Finding::HoldsBack {
            shard_time: 126_000,
            ..
        }]
    ));
    // A shard with several replicas also says its own time to vote: the shard or the machine.
    let group: Run = testing::group();
    let both_slow = testing::window(
        100,
        100,
        &testing::sample(190, &[200, 190, 100], &[200, 100]),
    );
    assert_eq!(
        findings(&both_slow, &group.place(1)),
        [Finding::HoldsBack {
            shard_time: 200_000,
            others_time: 100_000,
            own_time: Some(190_000),
            sizes: vec![333, 667],
        }]
    );
}

#[test]
fn a_shard_that_waits_is_told_so() {
    let run: Run = testing::one_each();
    let fast = testing::window(
        100,
        100,
        &testing::sample(100, &[100, 200, 100], &[100, 200, 100]),
    );
    assert_eq!(
        findings(&fast, &run.place(0)),
        [Finding::Waits {
            percent: 50,
            sizes: EVEN.to_vec()
        }]
    );
    // A third of the time is not more than a third: 100 of 300 is no finding, 101 is.
    let waiting = |wait: u64| {
        testing::window(
            100,
            100,
            &testing::sample(300 - wait, &[0, 0, 0], &[200, 300, 200]),
        )
    };
    assert_eq!(findings(&waiting(100), &run.place(0)), []);
    assert!(matches!(
        findings(&waiting(101), &run.place(0))[..],
        [Finding::Waits { percent: 33, .. }]
    ));
    // Waiting for its own group is not waiting for the others: with shard 0 committed last
    // in every tick, the replica of shard 0 that voted early has no `Waits`.
    let group: Run = testing::group();
    let early = testing::window(100, 100, &testing::sample(50, &[50, 200, 100], &[200, 100]));
    let found = findings(&early, &group.place(0));
    assert!(
        found
            .iter()
            .all(|finding| !matches!(finding, Finding::Waits { .. })),
        "{found:?}"
    );
    // In half of the ticks another shard was last: not more than half.
    let mut half = testing::window(100, 50, &testing::sample(50, &[50, 200, 100], &[200, 100]));
    for _ in 0..50 {
        half.add(testing::sample(50, &[50, 60, 200], &[60, 200]));
    }
    let found = findings(&half, &group.place(0));
    assert!(
        found
            .iter()
            .all(|finding| !matches!(finding, Finding::Waits { .. })),
        "{found:?}"
    );
}

#[test]
fn a_replica_slower_than_its_group_is_told_so() {
    // Two replicas of shard 0 and one of shard 1; the judge is the second of shard 0.
    let group: Run = testing::group();
    let late = testing::window(
        100,
        100,
        &testing::sample(300, &[100, 300, 100], &[100, 100]),
    );
    assert_eq!(
        findings(&late, &group.place(1)),
        [Finding::Slower {
            own_time: Some(300_000),
            others_time: Some(100_000),
            without: 0
        }]
    );
    // The faster one of the two has nothing to say of itself.
    let first = testing::window(
        100,
        100,
        &testing::sample(100, &[100, 300, 100], &[100, 100]),
    );
    assert_eq!(findings(&first, &group.place(0)), []);
    // With no sample at all and 60 of 100 ticks committed without it, the count says it.
    let noted = |without: usize| {
        let mut window = Window::new(100);
        for tick in 0..100 {
            window.note_tick(tick < without);
        }
        window
    };
    assert_eq!(
        findings(&noted(60), &group.place(1)),
        [Finding::Slower {
            own_time: None,
            others_time: None,
            without: 60
        }]
    );
    assert_eq!(
        findings(&noted(50), &group.place(1)),
        [],
        "half is not more than half"
    );
    // The only replica of its shard has no group to be slower than.
    assert_eq!(findings(&noted(60), &group.place(2)), []);
    // A peer whose votes came in fewer than half of the ticks has no time to compare with.
    let mut alone = Window::new(100);
    for tick in 0..100 {
        let mut sample: Sample = testing::sample(300, &[100, 300, 100], &[300, 300]);
        if tick >= 49 {
            sample.votes[0] = None;
        }
        alone.add(sample);
    }
    assert_eq!(findings(&alone, &group.place(1)), []);
}

#[test]
fn nothing_to_compare_is_nothing_to_say() {
    let run: Run = testing::one_each();
    let slow: Sample = testing::sample(200, &[100, 200, 100], &[100, 200, 100]);
    // 99 samples are not a full window.
    assert_eq!(
        findings(&testing::window(100, 99, &slow), &run.place(1)),
        []
    );
    assert_eq!(
        findings(&testing::window(100, 100, &slow), &run.place(1)).len(),
        1
    );
    // One shard with one replica: there is nobody to be slower than or to wait for.
    let lone = Run {
        shard_of: vec![0],
        neurons: vec![1000],
    };
    let ticks = testing::window(100, 100, &testing::sample(200, &[200], &[200]));
    assert_eq!(findings(&ticks, &lone.place(0)), []);
    // Every time 0 (a clock too coarse for the ticks): nothing, and no division by zero.
    let none = testing::window(100, 100, &testing::sample(0, &[0, 0, 0], &[0, 0, 0]));
    for replica in 0..3 {
        assert_eq!(findings(&none, &run.place(replica)), []);
        assert_eq!(findings(&none, &testing::group().place(replica)), []);
    }
    // 99 ticks of 100 ms and one of 10 s: the typical time is 100 ms, the median.
    let mut window = testing::window(
        100,
        99,
        &testing::sample(100, &[100, 100, 100], &[100, 100, 100]),
    );
    window.add(testing::sample(
        10_000,
        &[100, 10_000, 100],
        &[100, 10_000, 100],
    ));
    assert_eq!(findings(&window, &run.place(1)), []);
    // A window of no ticks at all, and samples that are not of this run's shards.
    assert_eq!(findings(&Window::new(100), &run.place(0)), []);
    let short = testing::window(100, 100, &testing::sample(200, &[200], &[200]));
    assert_eq!(findings(&short, &run.place(1)), []);
}
