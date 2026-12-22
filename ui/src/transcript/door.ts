// Whose conversation an agent of a run opens, for the card of the agent and wherever else it stands.
//
// An agent opens the session that it is in, or its last one where it has ended. An in-session worker has
// no session of its own in most harnesses: its conversation stands beside that of the session which it was
// started in, which is that of the agent over it, the nearest that has one, at the time of its start.

import type { AgentId, RunTree, SessionView } from "../api/generated.ts";
import type { Whose } from "./place.ts";

/** Whether a click on a link is one that the page follows itself. With another button or a key held it is the
 * browser's, which opens the link in another tab or window. */
export function followed(event: Pick<MouseEvent, "button" | "ctrlKey" | "metaKey" | "shiftKey" | "altKey">): boolean {
  return event.button === 0 && !event.ctrlKey && !event.metaKey && !event.shiftKey && !event.altKey;
}

/** The last session of an agent that had started at `at`, or its first where none had, or `null` where it has
 * none. Without `at`, its last. */
function sessionAt(tree: Pick<RunTree, "sessions">, agent: AgentId, at: string | null): SessionView | null {
  const own = tree.sessions.filter((view) => view.session.agent === agent).sort((a, b) => a.session.generation - b.session.generation);
  const started = at === null ? own : own.filter((view) => Date.parse(view.session.started_at) <= Date.parse(at));
  return started.at(-1) ?? own[0] ?? null;
}

/** Whose conversation the agent opens, or `null` where the run holds no session of it. */
export function whoseOfAgent(tree: Pick<RunTree, "agents" | "sessions">, agent: AgentId): Whose | null {
  const own = sessionAt(tree, agent, null);
  if (own !== null) return { session: own.session.id, agent: null };
  const worker = tree.agents.find((view) => view.agent.id === agent);
  if (worker?.agent.hosting !== "in_session") return null;
  const seen = new Set([agent]);
  for (let above = worker.agent.parent ?? null; above !== null && !seen.has(above); ) {
    seen.add(above);
    const host = sessionAt(tree, above, worker.started_at ?? null);
    if (host !== null) return { session: host.session.id, agent };
    above = tree.agents.find((view) => view.agent.id === above)?.agent.parent ?? null;
  }
  return null;
}
