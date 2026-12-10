import type { ByteInspectorState } from './byteInspectorSlice.types';

type WithByteInspector = { byteInspector: ByteInspectorState };

export const selectByteInspector = (state: WithByteInspector) => state.byteInspector;
