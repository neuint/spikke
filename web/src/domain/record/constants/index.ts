// The record layout. Must match rust/src/domain/format/ and rust/shaders/core/constants.wesl.
export const HEADER_BYTES = 360;
export const NODE_VERSION_BYTES = 1;
export const NODE_INFO_BYTES = 16;
export const NODE_BYTES = NODE_VERSION_BYTES + NODE_INFO_BYTES;
export const EDGE_VERSION_BYTES = 1;
// A synapse stores a coordinate of its target for each dimension the space uses, so its "to" and
// its record have no fixed size: see `edgeToBytes` and `edgeBytes` in utils/layout.
export const COORDINATE_BYTES = 2;
export const EDGE_INFO_BYTES = 5;
export const INBOX_CHANNEL_BYTES = 4;
export const OUTPUT_BYTES = 4;
