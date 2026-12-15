import { errorMessage } from '../errorMessage';

describe('errorMessage', () => {
  it('is null without an error', () => {
    expect(errorMessage(undefined)).toBeNull();
  });

  it("reads the monitor's reason", () => {
    expect(errorMessage({ status: 404, data: { error: 'a graph file has no inboxes' } })).toBe(
      'a graph file has no inboxes',
    );
  });

  it('keeps a plain text answer', () => {
    expect(errorMessage({ status: 404, data: 'unknown path' })).toBe('unknown path');
  });

  it('says something when there is no reason', () => {
    expect(errorMessage({ status: 'FETCH_ERROR' })).toBe('The monitor did not answer.');
  });
});
