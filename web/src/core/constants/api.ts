/**
 * Where the answers come from, set by `PUBLIC_MONITOR_URL`:
 * - empty: the server that served this page. That is the production build inside `spikke monitor`.
 * - `mock`: generated example data, no monitor needed. The default of `npm start` and the tests.
 * - a URL such as `http://127.0.0.1:7700`: that monitor, started with `--dev-origin`.
 */
const SETTING: string = import.meta.env.PUBLIC_MONITOR_URL ?? '';

/** Whether the page shows generated example data instead of a monitor's answers. */
export const USES_EXAMPLE_DATA = SETTING === 'mock';

/** Address of the monitor; empty for the page's own server. */
export const MONITOR_URL: string = USES_EXAMPLE_DATA ? '' : SETTING.replace(/\/+$/, '');

/** The largest byte range one request may ask for; the monitor enforces the same limit. */
export const MAX_BYTES_PER_REQUEST = 1024 * 1024;
