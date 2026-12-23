/**
 * A space too dense to tell its nodes apart is drawn as a cloud of at most this many of them,
 * spread over it; every node is drawn while there are at most this many in all.
 */
export const MAX_NODES_DRAWN = 4096;

/**
 * Zoomed in, the view draws every node in view one by one while there are at most this many:
 * more, even far enough apart, cover the screen in a block of dots (4096 of 2.4 pixels cover a
 * sixth of an 1100 × 460 view), and the cloud says more.
 */
export const MAX_NODES_SHOWN = 4096;

/**
 * Pixels between neighbouring nodes from which they are drawn one by one; closer, they are a
 * cloud.
 */
export const NODE_SPACING = 6;

/**
 * The most nodes that glow at once: those that changed last. More would cover the space and
 * say less about where it changes.
 */
export const MAX_GLOWS_DRAWN = 300;

/** A click selects the nearest node within this many pixels. */
export const PICK_RADIUS = 14;

export const CANVAS_HEIGHT = 460;
