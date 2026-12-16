import { createSlice, type PayloadAction } from '@reduxjs/toolkit';
import { NEURON_INFO_BYTES_SHOWN, SYNAPSE_INFO_BYTES_SHOWN } from '../constants';
import type { ChangeGlowState } from './changeGlowSlice.types';

const range = (count: number) => Array.from({ length: count }, (_, byte) => byte);

const initialState: ChangeGlowState = {
  neuronBytes: range(NEURON_INFO_BYTES_SHOWN),
  synapseBytes: range(SYNAPSE_INFO_BYTES_SHOWN),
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
    toggleNeuronByte: (state, action: PayloadAction<number>) => {
      state.neuronBytes = toggled(state.neuronBytes, action.payload, NEURON_INFO_BYTES_SHOWN);
    },
    toggleSynapseByte: (state, action: PayloadAction<number>) => {
      state.synapseBytes = toggled(state.synapseBytes, action.payload, SYNAPSE_INFO_BYTES_SHOWN);
    },
    setNeuronBytes: (state, action: PayloadAction<number[]>) => {
      state.neuronBytes = valid(action.payload, NEURON_INFO_BYTES_SHOWN);
    },
    setSynapseBytes: (state, action: PayloadAction<number[]>) => {
      state.synapseBytes = valid(action.payload, SYNAPSE_INFO_BYTES_SHOWN);
    },
    setTo: (state, action: PayloadAction<boolean>) => {
      state.to = action.payload;
    },
  },
});

export const { toggleNeuronByte, toggleSynapseByte, setNeuronBytes, setSynapseBytes, setTo } =
  changeGlowSlice.actions;
