// The record layout. Must match rust/src/format.rs and rust/shaders/constants.wesl.
export const HEADER_BYTES = 80;
export const NODE_VERSION_BYTES = 1;
export const NODE_INFO_BYTES = 16;
export const NODE_BYTES = NODE_VERSION_BYTES + NODE_INFO_BYTES;
export const EDGE_VERSION_BYTES = 1;
export const EDGE_TO_BYTES = 10;
export const EDGE_INFO_BYTES = 5;
export const EDGE_BYTES = EDGE_VERSION_BYTES + EDGE_TO_BYTES + EDGE_INFO_BYTES;
export const INBOX_CHANNEL_BYTES = 4;
export const OUTPUT_BYTES = 4;
