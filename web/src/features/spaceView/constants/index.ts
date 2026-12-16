/**
 * A space too dense to tell its neurons apart is drawn as a cloud of at most this many of them,
 * spread over it; every neuron is drawn while there are at most this many in all.
 */
export const MAX_NEURONS_DRAWN = 4096;

/**
 * Zoomed in, the view draws every neuron in view one by one while there are at most this many:
 * more, even far enough apart, cover the screen in a block of dots (4096 of 2.4 pixels cover a
 * sixth of an 1100 × 460 view), and the cloud says more.
 */
export const MAX_NEURONS_SHOWN = 4096;

/**
 * Pixels between neighbouring neurons from which they are drawn one by one; closer, they are a
 * cloud.
 */
export const NEURON_SPACING = 6;

/**
 * The most neurons that glow at once: those that changed last. More would cover the space and
 * say less about where it changes.
 */
export const MAX_GLOWS_DRAWN = 300;

/** A click selects the nearest neuron within this many pixels. */
export const PICK_RADIUS = 14;

export const CANVAS_HEIGHT = 460;
