// What a key does in the tree of cards, as a pure function of the cards drawn, in the order of the
// tree, and the card in focus. The keys are those of a tree of WAI-ARIA, and none of them types a
// character, so the page keeps no shortcut of a single key (B17):
//
// - Up and Down go to the card before and after in the order of the tree;
// - Right unfolds a folded card, else goes to its first child;
// - Left folds a card that can fold and is open, else goes to its parent;
// - Home and End go to the first and the last card;
// - Enter opens the card in focus, and Escape closes the open card.

import type { Component } from "vue";

/** A card drawn, as the keys see it. */
export interface Item {
  id: string;
  /** The card it stands under, `null` for the run card. */
  parent: string | null;
  /** Whether a child of it is drawn. */
  children: boolean;
  /** Whether it is folded, or `null` where it cannot fold. */
  folded: boolean | null;
}

/** A card as the canvas draws it: the component that draws it, with its props. */
export interface CardEntry extends Item {
  component: Component;
  props: Record<string, unknown>;
  /** What a reader hears for the card in the tree. */
  label: string;
}

/** A key that the tree takes. */
export type TreeKey = "up" | "down" | "left" | "right" | "home" | "end" | "enter" | "escape";

/** What a key does: move the focus, fold or unfold a card, open a card or close the open one. */
export type Act = { focus: string } | { fold: string } | { open: string | null };

/** What `key` does with `focus` in focus among `items`, or `null` where it does nothing. With no
 * card in focus, a key that moves goes to the first card. */
export function act(key: TreeKey, focus: string | null, items: readonly Item[]): Act | null {
  if (items.length === 0) return null;
  if (key === "escape") return { open: null };
  const at = focus === null ? -1 : items.findIndex((item) => item.id === focus);
  const item = items[at];
  if (key === "home" || item === undefined) return key === "end" ? { focus: items[items.length - 1]!.id } : { focus: items[0]!.id };
  switch (key) {
    case "end":
      return { focus: items[items.length - 1]!.id };
    case "up":
      return at > 0 ? { focus: items[at - 1]!.id } : null;
    case "down":
      return at < items.length - 1 ? { focus: items[at + 1]!.id } : null;
    case "enter":
      return { open: item.id };
    case "right": {
      if (item.folded === true) return { fold: item.id };
      const child = item.children ? items.find((one) => one.parent === item.id) : undefined;
      return child === undefined ? null : { focus: child.id };
    }
    case "left":
      if (item.folded === false && item.children) return { fold: item.id };
      return item.parent === null ? null : { focus: item.parent };
  }
}
