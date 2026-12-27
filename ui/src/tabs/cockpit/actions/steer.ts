// The actions on one session, stop and pause: how a question names the session, and what the page
// says of a command. What is said of a command on an item of the inbox stands here too (`answer.ts`).
//
// Each is a command of the API with the person as its actor, as on the command line (`hive steer`)
// and in the terminal UI: `sessions.stop` and `sessions.interrupt`. Each asks once more before it is
// sent. What becomes of it is held by `commands.ts`, which outlives the row that it was asked in.

import { Refused } from "../../../api/client.ts";
import { plain } from "../model/page.ts";

/** An action on a session. */
export type Action = "stop" | "pause";

/** What a command does: an action on a session, the interrupt that the person asks for in its conversation, the
 * answer to an item of the inbox, or putting the item aside. An interrupt is the command of a pause, without a
 * question before it: the person has the turn in sight that it ends, and goes on with the next prompt. */
export type Deed = Action | "interrupt" | "answer" | "aside";

/** What became of a command. */
export type Stand =
  /** It is on its way. */
  | { at: "sending" }
  /** The daemon took it: the event that records it is kept. It acts on the session after that, so the page does
   * not say yet that the session stopped. Where a stop fails and the harness runs on, or the daemon cannot tell,
   * an item of the inbox says so, and so it does where an interrupt did not reach the session, or may not have. Any
   * other failure is said in the daemon's log alone. */
  | { at: "taken" }
  /** The daemon says that the session was given an answer, as `why` says. */
  | { at: "arrived"; why: string }
  /** An answer came too late, or nobody knows whether it did, as `why` says. */
  | { at: "late"; why: string }
  /** The daemon says that the session ended. */
  | { at: "ended" }
  /** The daemon says that it knows no such session. */
  | { at: "gone" }
  /** The session of a stop was asked for long enough, and did not end as far as the page knows, as `why`
   * says. */
  | { at: "still"; why: string }
  /** The daemon refused it, as `why` says in whole sentences. */
  | { at: "refused"; why: string }
  /** Whether the daemon took it is not known, as `why` says. */
  | { at: "unknown"; why: string };

/** Where a command stands that the person should look at. */
export const ALARMS: readonly Stand["at"][] = ["refused", "unknown", "still", "gone", "late"];

/** A session as its row names it. */
export interface Row {
  id: string;
  /** The number and the name of the agent. Needs you gives no number. */
  number?: number;
  name?: string;
  /** The path of its project and the name of its run. */
  run?: string;
  /** Its node, where the installation has more than one and the page knows it. */
  node?: string | null;
}

/** What the page knows of the node of a session that its row does not name: it asks whether the
 * installation has more than one, it has and the page does not know which one, or it has one alone. */
export type Where = "asking" | "lost" | "one";

/** The last eight characters of a session's id, which its row shows. The first ones are the time that it was
 * made at, which sessions that started together share. */
export const shortOf = (id: string): string => id.slice(-8);

/** What stands in the place of a node that the row does not name. */
const NODE: Record<Where, string> = { asking: "asking for it", lost: "not known to this page", one: "the only one" };

/** A name that an agent or a person gave, as text alone: nothing in it turns the words around it or
 * stands unseen. */
const named = (name: string): string => plain({ text: name, cut: false });

/** The same inside a sentence, between quotes that nothing in it closes, so that it does not read as
 * more words of Hive's. */
const quoted = (name: string): string => `"${named(name).replace(/["\p{Pi}\p{Pf}\u201e\u201a\u275b-\u275e\u301d-\u301f\uff02]/gu, "'")}"`;

/** What the question says of the session, each name behind its label and on a line of its own, so that
 * no name reads as another line or as words of Hive's. The line of the node always stands there, so that
 * what the page learns of it moves nothing below. */
export function namesOf(row: Row, where: Where): [label: string, name: string][] {
  const names: [string, string][] = [];
  if (row.name !== undefined) names.push(["agent", `${row.number === undefined ? "" : `#${row.number} `}${named(row.name)}`]);
  if (row.run !== undefined && row.run !== "") names.push(["run", named(row.run)]);
  names.push(["session", shortOf(row.id)]);
  names.push(["node", row.node != null ? named(row.node) : NODE[where]]);
  return names;
}

/** The agent and the run of a row, as a sentence names them. */
export function agentSaid(row: Omit<Row, "id">): string[] {
  const agent = row.name === undefined ? [] : [`${row.number === undefined ? "" : `#${row.number} `}${quoted(row.name)}`];
  const run = row.run === undefined || row.run === "" ? [] : [quoted(row.run)];
  return [...agent, ...run];
}

/** A session in one sentence, by the same names. */
export function whoSaid(row: Row, where: Where): string {
  const node = row.node != null ? [`node ${quoted(row.node)}`] : where === "lost" ? ["on a node that this page does not know"] : [];
  return [...agentSaid(row), `session ${shortOf(row.id)}`, ...node].join(", ");
}

/** What the person is asked before an action. */
export function questionOf(action: Action): string {
  return action === "stop"
    ? "Stop this session, with the processes that it started? A stop cannot be undone."
    : "Pause this session? Its turn is interrupted, and it waits for its next prompt.";
}

/** What the person judges before the answer, in one text: the question and every name in it. */
export function aboutOf(action: Action, names: readonly (readonly [string, string])[]): string {
  return JSON.stringify([questionOf(action), names]);
}

/** The words of each command: what it is, before the name of what it acts on, and as it is done. */
const WORDS: Record<Deed, { of: string; sending: string; taken: string; done: string; on: string }> = {
  stop: {
    of: "stop of",
    sending: "Sending the stop.",
    taken: "The stop is recorded, and the daemon now ends its processes. Where its harness runs on, or Hive cannot tell, Needs you says so after about a minute.",
    done: "stopped",
    on: "session",
  },
  pause: {
    of: "pause of",
    sending: "Sending the pause.",
    taken: "The pause is recorded, and the daemon now interrupts the turn. Where that does not reach the session, or may not have, Needs you says so.",
    done: "paused",
    on: "session",
  },
  interrupt: {
    of: "interrupt of",
    sending: "Sending the interrupt.",
    taken: "The interrupt is recorded, and the daemon now interrupts the turn. Where that does not reach the session, or may not have, Needs you says so.",
    done: "interrupted",
    on: "session",
  },
  answer: { of: "answer to", sending: "Sending the answer.", taken: "The answer is sent.", done: "answered", on: "item" },
  aside: { of: "putting aside of", sending: "Putting the item aside.", taken: "The item is put aside.", done: "put aside", on: "item" },
};

/** A command by what it is and what it acts on, inside a sentence. */
export function nameOf(deed: Deed, who: string): string {
  return `${WORDS[deed].of} ${who}`;
}

/** What a command is, at the start of a sentence, before the name of what it acts on. */
export function titleOf(deed: Deed): string {
  const { of } = WORDS[deed];
  return of.charAt(0).toUpperCase() + of.slice(1);
}

/** What is said of a stop once its session was asked for `minutes` long: `seen` is how many minutes after the
 * stop the daemon last answered about it, which was always that it did not end, or `null` where it never
 * did. */
export function openOf(minutes: number, seen: number | null): string {
  if (seen !== null && seen >= minutes) return `The session has not ended ${minutes} minutes later. Look at it.`;
  const after = seen === 0 ? "less than a minute" : seen === 1 ? "1 minute" : `${seen} minutes`;
  return seen !== null
    ? `The session had not ended ${after} after the stop, when the daemon last answered about it. Whether it ended since is not known. Look at it.`
    : `Whether the session ended is not known, since the daemon gave no answer about it for ${minutes} minutes. Look at it.`;
}

/** What the page says of a command. */
export function saidOf(deed: Deed, stand: Stand): string {
  switch (stand.at) {
    case "sending":
      return WORDS[deed].sending;
    case "taken":
      return WORDS[deed].taken;
    case "ended":
      // The end is recorded with a stop, before the daemon ended a process. After any other command the session
      // ended by itself.
      return deed === "stop"
        ? "The end of the session is recorded. Where its harness runs on, or Hive cannot tell, Needs you says so after about a minute."
        : "The session ended.";
    case "gone":
      return "The daemon no longer knows the session.";
    default:
      return stand.why;
  }
}

/** Whether a refusal says that nothing was done. It says so only to the first send: a command is sent a
 * second time where the first send brought no answer, and the daemon may have taken that one, whatever it says
 * to the second (`again`). It may have taken one that it answered with a failure of its own, too, but not one
 * that it had no room for (`busy`) or that it does not serve (`not_built`): those begin nothing. */
export function nothingDone(error: Refused): boolean {
  return !error.again && (error.status < 500 || error.problem?.error === "busy" || error.problem?.error === "not_built");
}

/** An id in words of the daemon. */
const ID = /\b[0-9a-f]{8}-[0-9a-f]{4}-/;

/** What is said of an answer that is not the first since the person read the item. */
export const CONFLICT = "This item was answered meanwhile. Open it again to read that answer before you give another.";

/** What is said beside an answer in the place of another one of which nobody knows whether the daemon took it. */
export const MAY_STAND = "The answer before it may stand then.";

/** What is said of one that came once the item waited no longer. */
export const TOO_LATE = "Your answer came too late: the item no longer waits, and one that was given before it stands. Look at the session.";

/** What became of a command that brought an error. `over` is the answer in whose place one was given. */
export function broke(deed: Deed, error: unknown, over?: { event: string | null }): Stand {
  const { done, on } = WORDS[deed];
  if (!(error instanceof Refused)) return { at: "unknown", why: `The daemon did not answer, so the ${on} may be ${done} all the same.` };
  const said = error.problem?.message ?? `The daemon answered ${error.status}.`;
  if (nothingDone(error)) {
    if (deed === "answer" && error.problem?.error === "command_conflict") return { at: "refused", why: `Not ${done}. ${CONFLICT}` };
    if (over === undefined) return { at: "refused", why: `Not ${done}. ${said}` };
    // The daemon names the answer in force by its id, which tells the person nothing.
    return { at: "refused", why: `Not ${done}. ${ID.test(said) ? TOO_LATE : `The answer before yours stands. ${said}`}` };
  }
  return { at: "unknown", why: `${said} The ${on} may be ${done} all the same${error.again ? ", since the command was sent before that and brought no answer" : ""}.` };
}
