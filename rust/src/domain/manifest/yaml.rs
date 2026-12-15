//! A YAML file as the text written: maps, lists and scalars, each with the line it is on.
//!
//! A scalar is never read as a number, a boolean or a date here: the key it is under decides
//! what it is, so a network id `1e5` stays the text `1e5` and a replica named `01` stays `01`.
//! What a network file has no use for (anchors, aliases, tags, a second document) is refused
//! rather than followed, and every error names its line.

use saphyr_parser::{Event, Parser, StrInput, Tag};

use crate::platform::error;

/// How deep lists and maps may be nested: more than a network file ever is, and little enough
/// that no file makes the reader run out of stack.
const MAX_DEPTH: usize = 16;

/// A value of a YAML file and the line it starts on, counted from 1.
#[derive(Clone, Debug, PartialEq, Eq)]
pub(super) struct Node {
    pub(super) line: usize,
    pub(super) value: Value,
}

/// What a value is.
#[derive(Clone, Debug, PartialEq, Eq)]
pub(super) enum Value {
    /// A scalar as the text written: quotes removed, nothing guessed from it. A value left out
    /// is the empty text.
    Text(String),
    /// The items of a list, in order.
    List(Vec<Node>),
    /// The keys of a map in the order written, each once.
    Map(Vec<Entry>),
}

/// A key of a map, the line it is on, and its value.
#[derive(Clone, Debug, PartialEq, Eq)]
pub(super) struct Entry {
    pub(super) key: String,
    pub(super) line: usize,
    pub(super) value: Node,
}

/// Reads the one document of `text`. An empty file is an empty map.
pub(super) fn parse(text: &str) -> error::Result<Node> {
    let mut reader = Reader {
        parser: Parser::new_from_str(text),
    };
    let mut root = Node {
        line: 1,
        value: Value::Map(Vec::new()),
    };
    let mut documents: usize = 0;
    loop {
        let (event, line) = reader.next()?;
        match event {
            Event::StreamStart | Event::DocumentEnd => {}
            Event::StreamEnd => return Ok(root),
            Event::DocumentStart(_) => {
                documents += 1;
                if documents > 1 {
                    return Err(format!(
                        "line {line}: a network file is one YAML document, and another starts \
                         here"
                    )
                    .into());
                }
                let (event, line) = reader.next()?;
                let node = reader.node(event, line, 0)?;
                // A document of nothing, like a file of nothing, is a map without keys.
                if node.value != Value::Text(String::new()) {
                    root = node;
                }
            }
            _ => return Err(format!("line {line}: this is not the start of a value").into()),
        }
    }
}

/// The events of a file, read into values.
struct Reader<'text> {
    parser: Parser<'text, StrInput<'text>>,
}

impl<'text> Reader<'text> {
    /// The next event and the line it starts on.
    fn next(&mut self) -> error::Result<(Event<'text>, usize)> {
        match self.parser.next_event() {
            Some(Ok((event, span))) => Ok((event, span.start.line())),
            Some(Err(error)) => {
                Err(format!("line {}: {}", error.marker().line(), error.info()).into())
            }
            None => Err("line 1: the file ends in the middle of a value".into()),
        }
    }

    /// The value that starts with `event`, itself `depth` lists and maps deep.
    fn node(&mut self, event: Event<'text>, line: usize, depth: usize) -> error::Result<Node> {
        if depth > MAX_DEPTH {
            return Err(format!(
                "line {line}: lists and maps are nested more than {MAX_DEPTH} deep, which no \
                 network file is"
            )
            .into());
        }
        let value = match event {
            Event::Scalar(text, _, anchor, tag) => {
                plain(anchor, tag.as_deref(), line)?;
                Value::Text(text.into_owned())
            }
            Event::SequenceStart(anchor, tag) => {
                plain(anchor, tag.as_deref(), line)?;
                Value::List(self.list(depth)?)
            }
            Event::MappingStart(anchor, tag) => {
                plain(anchor, tag.as_deref(), line)?;
                Value::Map(self.map(depth)?)
            }
            Event::Alias(_) => {
                return Err(format!(
                    "line {line}: an alias (*name) is not used in a network file: write the \
                     value again"
                )
                .into());
            }
            _ => return Err(format!("line {line}: this is not a value").into()),
        };
        Ok(Node { line, value })
    }

    /// The items of a list whose start was read, up to its end.
    fn list(&mut self, depth: usize) -> error::Result<Vec<Node>> {
        let mut items: Vec<Node> = Vec::new();
        loop {
            let (event, line) = self.next()?;
            if matches!(event, Event::SequenceEnd) {
                return Ok(items);
            }
            items.push(self.node(event, line, depth + 1)?);
        }
    }

    /// The entries of a map whose start was read, up to its end.
    fn map(&mut self, depth: usize) -> error::Result<Vec<Entry>> {
        let mut entries: Vec<Entry> = Vec::new();
        loop {
            let (event, line) = self.next()?;
            let key: String = match event {
                Event::MappingEnd => return Ok(entries),
                Event::Scalar(key, _, anchor, tag) => {
                    plain(anchor, tag.as_deref(), line)?;
                    key.into_owned()
                }
                _ => {
                    return Err(
                        format!("line {line}: a key is one word, not a list or a map").into(),
                    );
                }
            };
            if let Some(first) = entries.iter().find(|entry| entry.key == key) {
                return Err(format!(
                    "line {line}: '{key}' is given twice (first on line {})",
                    first.line
                )
                .into());
            }
            let (event, at) = self.next()?;
            let value = self.node(event, at, depth + 1)?;
            entries.push(Entry { key, line, value });
        }
    }
}

/// Refuses a value with an anchor or a tag.
fn plain(anchor: usize, tag: Option<&Tag>, line: usize) -> error::Result<()> {
    // The parser numbers anchors from 1; 0 is a value without one.
    if anchor != 0 {
        return Err(format!(
            "line {line}: an anchor (&name) is not used in a network file: write the value \
             where it is needed"
        )
        .into());
    }
    if let Some(tag) = tag {
        return Err(format!(
            "line {line}: a tag ({tag}) is not used in a network file: the key decides what a \
             value is"
        )
        .into());
    }
    Ok(())
}

#[cfg(test)]
mod tests;
