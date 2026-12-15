//! Tests of `yaml`.

use super::*;

/// The entry under `key` of a map.
fn entry_of<'a>(node: &'a Node, key: &str) -> &'a Entry {
    let Value::Map(entries) = &node.value else {
        panic!("not a map: {node:?}");
    };
    entries
        .iter()
        .find(|entry| entry.key == key)
        .unwrap_or_else(|| panic!("no key '{key}' in {node:?}"))
}

/// The text under `key` of a map.
fn text_of<'a>(node: &'a Node, key: &str) -> &'a str {
    let entry = entry_of(node, key);
    let Value::Text(text) = &entry.value.value else {
        panic!("'{key}' is not a text: {entry:?}");
    };
    text
}

#[test]
fn scalars_are_the_text_written() {
    let text = concat!(
        "network: 1e5\n",
        "name: 01\n",
        "id: \"5f3a\"\n",
        "address: 10.0.0.1:7701\n",
        "n: 0x1F\n",
        "none:\n",
        "yes: no\n",
        "quoted: '0010'\n",
        "size: 48G   # a comment\n",
    );
    let node = parse(text).unwrap();
    let written = [
        ("network", "1e5"),
        ("name", "01"),
        ("id", "5f3a"),
        ("address", "10.0.0.1:7701"),
        ("n", "0x1F"),
        ("none", ""),
        ("yes", "no"),
        ("quoted", "0010"),
        ("size", "48G"),
    ];
    for (key, text) in written {
        assert_eq!(text_of(&node, key), text, "{key}");
    }
    // The keys come in the order written, each with its line.
    let Value::Map(entries) = &node.value else {
        panic!("not a map");
    };
    let lines: Vec<(&str, usize)> = entries
        .iter()
        .map(|entry| (entry.key.as_str(), entry.line))
        .collect();
    assert_eq!(lines[..3], [("network", 1), ("name", 2), ("id", 3)]);
    assert_eq!(lines[8], ("size", 9));
}

#[test]
fn lists_maps_and_their_lines() {
    let text = "# a comment\nshards:\n  - neurons: 5\n  - {}\n  -\nsetup: [a.wesl, b.wesl]\n";
    let node = parse(text).unwrap();
    let shards = entry_of(&node, "shards");
    assert_eq!(shards.line, 2);
    let Value::List(items) = &shards.value.value else {
        panic!("shards is not a list: {shards:?}");
    };
    assert_eq!(items.len(), 3);
    assert_eq!((items[0].line, items[1].line), (3, 4));
    assert_eq!(text_of(&items[0], "neurons"), "5");
    assert_eq!(entry_of(&items[0], "neurons").line, 3);
    assert_eq!(items[1].value, Value::Map(Vec::new()));
    // An entry with nothing after its dash is an empty text.
    assert_eq!(items[2].value, Value::Text(String::new()));
    let setup = entry_of(&node, "setup");
    assert_eq!(setup.line, 6);
    let Value::List(files) = &setup.value.value else {
        panic!("setup is not a list: {setup:?}");
    };
    let names: Vec<&Value> = files.iter().map(|file| &file.value).collect();
    assert_eq!(
        names,
        [
            &Value::Text("a.wesl".to_string()),
            &Value::Text("b.wesl".to_string())
        ]
    );
}

#[test]
fn what_a_network_file_does_not_use_is_refused_with_its_line() {
    let deep: String = format!("a: {}1{}\n", "[".repeat(40), "]".repeat(40));
    let refused: [(&str, &str, &str); 8] = [
        ("a: &x 1\nb: *x\n", "line 1", "anchor"),
        ("a: 1\nb: *x\n", "line 2", ""),
        ("a: !!int 1\n", "line 1", "tag"),
        ("a: 1\n---\nb: 2\n", "line 2", "one YAML document"),
        (
            "a: 1\nb: 2\na: 3\n",
            "line 3",
            "given twice (first on line 1)",
        ),
        ("a: [1\n", "line", ""),
        ("? [x]\n: 1\n", "line 1", "key"),
        (&deep, "line 1", "nested"),
    ];
    for (text, line, says) in refused {
        let err = parse(text).unwrap_err().to_string();
        assert!(err.contains(line) && err.contains(says), "{text:?}: {err}");
    }
}

#[test]
fn files_from_other_editors_read_the_same() {
    let unix = parse("space: 4x4\nedges: 2\nshards:\n  - neurons: 9\n").unwrap();
    // Windows line endings give the same values on the same lines.
    let windows = parse("space: 4x4\r\nedges: 2\r\nshards:\r\n  - neurons: 9\r\n").unwrap();
    assert_eq!(windows, unix);
    assert_eq!(text_of(&windows, "space"), "4x4");
    // A byte order mark at the start is not part of the first key.
    let marked = parse("\u{feff}space: 4x4\nedges: 2\nshards:\n  - neurons: 9\n").unwrap();
    assert_eq!(text_of(&marked, "space"), "4x4");
    // A file without a line break at its end.
    assert_eq!(text_of(&parse("space: 4x4").unwrap(), "space"), "4x4");
    // An empty file, one of comments only and an empty document are an empty map.
    for nothing in ["", "\n\n", "# nothing\n", "---\n", "--- # nothing\n...\n"] {
        assert_eq!(
            parse(nothing).unwrap().value,
            Value::Map(Vec::new()),
            "{nothing:?}"
        );
    }
    // A tab can't indent YAML: an error with its line, not a panic.
    let err = parse("shards:\n\t- neurons: 5\n").unwrap_err().to_string();
    assert!(err.contains("line 2"), "{err}");
    // Bytes that aren't a value at all.
    for junk in [
        "\u{0}\u{1}\u{2}",
        "{{{{",
        "- a\nb: 1\n",
        "a: b: c\n",
        "\"open\n",
    ] {
        assert!(
            parse(junk).unwrap_err().to_string().contains("line"),
            "{junk:?}"
        );
    }
}
