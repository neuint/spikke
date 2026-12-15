//! Tests of `traffic`.

use super::*;

#[test]
fn counts_per_peer_kind_and_direction() {
    let mut traffic = Traffic::default();
    traffic.sent("0b", Kind::Vote, 200);
    traffic.sent("0b", Kind::Vote, 200);
    traffic.received("0b", Kind::Batch, 1200);
    traffic.received("1a", Kind::Batch, 24);
    let (received, sent) = traffic.totals();
    assert_eq!((received.messages, received.bytes), (2, 1224));
    assert_eq!((sent.messages, sent.bytes), (2, 400));
}

#[test]
fn the_history_is_whole_minutes_from_the_first_with_traffic() {
    let mut traffic = Traffic::default();
    assert_eq!(traffic.history(600_000), json!({ "minutes": [] }));
    traffic.received_at("0b", Kind::Batch, 100, 60_000 * 10 + 5);
    traffic.sent_at("0b", Kind::Vote, 40, 60_000 * 10 + 900);
    traffic.sent_at("1a", Kind::Vote, 9, 60_000 * 12 + 1);
    traffic.received_at("1a", Kind::Batch, 7, 60_000 * 13 + 1);
    // Minute 10 isn't over yet.
    assert_eq!(traffic.history(60_000 * 10 + 950), json!({ "minutes": [] }));
    let history = traffic.history(60_000 * 13 + 500);
    assert_eq!(
        history,
        json!({ "minutes": [
            { "minute": 10, "inBytes": 100, "outBytes": 40 },
            { "minute": 11, "inBytes": 0, "outBytes": 0 },
            { "minute": 12, "inBytes": 0, "outBytes": 9 },
        ] })
    );
    // A day later only the last day is left, and it starts where traffic did.
    let later = 60_000 * (13 + HISTORY_MINUTES + 1);
    assert_eq!(traffic.history(later), json!({ "minutes": [] }));
    for at in 0..HISTORY_MINUTES + 50 {
        traffic.sent_at("0b", Kind::Vote, 1, 60_000 * (100 + at));
    }
    let now = 60_000 * (100 + HISTORY_MINUTES + 50);
    let minutes = traffic.history(now)["minutes"].as_array().map(Vec::len);
    assert_eq!(minutes, Some(HISTORY_MINUTES as usize));
}

#[test]
fn a_kept_history_goes_on_in_the_next_run() {
    let mut first = Traffic::default();
    first.received_at("0b", Kind::Batch, 100, 60_000 * 10 + 5);
    first.sent_at("0b", Kind::Vote, 40, 60_000 * 12 + 5);
    // The run ends in minute 12: what it keeps has that minute too.
    let kept = first.history_to_keep(60_000 * 12 + 900);
    assert_eq!(kept["minutes"].as_array().map(Vec::len), Some(3));
    let mut second = Traffic::default();
    second.restore_history(&kept);
    second.restore_history(&json!({ "minutes": [{ "minute": "x" }] }));
    second.sent_at("0b", Kind::Vote, 2, 60_000 * 12 + 950);
    second.sent_at("0b", Kind::Vote, 1, 60_000 * 14);
    assert_eq!(
        second.history(60_000 * 15),
        json!({ "minutes": [
            { "minute": 10, "inBytes": 100, "outBytes": 0 },
            { "minute": 11, "inBytes": 0, "outBytes": 0 },
            { "minute": 12, "inBytes": 0, "outBytes": 42 },
            { "minute": 13, "inBytes": 0, "outBytes": 0 },
            { "minute": 14, "inBytes": 0, "outBytes": 1 },
        ] })
    );
    // The totals of a run are its own.
    assert_eq!(second.totals().1.bytes, 3);
}

#[test]
fn the_page_gets_whole_seconds_and_each_peers_last_one() {
    let mut traffic = Traffic::default();
    traffic.received_at("0b", Kind::Batch, 100, 1_000_200);
    traffic.sent_at("0b", Kind::Vote, 40, 1_000_900);
    traffic.received_at("1a", Kind::Batch, 7, 1_002_100);
    traffic.sent_at("1a", Kind::Vote, 9, 1_003_500);
    let peers = [
        PeerRow {
            name: "0b",
            address: "10.0.0.2:7000",
        },
        PeerRow {
            name: "1a",
            address: "10.0.0.3:7000",
        },
        PeerRow {
            name: "1b",
            address: "10.0.0.4:7000",
        },
    ];
    let page = traffic.page(&peers, 1_003_700);
    let samples = page["samples"].as_array().expect("an array of samples");
    assert_eq!(samples.len() as u64, SAMPLE_SECONDS);
    // The last sample is second 1002: second 1003 isn't over.
    assert_eq!(samples[SAMPLE_SECONDS as usize - 1]["second"], 1002);
    assert_eq!(samples[SAMPLE_SECONDS as usize - 1]["inBytes"], 7);
    assert_eq!(samples[SAMPLE_SECONDS as usize - 2]["inBytes"], 0);
    assert_eq!(samples[SAMPLE_SECONDS as usize - 3]["inBytes"], 100);
    assert_eq!(samples[SAMPLE_SECONDS as usize - 3]["outBytes"], 40);
    assert_eq!(page["peers"][0]["inBytes"], 0);
    assert_eq!(page["peers"][0]["lastHeardMs"], 3500);
    assert_eq!(page["peers"][0]["where"], "10.0.0.2:7000");
    assert_eq!(page["peers"][1]["inBytes"], 7);
    assert_eq!(page["peers"][1]["lastHeardMs"], 1600);
    assert_eq!(page["peers"][2]["lastHeardMs"], Value::Null);
}
