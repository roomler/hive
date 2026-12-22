// What the address names within the tab: the run that is drawn, and the card that is open beside
// it. The shell keeps the names after the tab on a change of projects and drops them on a change of
// tab (`Address.within` of [`../../shell/address.ts`]). So a run and an open card are kept as a
// bookmark, a reload opens them again, and going back closes a card that was opened.
//
// | Address | Place |
// |---|---|
// | `/ui/graph` | no run: the list of runs to pick from |
// | `/ui/graph/<run>` | the run, no card open |
// | `/ui/graph/<run>/<card>` | the run, with the card of that id open |
//
// A name more is no place of this tab: the address reads as the run with no card open. A first name
// that has not the form of an id names no run: the tab says so and lists the runs, asks the API
// nothing of it, and repeats none of it, since any page may write the address (`isId`).

import type { RunId } from "../../api/generated.ts";
import { isId } from "../../shell/address.ts";

/** The place within the tab. */
export interface GraphPlace {
  /** The run that is drawn, or `null` for the list of runs. */
  run: RunId | null;
  /** The id of the open card: an agent, or a card of another kind (`./kinds.ts`). */
  card: string | null;
  /** Whether the address names something that is no run. */
  unknown?: true;
}

/** What the names of the address say. */
export function placeOf(names: readonly string[]): GraphPlace {
  const [run, card, ...more] = names;
  if (run === undefined) return { run: null, card: null };
  if (!isId(run)) return { run: null, card: null, unknown: true };
  return { run, card: card === undefined || more.length > 0 ? null : card };
}

/** The names of the address of a place. */
export function namesOf(place: GraphPlace): string[] {
  if (place.run === null) return [];
  return place.card === null ? [place.run] : [place.run, place.card];
}
