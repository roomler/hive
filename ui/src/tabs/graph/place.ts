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
// A name more is no place of this tab: the address reads as the run with no card open.

import type { RunId } from "../../api/generated.ts";

/** The place within the tab. */
export interface GraphPlace {
  /** The run that is drawn, or `null` for the list of runs. */
  run: RunId | null;
  /** The id of the open card: an agent, or a card of another kind (`./kinds.ts`). */
  card: string | null;
}

/** What the names of the address say. */
export function placeOf(names: readonly string[]): GraphPlace {
  const [run, card, ...more] = names;
  if (run === undefined) return { run: null, card: null };
  return { run, card: card === undefined || more.length > 0 ? null : card };
}

/** The names of the address of a place. */
export function namesOf(place: GraphPlace): string[] {
  if (place.run === null) return [];
  return place.card === null ? [place.run] : [place.run, place.card];
}
