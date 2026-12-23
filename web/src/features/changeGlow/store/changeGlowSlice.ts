import { createSlice, type PayloadAction } from '@reduxjs/toolkit';
import { EDGE_INFO_BYTES_SHOWN, NODE_INFO_BYTES_SHOWN } from '../constants';
import type { ChangeGlowState } from './changeGlowSlice.types';

const range = (count: number) => Array.from({ length: count }, (_, byte) => byte);

const initialState: ChangeGlowState = {
  nodeBytes: range(NODE_INFO_BYTES_SHOWN),
  edgeBytes: range(EDGE_INFO_BYTES_SHOWN),
  to: true,
};

/** The bytes of `bytes` that a record of `count` info bytes has, sorted, without repeats. */
function valid(bytes: number[], count: number): number[] {
  const kept = bytes.filter(byte => Number.isInteger(byte) && byte >= 0 && byte < count);
  return [...new Set(kept)].sort((a, b) => a - b);
}

function toggled(bytes: number[], byte: number, count: number): number[] {
  if (!Number.isInteger(byte) || byte < 0 || byte >= count) return bytes;
  return bytes.includes(byte)
    ? bytes.filter(each => each !== byte)
    : valid([...bytes, byte], count);
}

export const changeGlowSlice = createSlice({
  name: 'changeGlow',
  initialState,
  reducers: {
    toggleNodeByte: (state, action: PayloadAction<number>) => {
      state.nodeBytes = toggled(state.nodeBytes, action.payload, NODE_INFO_BYTES_SHOWN);
    },
    toggleEdgeByte: (state, action: PayloadAction<number>) => {
      state.edgeBytes = toggled(state.edgeBytes, action.payload, EDGE_INFO_BYTES_SHOWN);
    },
    setNodeBytes: (state, action: PayloadAction<number[]>) => {
      state.nodeBytes = valid(action.payload, NODE_INFO_BYTES_SHOWN);
    },
    setEdgeBytes: (state, action: PayloadAction<number[]>) => {
      state.edgeBytes = valid(action.payload, EDGE_INFO_BYTES_SHOWN);
    },
    setTo: (state, action: PayloadAction<boolean>) => {
      state.to = action.payload;
    },
  },
});

export const { toggleNodeByte, toggleEdgeByte, setNodeBytes, setEdgeBytes, setTo } =
  changeGlowSlice.actions;
