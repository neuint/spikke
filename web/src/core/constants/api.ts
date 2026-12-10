/** Address of `spikke monitor`. Empty means: answer from generated example data. */
export const MONITOR_URL: string = import.meta.env.PUBLIC_MONITOR_URL ?? '';

/** The largest byte range one request may ask for; the monitor enforces the same limit. */
export const MAX_BYTES_PER_REQUEST = 1024 * 1024;
