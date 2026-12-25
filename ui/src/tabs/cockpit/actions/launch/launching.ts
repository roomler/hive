// The launch of a session that the person asks for in the Cockpit: what they wrote for it, and what became of it. It
// is held for the page, so the brief stands until the launch was recorded, also after a move to another place.
//
// A launch is a command of the API with the person as its actor (`sessions.launch`). The client sends it once more
// under the same id where no answer came, so the daemon does it once, and the page sends none again by itself. The
// answer says that the launch is recorded, and names the event that records it. That event names the session, and the
// daemon starts it after that. So the page asks for the session until the daemon knows it, and then leads to its
// conversation. Where the daemon does not come to know it, the page says that, since a start that fails is said in
// the log of the daemon alone.

import { type ShallowRef, shallowRef } from "vue";

import { type Api, Unreached } from "../../../../api/client.ts";
import type { LaunchBody, ProjectView, SessionId } from "../../../../api/generated.ts";
import type { Press } from "../../../../api/press.ts";
import type { Shell } from "../../../../shell/context.ts";
import { FOLLOW_MINUTES, SEND_MS } from "../commands.ts";
import { Follow, type Given, inTime, sessionOf } from "../follow.ts";
import { type Failed, fits, standOf } from "../words.ts";

/** What the person writes for a new session. */
export interface Draft {
  /** The project in whose folder it runs, or `null` where none is chosen yet. */
  project: string | null;
  /** Its first prompt. */
  brief: string;
}

/** Where the launch stands. */
export type LaunchStand =
  | { at: "sending" }
  | Failed
  /** The daemon recorded it and starts the session, which `session` names as soon as the page knows its id. */
  | { at: "recorded"; session: SessionId | null }
  /** The daemon knows the session. */
  | { at: "there"; session: SessionId }
  /** The daemon did not come to know the session in the time in which the page asked for it. */
  | { at: "away" };

const NOTHING: Draft = { project: null, brief: "" };

/** The body of the command. What else a launch takes is added here and in the form. */
export function bodyOf(draft: Draft): LaunchBody | null {
  return draft.project === null ? null : { project: draft.project, brief: draft.brief };
}

/** Why the launch is not sent now, or `null` where it may be. */
export function launchWaits(draft: Draft, projects: readonly ProjectView[], stand: LaunchStand | null): string | null {
  if (stand?.at === "sending") return "Sending the launch.";
  if (projects.length === 0) return "Hive knows no project in whose folder a session could run.";
  if (!projects.some((view) => view.project.id === draft.project)) return "Choose the project in whose folder the session runs.";
  if (draft.brief.trim() === "") return "Write what the session is to do.";
  return fits(draft.brief) ? null : "The brief is longer than 15 KiB, the most that is sent at once. Put it into a file of the project, and name that file in the brief.";
}

/** What is said of a launch. */
export function saidOfLaunch(stand: LaunchStand): string {
  switch (stand.at) {
    case "sending":
      return "Sending the launch.";
    case "refused":
      return `Not launched. ${stand.why}`;
    case "unknown":
      return `It is not known whether the session was launched. ${stand.why} Look at the list of sessions before you launch it again.`;
    case "recorded":
      return "The launch is recorded, and the daemon now starts the session.";
    case "there":
      return "The session is there.";
    case "away":
      return `The launch was recorded, and Hive knows no session of it after ${FOLLOW_MINUTES} minutes. The daemon's log says why.`;
  }
}

/** The launch of a page. */
export class Launching {
  readonly draft: ShallowRef<Draft> = shallowRef(NOTHING);
  readonly stand: ShallowRef<LaunchStand | null> = shallowRef(null);
  /** Whether the form is open. */
  readonly open: ShallowRef<boolean> = shallowRef(false);
  readonly #given: Given;
  readonly #follow: Follow;
  #event: string | null = null;
  #until = 0;
  /** Which launch of the page it is. What comes of one before it says nothing any more. */
  #nth = 0;

  constructor(given: Given) {
    this.#given = given;
    this.#follow = new Follow(given, () => this.#look());
  }

  /** The person opens the form. `project` is the one that is chosen where they chose none in it yet. */
  opens(project: string | null): void {
    if (this.draft.value.project === null) this.writes({ project });
    // What became of the launch before is seen, unless its words still wait for the person.
    if (this.stand.value?.at === "there" || this.stand.value?.at === "away") this.stand.value = null;
    this.open.value = true;
  }

  closes(): void {
    this.open.value = false;
  }

  writes(change: Partial<Draft>): void {
    this.draft.value = { ...this.draft.value, ...change };
  }

  /** The person needs what became of the launch no more. */
  putAway(): void {
    if (this.stand.value?.at === "sending") return;
    this.#follow.ends();
    this.stand.value = null;
  }

  /** Sends what the person wrote. The press sends in the turn of its handler alone. */
  async send(press: Press, projects: readonly ProjectView[]): Promise<void> {
    const body = bodyOf(this.draft.value);
    if (body === null || launchWaits(this.draft.value, projects, this.stand.value) !== null) return;
    const { api, clock } = this.#given;
    this.#follow.ends();
    const nth = (this.#nth += 1);
    this.stand.value = { at: "sending" };
    const cancel = clock.after(SEND_MS, () => {
      press.giveUp();
      if (nth === this.#nth) this.stand.value = standOf(new Unreached("the daemon gave no answer in time"));
    });
    try {
      const { event } = await api.command(press, "sessions.launch", {}, body);
      if (nth !== this.#nth) return;
      this.writes({ brief: "" });
      this.stand.value = { at: "recorded", session: null };
      this.#event = event;
      this.#until = clock.now() + FOLLOW_MINUTES * 60_000;
      this.#follow.renews();
      this.#follow.begins();
    } catch (error) {
      if (nth === this.#nth) this.stand.value = standOf(error);
    } finally {
      cancel();
    }
  }

  /** Asks which session the launch is of, and whether the daemon knows it. */
  async #look(): Promise<number | null> {
    const { api, clock } = this.#given;
    const stand = this.stand.value;
    if (stand?.at !== "recorded" || this.#event === null) return null;
    let { session } = stand;
    if (session === null) {
      try {
        const { item } = await inTime(clock, api.get("events.get", { values: { event: this.#event } }));
        session = item.state === "read" ? (item.event.session ?? null) : null;
      } catch {
        // It is asked for again.
      }
    }
    const view = session === null ? null : await sessionOf(this.#given, session);
    if (this.stand.value !== stand) return null;
    if (session !== null && view !== null && view !== "gone") this.stand.value = { at: "there", session };
    else if (clock.now() >= this.#until) this.stand.value = { at: "away" };
    else {
      this.stand.value = { at: "recorded", session };
      return this.#until;
    }
    this.#follow.ends();
    return null;
  }
}

/** The launch of each shell. */
const OF = new WeakMap<Api, Launching>();

/** The launch of the page under `shell`. */
export function launchingOf(shell: Shell): Launching {
  let launching = OF.get(shell.api);
  if (launching === undefined) OF.set(shell.api, (launching = new Launching(shell)));
  return launching;
}
