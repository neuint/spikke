import { store } from '@core';
import { StrictMode } from 'react';
import { createRoot } from 'react-dom/client';
import { Provider } from 'react-redux';
import { HashRouter } from 'react-router-dom';
import { AppRoutes } from '../../routing';
import './App.css';

// A hash router: `spikke monitor` serves one page, and the token stays in the query string.
const App = () => (
  <StrictMode>
    <Provider store={store}>
      <HashRouter>
        <AppRoutes />
      </HashRouter>
    </Provider>
  </StrictMode>
);

const root = document.getElementById('root');
if (root) createRoot(root).render(<App />);
