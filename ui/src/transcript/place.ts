// What the address names within the view: whose conversation it is.
//
// | Address | Whose |
// |---|---|
// | `/ui/transcript/<session>` | the session's |
// | `/ui/transcript/<session>/<agent>` | that of an in-session worker of the session |
//
// Any page may link to such an address. So a name that has not the form of an id names nothing: the view
// says so, asks the API nothing of it and repeats none of it (`isId`).

import type { AgentId, SessionId } from "../api/generated.ts";
import { isId } from "../shell/address.ts";

/** Whose conversation. */
export interface Whose {
  session: SessionId;
  /** The in-session worker whose own conversation it is, or `null` for the session's. */
  agent: AgentId | null;
}

/** What the names of the address say, or `null` where they name no conversation. */
export function whoseOf(names: readonly string[]): Whose | null {
  const [session, agent, ...more] = names;
  if (session === undefined || more.length > 0 || !names.every(isId)) return null;
  return { session, agent: agent ?? null };
}

/** The names of the address of a conversation. */
export function namesOf(whose: Whose): string[] {
  return whose.agent === null ? [whose.session] : [whose.session, whose.agent];
}
