use super::*;

use std::ops::Range;

fn set(ranges: Vec<Range<u64>>) -> NodeSet {
    NodeSet::try_new(ranges).expect("a set")
}

fn bytes(words: &[u32]) -> Vec<u8> {
    words.iter().flat_map(|word| word.to_le_bytes()).collect()
}

#[test]
fn a_frame_takes_the_outputs_of_every_part_in_the_order_written() {
    let mut frame = OutputFrame::new(&set(vec![8..10, 1..2, 4..6]));
    // Two parts: nodes 0..5 and 5..10, each output 100 + its node.
    frame.fill(0, &bytes(&[100, 101, 102, 103, 104]));
    frame.fill(5, &bytes(&[105, 106, 107, 108, 109]));
    let sent: Value = serde_json::from_str(&frame.to_text(7)).expect("JSON");
    assert_eq!(
        sent,
        json!({"type": "outputs", "tick": 7, "outputs": [108, 109, 101, 104, 105]})
    );
}

#[test]
fn signals_to_inputs_are_taken() {
    let inputs = set(vec![0..4, 10..11]);
    let taken = parse_signals(r#"{"signals": [[3, 1, -5], [10, 0, 7]]}"#, &inputs, 2);
    assert_eq!(
        taken.expect("signals"),
        vec![
            LiveSignal {
                node: 3,
                channel: 1,
                amount: -5
            },
            LiveSignal {
                node: 10,
                channel: 0,
                amount: 7
            },
        ]
    );
    assert_eq!(
        parse_signals(r#"{"signals": []}"#, &inputs, 2),
        Ok(Vec::new())
    );
}

#[test]
fn a_message_the_run_cannot_take_says_why() {
    let inputs = set(vec![Range { start: 0, end: 4 }]);
    let refused = [
        ("signals", "not JSON"),
        ("{}", "a message is"),
        (r#"{"signals": [[1, 0]]}"#, "signal 0: a message is"),
        (
            r#"{"signals": [[1, 0, 1], [4, 0, 1]]}"#,
            "signal 1: neuron 4 is not one of the inputs",
        ),
        (r#"{"signals": [[-1, 0, 1]]}"#, "a neuron is an index"),
        (r#"{"signals": [[1, 2, 1]]}"#, "channels are 0 to 1"),
        (r#"{"signals": [[1, 0, 2147483648]]}"#, "32-bit integer"),
        (r#"{"signals": [[1, 0, 1.5]]}"#, "32-bit integer"),
    ];
    for (text, says) in refused {
        let reason = parse_signals(text, &inputs, 2).expect_err(text);
        assert!(reason.contains(says), "{text}: {reason}");
    }
    let none = parse_signals(r#"{"signals": []}"#, &NodeSet::default(), 2).expect_err("none");
    assert!(none.contains("names no inputs"), "{none}");
}

#[test]
fn hello_names_the_network_and_its_neurons() {
    let live = LiveIo {
        inputs: set(vec![Range { start: 0, end: 4 }]),
        outputs: set(vec![9..10, 2..3]),
        socket: "127.0.0.1:0".parse().expect("an address"),
    };
    let said: Value = serde_json::from_str(&hello(0xabc, 12, 1, &live)).expect("JSON");
    assert_eq!(
        said,
        json!({"type": "hello", "network": "0000000000000abc", "tick": 12, "channels": 1,
               "inputs": [[0, 4]], "outputs": [[9, 10], [2, 3]]})
    );
    let error: Value = serde_json::from_str(&error_reply("no")).expect("JSON");
    assert_eq!(error, json!({"type": "error", "error": "no"}));
}
