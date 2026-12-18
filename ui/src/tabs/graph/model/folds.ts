// The folds of each run, kept for the life of the page: the first drawing of a run folds what
// `foldedAtFirst` gives, and from then on only the person folds and unfolds, so that no live update
// and no return to the run folds what the person opened.

import { type CardTree, foldedAtFirst } from "./tree.ts";

/** The folds of the runs drawn so far in this page, by the id of the run. */
export class Folds {
  private readonly runs = new Map<string, ReadonlySet<string>>();

  /** The folds of the run of `tree`: those kept, else those of its first drawing, kept from now. */
  of(tree: CardTree): ReadonlySet<string> {
    const run = tree.run.run.id;
    const kept = this.runs.get(run);
    if (kept !== undefined) return kept;
    const first = foldedAtFirst(tree);
    this.runs.set(run, first);
    return first;
  }

  /** Folds the card of `run`, or unfolds it where it is folded, and gives the folds of the run. */
  toggle(run: string, card: string): ReadonlySet<string> {
    const next = new Set(this.runs.get(run) ?? []);
    if (!next.delete(card)) next.add(card);
    this.runs.set(run, next);
    return next;
  }

  /** Unfolds `cards` of `run`, those above a card that find goes to, and gives the folds of the run. */
  unfold(run: string, cards: readonly string[]): ReadonlySet<string> {
    const next = new Set(this.runs.get(run) ?? []);
    for (const card of cards) next.delete(card);
    this.runs.set(run, next);
    return next;
  }
}

/** The folds of this page. */
export const folds = new Folds();
