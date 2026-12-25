// Whether a session takes a prompt from its conversation, and what stands in the place of the field where it
// does not. The daemon decides, and refuses what it does not take. What is said here is what the page knows
// before anything is sent. That the setting steer is off is known from no answer but the refusal of a command.

import type { EventPage, SessionView } from "../../../../api/generated.ts";
import type { Known } from "../../../../transcript/now/follow.ts";
import type { Whose } from "../../../../transcript/place.ts";

/** Who started a session. */
export type StartedBy = "hive" | "hand";

export const ENDED = "The session ended, so it takes no prompt.";
export const LOST = "Its node no longer reports this session, so it takes no prompt.";
export const BY_HAND = "You started this session yourself, so Hive only reads it. Write to it in its own terminal.";
export const WORKER = "This is a worker inside another session, and takes no prompt of its own. Write to its session.";
export const NOT_KNOWN = "Hive does not know yet where this session stands.";

/** Whether the session is over. */
export function isOver(view: SessionView): boolean {
  return view.session.end != null || view.state === "ended";
}

/** Whether a turn of the session runs, so that a prompt waits in the harness until it gets to it. */
export function inTurn(view: SessionView): boolean {
  return !isOver(view) && (view.state === "running" || view.state === "waiting" || view.state === "compacting");
}

/** Why the conversation takes no prompt, or `null` where it takes one. `by` is who started the session, or `null`
 * where the page does not know: then the daemon says it. */
export function closedOf(whose: Whose, known: Known | null, by: StartedBy | null): string | null {
  if (whose.agent !== null) return WORKER;
  if (known === null) return NOT_KNOWN;
  if (isOver(known.session)) return ENDED;
  if (known.session.state === "lost") return LOST;
  return by === "hand" ? BY_HAND : null;
}

/** Whether a session may be one that the person started: Hive observed its placement and did not choose it. One that
 * Hive launched may be observed as well, so its log decides (`startedBy`). */
export function mayBeByHand(view: SessionView): boolean {
  return view.session.placement?.kind === "observed";
}

/** How many events of a session are read from its start. Hive writes `session.launched` in one append with the
 * start of what it launches, so it stands among the first. */
export const FIRST_EVENTS = 50;

/** Who started a session, by the first events of its log, or `null` where one of them does not read. */
export function startedBy(page: Pick<EventPage, "items">): StartedBy | null {
  if (page.items.some((item) => item.state === "read" && item.event.kind === "session.launched")) return "hive";
  return page.items.every((item) => item.state === "read") ? "hand" : null;
}
