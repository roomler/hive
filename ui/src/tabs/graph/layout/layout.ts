// Where each card stands: a pure function of the tree, the cards shown and the width. No library
// lays the tree out, so the rules below hold whatever draws it.
//
// The drawing is an outline whose leaves are packed in rows:
//
// 1. The run card stands at the top and takes the width of the drawing.
// 2. The cards of level `d` stand in at `indent(width) * min(d, INDENTED_DEPTH_MOST)`. Under a
//    card stand its children shown, in the order of the tree. Children with no child shown are
//    packed into rows of as many cards as the width holds at their level, left to right. A child
//    with a child shown starts a row of its own, its subtree follows under it, and the next
//    children start a new row.
// 3. A line runs from each card with children shown down the left of its children, with a short
//    stroke to the first card of each row of them. That line says "started by"; the card number
//    says the order.
// 4. The drawing is never wider than the width that it is given while that width holds a card at
//    `CARD_WIDTH_LEAST` and the margins. The indent of a level is set by the width alone, so that
//    the deepest indented level fits: it narrows where the width is short, to none at the least,
//    and a card deeper than `INDENTED_DEPTH_MOST` says its level in words. So a run is read with no
//    scrolling sideways, at every zoom: the canvas lays out at its width divided by the zoom.
//
// What holds the layout still under live updates:
//
// - A box depends on the cards before it in the order of the tree, on whether it has children
//   shown, and on the width; on nothing else. A change of a figure, a state, a word or a finding
//   moves no box.
// - So an update moves no card before the first card that was added, taken away, folded or
//   opened, or that gained its first child shown, in the order of the tree. Siblings come by their
//   start, so a new agent comes after its siblings.
// - What does move is said by `moved`, and the canvas keeps the card under the person's eye where
//   it was.

import type { CardTree } from "../model/tree.ts";
import { AGENT_HEIGHT, CARD_WIDTH, CARD_WIDTH_LEAST, GAP, INDENT, INDENTED_DEPTH_MOST, MARGIN, RUN_HEIGHT } from "./sizes.ts";

/** Where one card stands, in pixels at a zoom of 1, from the top left of the drawing. */
export interface Box {
  id: string;
  x: number;
  y: number;
  width: number;
  height: number;
  /** Its level in the tree, 0 for the run card. */
  depth: number;
}

/** A line of the drawing: from a card with children shown down the left of them, as the points of
 * one path. */
export interface Line {
  /** The card that it starts from. */
  from: string;
  points: [number, number][];
}

/** The tree as it is drawn. */
export interface Drawing {
  /** The width that it was laid out in, and the height that it takes. */
  width: number;
  height: number;
  /** The run card first, then each card shown in the order of the tree. */
  boxes: Box[];
  lines: Line[];
}

/** The width of a card in a drawing of `width` pixels: `CARD_WIDTH` where the room allows, and
 * never less than `CARD_WIDTH_LEAST`. */
export function cardWidth(width: number): number {
  return Math.min(CARD_WIDTH, Math.max(CARD_WIDTH_LEAST, width - 2 * MARGIN));
}

/** How far each level stands in from the one above it in a drawing of `width` pixels: `INDENT`
 * where the deepest indented level fits beside a card, less where it does not, to none. */
export function indent(width: number): number {
  const room = width - 2 * MARGIN - cardWidth(width);
  return Math.max(0, Math.min(INDENT, Math.floor(room / INDENTED_DEPTH_MOST)));
}

/** The left of a card of level `depth`. */
function left(width: number, depth: number): number {
  return MARGIN + indent(width) * Math.min(depth, INDENTED_DEPTH_MOST);
}

/** How many cards of no child shown a row holds at a level, in a drawing of `width` pixels: one at
 * the least. */
export function columns(width: number, depth: number): number {
  const room = width - MARGIN - left(width, depth);
  return Math.max(1, Math.floor((room + GAP) / (cardWidth(width) + GAP)));
}

/** The drawing of the cards `shown`, in the order of the tree, in `width` pixels. The id of the
 * run card is the run's id. A card is drawn where it is in `shown`, and its children where they
 * are in `shown` too. */
export function layout(tree: CardTree, shown: readonly string[], width: number): Drawing {
  const drawn = new Set(shown);
  const card = cardWidth(width);
  const boxes: Box[] = [{ id: tree.run.run.id, x: MARGIN, y: MARGIN, width: Math.max(card, width - 2 * MARGIN), height: RUN_HEIGHT, depth: 0 }];
  const lines: Line[] = [];
  let y = MARGIN + RUN_HEIGHT + GAP;
  const childrenShown = (id: string | null): string[] => (id === null ? tree.roots : (tree.cards.get(id)?.children ?? [])).filter((child) => drawn.has(child));

  /** Lays out the children of `parent`, whose box is `above`, at `depth`. */
  const under = (parent: string | null, above: Box, depth: number): void => {
    const children = childrenShown(parent);
    if (children.length === 0) return;
    const x = left(width, depth);
    const most = columns(width, depth);
    const lineX = Math.max(above.x, x - Math.ceil(indent(width) / 2));
    const points: [number, number][] = [[lineX, above.y + above.height]];
    const stroke = (top: number): void => {
      const middle = top + AGENT_HEIGHT / 2;
      points.push([lineX, middle], [x, middle], [lineX, middle]);
    };
    let inRow = 0;
    let rowTop = y;
    for (const child of children) {
      const depthOf = tree.cards.get(child)?.depth ?? depth;
      if (childrenShown(child).length > 0) {
        stroke(y);
        const box = { id: child, x, y, width: card, height: AGENT_HEIGHT, depth: depthOf };
        boxes.push(box);
        y += AGENT_HEIGHT + GAP;
        inRow = 0;
        under(child, box, depth + 1);
        continue;
      }
      if (inRow === 0 || inRow === most) {
        rowTop = y;
        y += AGENT_HEIGHT + GAP;
        inRow = 0;
        stroke(rowTop);
      }
      boxes.push({ id: child, x: x + inRow * (card + GAP), y: rowTop, width: card, height: AGENT_HEIGHT, depth: depthOf });
      inRow += 1;
    }
    lines.push({ from: parent ?? tree.run.run.id, points: points.slice(0, -1) });
  };

  under(null, boxes[0]!, 1);
  return { width, height: y - GAP + MARGIN, boxes, lines };
}

/** The cards whose box differs between two drawings, or that one of them lacks: those of `after`
 * in its order, then those that only `before` has. */
export function moved(before: Drawing, after: Drawing): string[] {
  const was = new Map(before.boxes.map((box) => [box.id, box]));
  const is = new Set(after.boxes.map((box) => box.id));
  const ids = after.boxes
    .filter((box) => {
      const old = was.get(box.id);
      return old === undefined || old.x !== box.x || old.y !== box.y || old.width !== box.width || old.height !== box.height;
    })
    .map((box) => box.id);
  return [...ids, ...before.boxes.filter((box) => !is.has(box.id)).map((box) => box.id)];
}
