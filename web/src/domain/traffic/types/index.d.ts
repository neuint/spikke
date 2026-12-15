/** Bytes of one second, counted in the replica's network layer. */
export type TrafficSample = {
  second: number;
  inBytes: number;
  outBytes: number;
};

/** What a replica exchanged with one other replica of its run in the last whole second. */
export type PeerTraffic = {
  name: string;
  /** The peer's address in the network file. */
  where: string;
  inBytes: number;
  outBytes: number;
  /** How long ago anything came from it; null when nothing has yet. */
  lastHeardMs: number | null;
};

export type Traffic = {
  samples: TrafficSample[];
  peers: PeerTraffic[];
};

/** Bytes of one minute. */
export type TrafficMinute = {
  /** Minutes since the Unix epoch. */
  minute: number;
  inBytes: number;
  outBytes: number;
};

/** The whole minutes since a replica first exchanged anything, a day of them at most. */
export type TrafficHistory = {
  minutes: TrafficMinute[];
};
