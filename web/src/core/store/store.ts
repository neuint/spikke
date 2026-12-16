import { byteInspectorSlice } from '@features/byteInspector/store';
import { changeGlowSlice } from '@features/changeGlow/store';
import { spaceViewSlice } from '@features/spaceView/store';
import { wordViewSlice } from '@features/wordView/store';
import { configureStore } from '@reduxjs/toolkit';
import { monitorApi } from '../api';
import { selectionSlice } from './selection';

// The store is the one place in core that knows the feature slices: it has to list every reducer.
export const createStore = () =>
  configureStore({
    reducer: {
      [selectionSlice.name]: selectionSlice.reducer,
      [byteInspectorSlice.name]: byteInspectorSlice.reducer,
      [changeGlowSlice.name]: changeGlowSlice.reducer,
      [spaceViewSlice.name]: spaceViewSlice.reducer,
      [wordViewSlice.name]: wordViewSlice.reducer,
      [monitorApi.reducerPath]: monitorApi.reducer,
    },
    middleware: getDefaultMiddleware => getDefaultMiddleware().concat(monitorApi.middleware),
  });

export const store = createStore();
