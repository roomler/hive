// What a launch from the page became where a budget lowered its tier, in the words that `hive steer launch` says after
// the yes (`crates/hive-tui/src/actions/start/became.rs`). The form names the tier that the person gave or leaves it to the
// rules, and the answer to the launch says nothing of it. The log does: the decision of the router is written with the
// launch, so it stands there as soon as the event that records the launch does.
//
// The page goes to the conversation of the new session as soon as the daemon knows it, so the line is held for the page
// and stands over the field there (`../talk/Launched.vue`), and beside the launch in the Cockpit (`New.vue`), until the
// person puts it away.

import { type ShallowRef, shallowRef } from "vue";

import type { Api } from "../../../../api/client.ts";
import type { Chosen, EventPage, SessionId } from "../../../../api/generated.ts";
import { visible } from "../../../../shell/visible.ts";
import { type Given, inTime } from "../follow.ts";

const DECIDED = "placement.decided";
/** How many decisions are read: that of the launch is the first of a router that is on. */
const MOST = 100;

/** A model or an effort as the harness reported it. The log holds each sign outside the plain ones as `%XX`. */
function reported(stored: string): string {
  try {
    return visible(decodeURIComponent(stored));
  } catch {
    return visible(stored);
  }
}

/** What is said of the launch of `session` by its decisions, or `null` where no budget lowered its tier. A decision in
 * shadow changes nothing, and one after the first of the others is of a worker of the session. */
export function loweredOf(session: SessionId, { items }: Pick<EventPage, "items">): string | null {
  for (const item of items) {
    if (item.state !== "read" || item.event.kind !== DECIDED || item.event.data.level === "shadow") continue;
    const { model, effort, tier, reason } = item.event.data.placement as Chosen;
    if (reason.downgraded_from == null) return null;
    const runs = `the model ${reported(model)}${effort == null ? "" : ` at the effort ${reported(effort)}`}`;
    return `A budget lowered it from ${reason.downgraded_from} to ${tier}: it runs on ${runs}. hive why ${session} names the budget.`;
  }
  return null;
}

/** What is said where the daemon did not say what the router decided. */
export const notTold = (session: SessionId): string => `It is not known whether a budget lowered the tier. hive why ${session} says what the session runs on.`;

/** The lines of the launches of a page, by their sessions. */
export class Lowered {
  readonly lines: ShallowRef<ReadonlyMap<SessionId, string>> = shallowRef(new Map());
  readonly #given: Pick<Given, "api" | "clock">;

  constructor(given: Pick<Given, "api" | "clock">) {
    this.#given = given;
  }

  /** Asks once what the router decided for the launch of `session`. */
  async reads(session: SessionId): Promise<void> {
    const { api, clock } = this.#given;
    let line: string | null;
    try {
      line = loweredOf(session, await inTime(clock, api.get("events.list", { query: { session, kind: [DECIDED], limit: MOST } })));
    } catch {
      line = notTold(session);
    }
    if (line !== null) this.lines.value = new Map(this.lines.value).set(session, line);
  }

  /** The person read it. */
  putAway(session: SessionId): void {
    const lines = new Map(this.lines.value);
    if (lines.delete(session)) this.lines.value = lines;
  }
}

/** The lines of each shell. */
const OF = new WeakMap<object, Lowered>();

/** The lines of the page under `shell`. */
export function loweredIn(shell: Pick<Given, "clock"> & { api: Pick<Api, "command" | "get"> }): Lowered {
  let lowered = OF.get(shell.api);
  if (lowered === undefined) OF.set(shell.api, (lowered = new Lowered(shell)));
  return lowered;
}
