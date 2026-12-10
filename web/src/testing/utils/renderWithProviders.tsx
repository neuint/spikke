import { createStore } from '@core';
import { render } from '@testing-library/react';
import type { ReactElement } from 'react';
import { Provider } from 'react-redux';
import { MemoryRouter } from 'react-router-dom';

/** Renders a component inside a fresh store and a router, as the app does. */
export function renderWithProviders(element: ReactElement) {
  const store = createStore();
  const result = render(
    <Provider store={store}>
      <MemoryRouter>{element}</MemoryRouter>
    </Provider>,
  );
  return { store, ...result };
}
