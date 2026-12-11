/**
 * The text of a failed request: the monitor answers errors as `{ "error": "…" }`; anything else
 * (no connection, a crashed server) gets a general sentence.
 */
export function errorMessage(error: unknown): string | null {
  if (!error) return null;
  if (typeof error === 'object') {
    const data = (error as { data?: unknown }).data;
    if (typeof data === 'object' && data !== null) {
      const message = (data as { error?: unknown }).error;
      if (typeof message === 'string') return message;
    }
    if (typeof data === 'string' && data) return data;
  }
  return 'The monitor did not answer.';
}
