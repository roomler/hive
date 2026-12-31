// What Hive knows of the session while its harness writes nothing: what runs in it now and since when.
// It is from the log of events alone and stands outside the conversation, and no line of it is made up.
//
// The name of a tool is the harness's, and a tool of an MCP server is named by whoever wrote that
// server. So it is no part of the sentence: the page draws it in a box of its own, as a text of the
// conversation.

import type { AgentView, SessionView } from "../../api/generated.ts";
import { waitsForPerson } from "../../shell/words.ts";
import type { Call } from "./calls.ts";

/** A sentence, and the tools that run, each with the time since when. */
export interface Now {
  /** The sentence before the tools, or alone. */
  words: string;
  /** Since when, in milliseconds since 1970, or `null` where the sentence says no time. */
  since: number | null;
  tools: Call[];
  /** How many tools more run than `tools` names. */
  more: number;
}

/** The most tools that are named. */
export const TOOLS_MOST = 3;

/** Where a session or an in-session worker of it stands, in a word or two for the head of the page, with the
 * time of it: since when, or when it ended. `null` where Hive does not know. */
export function stateOf(session: SessionView, worker: AgentView | null): { words: string; at: string | null; over: boolean } | null {
  const said = (words: string, at: string | null, over = false) => ({ words, at, over });
  if (worker?.agent.end != null) return said("ended", worker.agent.end.at, true);
  if (session.session.end != null || session.state === "ended") return said("ended", session.session.end?.at ?? session.since, true);
  if (session.state === "lost") return said("not heard of", session.since);
  if (worker !== null) return said("works", worker.started_at ?? null);
  if (waitsForPerson(session)) return said("waits for you", session.since);
  switch (session.state) {
    case "starting":
      return said("starts", session.since);
    case "running":
    case "compacting":
      return said("in a turn", session.since);
    case "idle":
      return said("idle", session.since);
    default:
      return null;
  }
}

/** What runs in a session, or in an in-session worker of it. `worker` is the worker whose conversation it
 * is, or `null` for the agent's own. `running` is `null` where it is not known which tools run, and then no word says that none does. */
export function nowOf(session: SessionView, worker: AgentView | null, running: readonly Call[] | null): Now {
  const said = (words: string, since: string | null): Now => ({ words, since: since === null ? null : Date.parse(since), tools: [], more: 0 });
  if (worker?.agent.end != null) return said("The worker ended", worker.agent.end.at);
  if (session.session.end != null || session.state === "ended") return said("The session ended", session.session.end?.at ?? session.since);
  if (session.state === "lost") return said("Hive no longer hears of the session", session.since);
  if (worker === null && waitsForPerson(session)) return said("The session waits for you", session.since);
  // The turn of the host may be done while its worker works on.
  if (running !== null && running.length > 0 && (worker !== null || session.state !== "idle")) {
    const tools = running.slice(0, TOOLS_MOST);
    return { words: running.length === 1 ? "A tool runs" : `${running.length} tools run`, since: null, tools, more: running.length - tools.length };
  }
  if (worker !== null) return said(running === null ? "The worker runs" : "The worker runs, and none of its tools does", null);
  switch (session.state) {
    case "starting":
      return said("The session starts", session.since);
    case "running":
      return said(running === null ? "The agent works" : "The agent works, and no tool runs", session.since);
    case "compacting":
      return said("The harness makes the context shorter", session.since);
    case "idle":
      return said(session.idle_for === "workers" ? "The turn is done, and the agent waits for its workers" : "The turn is done", session.since);
    default:
      return said("Hive does not know what the session does", null);
  }
}
