use super::*;
use crate::domain::balance::testing;

#[test]
fn a_finding_is_told_again_only_when_it_moved() {
    let run = testing::one_each();
    let place = run.place(1);
    let holds = |own: u64| Finding::HoldsBack {
        shard_time: 200_000,
        others_time: 100_000,
        own_time: None,
        sizes: vec![353, own, 471],
    };
    let mut told = Told::default();
    assert!(told.is_news(&holds(176), &place), "the first time");
    assert!(!told.is_news(&holds(176), &place));
    assert!(
        !told.is_news(&holds(180), &place),
        "4 of 176 is not a tenth"
    );
    assert!(
        told.is_news(&holds(150), &place),
        "26 of 176 is more than a tenth"
    );
    assert!(!told.is_news(&holds(160), &place), "10 of 150 is not");
    // Each kind is told on its own: a shard that waits was not told yet.
    let waits = |own: u64| Finding::Waits {
        percent: 50,
        sizes: vec![353, own, 471],
    };
    assert!(told.is_news(&waits(150), &place));
    assert!(
        !told.is_news(&waits(165), &place),
        "a tenth is not more than a tenth"
    );
    assert!(told.is_news(&waits(166), &place));
    // A slower replica goes by the ratio of the two times.
    let slower = |own: u64, others: u64| Finding::Slower {
        own_time: Some(own),
        others_time: Some(others),
        without: 0,
    };
    assert!(told.is_news(&slower(300_000, 100_000), &place));
    assert!(
        !told.is_news(&slower(600_000, 200_000), &place),
        "three times, as before"
    );
    assert!(!told.is_news(&slower(320_000, 100_000), &place));
    assert!(told.is_news(&slower(340_000, 100_000), &place));
    // The others at no time at all: a ratio past every number, and no division by zero.
    assert!(told.is_news(&slower(9, 0), &place));
    // Without times it is told once: the count of ticks committed without it only climbs
    // while the window fills, and each of those is no news.
    let missed = |without: usize| Finding::Slower {
        own_time: None,
        others_time: None,
        without,
    };
    let mut told = Told::default();
    assert!(told.is_news(&missed(6), &place));
    for without in 7..=100 {
        assert!(!told.is_news(&missed(without), &place), "{without}");
    }
    // Once there are times it is told with them, and from then on by their ratio.
    assert!(told.is_news(&slower(300_000, 100_000), &place));
    assert!(!told.is_news(&slower(310_000, 100_000), &place));
}

#[test]
fn the_warnings_say_what_the_spec_shows() {
    let run = testing::one_each();
    let holds = Finding::HoldsBack {
        shard_time: 200_000,
        others_time: 100_000,
        own_time: None,
        sizes: vec![353, 176, 471],
    };
    assert_eq!(
        describe(&holds, &run.place(1), "1a", 100),
        "shard 1 holds the network back: its ticks take 200 ms, the other shards' 100 ms \
         on average (last 100 ticks). It should hold fewer neurons. Sizes that would even \
         the ticks: shard 0 353, shard 1 176, shard 2 471 (now 300, 300, 400)."
    );
    let waits = Finding::Waits {
        percent: 50,
        sizes: vec![353, 176, 471],
    };
    assert_eq!(
        describe(&waits, &run.place(0), "0a", 100),
        "shard 0 waited for the other shards 50% of the time (last 100 ticks): it could \
         hold more neurons. Sizes that would even the ticks: shard 0 353, shard 1 176, \
         shard 2 471 (now 300, 300, 400)."
    );
    let group = testing::group();
    let slower = Finding::Slower {
        own_time: Some(212_000),
        others_time: Some(90_000),
        without: 64,
    };
    assert_eq!(
        describe(&slower, &group.place(1), "0b", 100),
        "replica 0b is slower than the other replicas of shard 0: its ticks take 212 ms, \
         theirs 90 ms on average (last 100 ticks), and 64 of them were committed without \
         it. This machine is slow for the shard: the shard's size is not the cause."
    );
    let on_time = Finding::Slower {
        own_time: Some(2_500),
        others_time: Some(40),
        without: 0,
    };
    assert!(
        describe(&on_time, &group.place(1), "0b", 10)
            .contains("its ticks take 2.5 ms, theirs 40 µs on average (last 10 ticks). This")
    );
    let missed = Finding::Slower {
        own_time: None,
        others_time: None,
        without: 60,
    };
    assert!(
        describe(&missed, &group.place(1), "0b", 100)
            .contains("shard 0: 60 of the last 100 ticks were committed without it. This")
    );
    // A shard with several replicas says its own time too: the shard, or this machine?
    let grouped = Finding::HoldsBack {
        shard_time: 200_000,
        others_time: 100_000,
        own_time: Some(190_400),
        sizes: vec![333, 667],
    };
    assert!(
        describe(&grouped, &group.place(1), "0b", 100)
            .contains("(last 100 ticks); replica 0b itself votes after 190 ms. It should")
    );
}

#[test]
fn a_network_of_many_shards_names_only_the_replicas_own_size() {
    let run = testing::Run {
        shard_of: (0..40).collect(),
        neurons: vec![25; 40],
    };
    let mut sizes: Vec<u64> = vec![25; 40];
    (sizes[3], sizes[4]) = (10, 40);
    let holds = Finding::HoldsBack {
        shard_time: 9000,
        others_time: 3000,
        own_time: None,
        sizes,
    };
    let text = describe(&holds, &run.place(3), "3a", 100);
    assert!(
        text.ends_with(
            "Sizes that would even the ticks: shard 3 10 (now 25), with the other 39 shards \
             resized by their speed."
        ),
        "{text}"
    );
}
