// Find in a run: the cards whose words hold every word of the text. A word of the text matches a
// part of a word of the card, whatever its case, so `finish g10` finds the worker named finish in
// its tenth generation. Find reads the words of every card of the tree, those in a folded subtree
// too, in the order of the tree; going to a match unfolds the cards above it (`./tree.ts`, `above`).
// The words of a card are those it shows (`./card.ts`, `wordsOf`), so find never matches a word
// that the person cannot read on the card.

import { above, type CardTree } from "./tree.ts";

/** What a find matched. */
export interface Found {
  /** The cards matched, in the order of the tree. */
  cards: string[];
  /** The count in words, `3 of 16 cards`, or nothing where no text is given. */
  said: string;
}

/** The words of `text`, in lower case. */
function wordsIn(text: string): string[] {
  return text
    .toLowerCase()
    .split(/\s+/)
    .filter((word) => word !== "");
}

/** The cards of `order` whose `words` hold every word of `text`. */
export function find(text: string, words: ReadonlyMap<string, readonly string[]>, order: readonly string[]): Found {
  const asked = wordsIn(text);
  if (asked.length === 0) return { cards: [], said: "" };
  const cards = order.filter((card) => {
    const own = (words.get(card) ?? []).flatMap(wordsIn);
    return asked.every((word) => own.some((one) => one.includes(word)));
  });
  return { cards, said: `${cards.length} of ${order.length} card${order.length === 1 ? "" : "s"}` };
}

/** The match after `from` in `order`, the order of the tree: the first after the last, and the first
 * where `from` is none or stands in no place of the order; `null` where nothing matched. */
export function next(found: Found, from: string | null, order: readonly string[]): string | null {
  if (found.cards.length === 0) return null;
  const place = from === null ? -1 : order.indexOf(from);
  if (place === -1) return found.cards[0]!;
  return found.cards.find((card) => order.indexOf(card) > place) ?? found.cards[0]!;
}

/** Where going to the next match from `from` leads: the card, and the cards above it to unfold so
 * that it is shown; `null` where nothing matched. */
export function going(found: Found, from: string | null, tree: CardTree): { card: string; unfold: string[] } | null {
  const card = next(found, from, tree.order);
  return card === null ? null : { card, unfold: above(tree, card) };
}
