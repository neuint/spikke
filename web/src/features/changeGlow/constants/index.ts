/** Info bytes of a node record the toggles offer: all of them. */
export const NEURON_INFO_BYTES_SHOWN = 16;

/** Info bytes of a synapse record the toggles offer: all of them. */
export const SYNAPSE_INFO_BYTES_SHOWN = 5;

/** How often the records are read again to find what changed. */
export const READ_EVERY_MS = 1000;

/** Networks of at most this many neurons are read whole; larger ones only where zoomed in. */
export const WATCH_ALL_NEURONS = 250_000;

/** The most requests one read of the neurons in view makes. */
export const MAX_WATCH_REQUESTS = 64;
