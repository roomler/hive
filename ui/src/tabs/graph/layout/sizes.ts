// The sizes of the drawing, in CSS pixels at a zoom of 1. A card has a fixed box by its kind, so
// that a figure that changes never changes a box: the words of a card are cut with the mark where
// they do not fit, a figure never (B16's D18, B17's D29), and a card holds its lines at any figure.
// The boxes are set from these numbers alone, by the canvas that draws them, and no style of a card
// sets a width or a height of its own.

/** The width of a card, where the drawing has the room. */
export const CARD_WIDTH = 264;
/** The least width of a card: a drawing narrower than a card and its indents narrows its indents
 * first, to none at the least, and then its cards down to this. The canvas offers no zoom at which
 * the width to lay out in is narrower than this and the margins, so at 320 pixels nothing leaves
 * the page (B17's D29). */
export const CARD_WIDTH_LEAST = 224;
/** The height of an agent card, which a folded card and a card of another kind have too. It holds
 * every line that an agent card can have, the note, the strip and the line of what its subtree
 * adds up to among them, inside the thicker border of the open card, which took 231.75 pixels in
 * Chromium (`tests/graph/ends/boxes.ends.ts`). */
export const AGENT_HEIGHT = 234;
/** The height of the run card, which takes the width of the drawing. It holds its six lines, the
 * state on a line of its own among them, inside the thicker border of the open card, which took
 * 149.2 pixels in each engine. */
export const RUN_HEIGHT = 152;
/** The room between two cards, across and down. */
export const GAP = 16;
/** How far each level of the tree stands in from the one above it. */
export const INDENT = 24;
/** The level from which the tree stands in no further: a deeper card says its level in words. */
export const INDENTED_DEPTH_MOST = 8;
/** The room around the drawing. */
export const MARGIN = 16;
