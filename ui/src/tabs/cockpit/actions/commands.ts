// What became of the commands on sessions, one for each session: the last one. It is held for the
// page and not for a row, since a stop that works takes the row of the session away, and a refusal may
// come after the row left. It stands until the person puts it away or asks another command of the same
// session, and two ends of it are read from the daemon:
//
// - a session that was to stop reads as ended once the daemon says that it ended, and not before;
// - the words of a pause go once the session runs again.
//
// So while a command stands as taken or as not known, its session is asked for (`sessions.get`) as the
// live stream marks something stale (`follow.ts`). A stop whose session did not end yet, and a look that
// failed, is looked at again after a pause that grows. After ten minutes neither is asked for any more, and
// a stop says what the looks said together. Nothing that the page asks here waits without an end.
//
// A command that brought no answer in half a minute is given up (`Press.giveUp`): the page says that it is
// not known, and from then on the client sends it no second time. So nothing goes out behind the person
// who put those words away, or who asked for another command of the session.

import { type ShallowRef, shallowRef } from "vue";

import { type Api, Unreached } from "../../../api/client.ts";
import type { SessionView } from "../../../api/generated.ts";
import type { Press } from "../../../api/press.ts";
import type { Shell } from "../../../shell/context.ts";
import type { PanelName } from "../parts.ts";
import { AGAIN_MS, Follow, type Given, sessionOf } from "./follow.ts";
import { type Action, broke, openOf, saidOf, type Stand } from "./steer.ts";

/** How long a command waits for its answer before it reads as not known, in milliseconds. */
export const SEND_MS = 30_000;
/** For how many minutes after its answer a command is followed so. */
export const FOLLOW_MINUTES = 10;

/** The last command on a session. */
export interface Held {
  action: Action;
  /** The session, as the question named it. */
  who: string;
  /** The panel in which the person asked for it, which says what became of it. */
  panel: PanelName;
  stand: Stand;
}

/** The words that a reader of the screen is told next. */
export interface News {
  session: string;
  panel: PanelName;
  text: string;
}

/** The route of an action. */
const ROUTE = { stop: "sessions.stop", pause: "sessions.interrupt" } as const satisfies Record<Action, string>;

/** The commands on the sessions of the installation. */
export class Commands {
  /** The last command on each session, the one that changed last at the end. */
  readonly held: ShallowRef<ReadonlyMap<string, Held>> = shallowRef(new Map());
  readonly news: ShallowRef<News | null> = shallowRef(null);
  /** The rows that say what became of the command on their session, by panel and session. */
  readonly #rows: ShallowRef<ReadonlyMap<string, number>> = shallowRef(new Map());
  /** The first view of a session whose pause was taken: whether it ran, and since when. */
  readonly #ran = new WeakMap<Held, { running: boolean; since: string }>();
  /** Since when each command is followed, and when the daemon last answered about its session. */
  readonly #since = new WeakMap<Held, number>();
  readonly #seen = new WeakMap<Held, number>();
  /** The commands that were followed for long enough. */
  readonly #over = new WeakSet<Held>();
  readonly #given: Given;
  readonly #follow: Follow;

  constructor(given: Given) {
    this.#given = given;
    this.#follow = new Follow(given, () => this.#look(), AGAIN_MS);
  }

  /** Sends the command for `press`, unless one for the session is on its way. Where no answer came in
   * time it reads as not known, and an answer that comes later still says what became of it. */
  async send(press: Press, session: string, asked: Pick<Held, "action" | "who" | "panel">): Promise<void> {
    if (this.held.value.get(session)?.stand.at === "sending") return;
    let held: Held = { ...asked, stand: { at: "sending" } };
    this.#stands(session, held);
    const says = (stand: Stand): void => {
      // The person put it away or asked another meanwhile, or the session ended.
      if (this.held.value.get(session) !== held) return;
      held = { ...asked, stand };
      this.#since.set(held, this.#given.clock.now());
      this.#follow.renews();
      this.#stands(session, held);
    };
    const cancel = this.#given.clock.after(SEND_MS, () => {
      press.giveUp();
      says(broke(asked.action, new Unreached("the daemon gave no answer in time")));
    });
    let stand: Stand;
    try {
      await this.#given.api.command(press, ROUTE[asked.action], { session });
      stand = { at: "taken" };
    } catch (error) {
      stand = broke(asked.action, error);
    }
    cancel();
    says(stand);
  }

  /** The person read what became of the command on the session. */
  putAway(session: string): void {
    const held = new Map(this.held.value);
    held.delete(session);
    this.#holds(held);
    if (this.news.value?.session === session) this.news.value = null;
  }

  /** A row of `panel` says what became of the command on `session`, until the function given back is
   * called. */
  beside(panel: PanelName, session: string): () => void {
    const count = (by: number): void => {
      const rows = new Map(this.#rows.value);
      rows.set(`${panel} ${session}`, (rows.get(`${panel} ${session}`) ?? 0) + by);
      this.#rows.value = rows;
    };
    count(1);
    return () => count(-1);
  }

  /** The commands of `panel` that no row of it says any more, by their sessions. */
  alone(panel: PanelName): [string, Held][] {
    return [...this.held.value].filter(([session, held]) => held.panel === panel && (this.#rows.value.get(`${panel} ${session}`) ?? 0) === 0);
  }

  #stands(session: string, held: Held): void {
    const all = new Map(this.held.value);
    all.delete(session);
    all.set(session, held);
    this.news.value = { session, panel: held.panel, text: `${held.action === "stop" ? "Stop" : "Pause"} of ${held.who}: ${saidOf(held.action, held.stand)}` };
    this.#holds(all);
  }

  /** Holds these, and follows the live stream while one of them may still change by itself. */
  #holds(held: ReadonlyMap<string, Held>): void {
    this.held.value = held;
    // The event of the command itself may have come before its answer.
    if ([...held.values()].some((one) => this.#open(one))) this.#follow.begins();
    else this.#follow.ends();
  }

  /** Whether what became of a command may still change by itself. */
  #open(held: Held): boolean {
    return (held.stand.at === "taken" || held.stand.at === "unknown") && !this.#over.has(held);
  }

  async #look(): Promise<number | null> {
    let until: number | null = null;
    for (const [session, held] of this.held.value) {
      if (!this.#open(held)) continue;
      const since = this.#since.get(held)!;
      const end = since + FOLLOW_MINUTES * 60_000;
      const now = this.#given.clock.now();
      const over = now >= end;
      const view = await sessionOf(this.#given, session);
      // Another command was asked for meanwhile, or the person put this one away.
      if (this.held.value.get(session) !== held) continue;
      if (view !== null) this.#seen.set(held, now);
      if (view === "gone") this.#stands(session, { ...held, stand: { at: "gone" } });
      else if (view?.state === "ended") this.#stands(session, { ...held, stand: { at: "ended" } });
      else if (held.action === "stop" && over) this.#stands(session, { ...held, stand: { at: "still", why: openOf(FOLLOW_MINUTES, this.#lastSaid(held, since)) } });
      else if (view !== null && held.action === "pause" && held.stand.at === "taken" && this.#runsAgain(held, view)) this.putAway(session);
      else if (over) this.#over.add(held);
      else if (view === null || held.action === "stop") until = Math.min(until ?? end, end);
    }
    if (![...this.held.value.values()].some((one) => this.#open(one))) this.#follow.ends();
    return until;
  }

  /** How many minutes after a command the daemon last answered about its session, or `null` where it
   * never did. */
  #lastSaid(held: Held, since: number): number | null {
    const seen = this.#seen.get(held);
    return seen === undefined ? null : Math.floor((seen - since) / 60_000);
  }

  /** Whether the session runs again since the pause. The first look may still see the turn that the
   * pause interrupts. */
  #runsAgain(held: Held, view: SessionView): boolean {
    const running = view.state === "running";
    const first = this.#ran.get(held);
    if (first !== undefined && running && (!first.running || first.since !== view.since)) return true;
    this.#ran.set(held, { running, since: view.since });
    return false;
  }
}

/** The commands of each shell. They outlive the tab, which the person may leave and come back to. */
const OF = new WeakMap<Api, Commands>();

/** The commands of the page under `shell`. */
export function commandsOf(shell: Shell): Commands {
  let commands = OF.get(shell.api);
  if (commands === undefined) OF.set(shell.api, (commands = new Commands(shell)));
  return commands;
}
