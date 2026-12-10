/** Bytes of one second, counted in the replica's network layer. */
export type TrafficSample = {
  second: number;
  inBytes: number;
  outBytes: number;
};

export type PeerTraffic = {
  name: string;
  where: string;
  inBytes: number;
  outBytes: number;
  lastHeardMs: number;
};

export type Traffic = {
  samples: TrafficSample[];
  peers: PeerTraffic[];
};
