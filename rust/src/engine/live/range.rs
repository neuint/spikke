//! The bytes of a section that a request for whole records names, and the most one request
//! may ask for.

use std::ops::Range;

use crate::domain::format::{INBOX_VALUE_BYTES, NODE_BYTES, Shape};
use crate::engine::graph_file::Section;

/// The largest byte range one request may ask for (1 MiB), so a request can't make the monitor
/// allocate without bound.
pub const MAX_BYTES_PER_REQUEST: u64 = 1 << 20;

/// The bytes of `section` that `count` whole records from record `first` on take, in a file of
/// `shape`. Records past the end of the section are left out; more than
/// `MAX_BYTES_PER_REQUEST` is refused with the reason.
pub fn byte_range(
    shape: Shape,
    section: Section,
    first: u64,
    count: u64,
) -> Result<Range<u64>, String> {
    // A synapse record's size follows from the file's dimensions.
    let (records, record_bytes) = match section {
        Section::Nodes => (shape.nodes, NODE_BYTES),
        Section::Edges => (shape.nodes * shape.edges_per_node, shape.edge_bytes()),
        // One record is one node's inbox: a value for each channel.
        Section::Inboxes => (shape.nodes, u64::from(shape.channels) * INBOX_VALUE_BYTES),
        // The page doesn't show the lists yet, and no request names this section.
        Section::Targets => return Err("the synapseTarget section isn't served".to_string()),
    };
    let max_records = MAX_BYTES_PER_REQUEST / record_bytes;
    if count > max_records {
        return Err(format!(
            "at most {max_records} records of this section per request, got {count}"
        ));
    }
    let first = first.min(records);
    let count = count.min(records - first);
    Ok(first * record_bytes..(first + count) * record_bytes)
}
