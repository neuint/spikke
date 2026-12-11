/** What an event of a run is about (`Kind` in `rust/src/events.rs`). */
export enum EventKind {
  /** The run goes as it should: it started, wrote its file. */
  Run = 'run',
  /** A result taken from the group, a tick computed again, an answer left out. */
  Warning = 'warning',
  /** A replica joins or leaves, the manifest changes. */
  Members = 'members',
}
