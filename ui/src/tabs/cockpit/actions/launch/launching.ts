// The launch of a session that the person asks for in the Cockpit: what they wrote for it, and what became of it. It
// is held for the page, so the brief stands until the launch was recorded, also after a move to another place.
//
// A launch is a command of the API with the person as its actor (`sessions.launch`). The client sends it once more
// under the same id where no answer came, so the daemon does it once, and the page sends none again by itself. The
// answer says that the launch is recorded, and names the event that records it. That event names the session, and the
// daemon starts it after that. So the page asks for the session until the daemon knows it, and then leads to its
// conversation. Where the daemon does not come to know it, the page says that, since a start that fails is said in
// the log of the daemon alone. As soon as it knows the id of the session it also asks whether a budget lowered its tier
// (`became.ts`).

import { type ShallowRef, shallowRef } from "vue";

import { type Api, Unreached } from "../../../../api/client.ts";
import type { LaunchBody, NodeId, ProjectView, SessionId, Tier, WorkspaceId } from "../../../../api/generated.ts";
import type { Press } from "../../../../api/press.ts";
import type { Shell } from "../../../../shell/context.ts";
import { FOLLOW_MINUTES, SEND_MS } from "../commands.ts";
import { Follow, type Given, inTime, sessionOf } from "../follow.ts";
import { type Failed, fits, standOf } from "../words.ts";
import { type Lowered, loweredIn } from "./became.ts";
import { isWhole, workspaceOf } from "./folder.ts";

/** What the person writes for a new session. */
export interface Draft {
  /** The project in whose folder it runs, or `null` where none is chosen yet. */
  project: string | null;
  /** The folder of the project, as its file names it, or empty for the only one that it has on the node. */
  folder: string;
  /** The tier, or `null` where the rules of the project give it. */
  tier: Tier | null;
  /** Its first prompt. */
  brief: string;
}

/** The workspace of the folder that the person wrote: none, or its id, which the page makes while they write, since
 * a press waits for nothing. `unmade` is a browser that makes no digest on this page. */
export type Named = { at: "none" } | { at: "making" } | { at: "unmade" } | { at: "named"; workspace: WorkspaceId };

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

const NOTHING: Draft = { project: null, folder: "", tier: null, brief: "" };

/** The body of the command. What the person left to the daemon is left out. */
export function bodyOf({ project, brief, tier }: Draft, named: Named): LaunchBody | null {
  if (project === null) return null;
  return { project, brief, ...(named.at === "named" ? { workspace: named.workspace } : {}), ...(tier === null ? {} : { tier }) };
}

/** The path of the project in which the home files the work of a folder that no project file declares. */
export const UNFILED = "unfiled";

/** The projects in which a session can be launched. That for unfiled work is none of them, since a launch takes a folder
 * that a project file declares. A person may give a project of their own the same path. No answer says then which is
 * which, so both stay. */
export function launchable(projects: readonly ProjectView[]): readonly ProjectView[] {
  return projects.filter((view) => view.path === UNFILED).length === 1 ? projects.filter((view) => view.path !== UNFILED) : projects;
}

/** The project with which the form begins: the only one that is chosen in the page and can be launched in, or `null`
 * where there is none or more than one. `chosen` is `null` where the page shows all. */
export function onlyOne(projects: readonly ProjectView[], chosen: readonly string[] | null): string | null {
  const [first, second] = projects.filter(({ project }) => chosen === null || chosen.includes(project.id));
  return first !== undefined && second === undefined ? first.project.id : null;
}

/** What a home without a project has to be told: what one is, and how the person makes it. No command writes the file. */
export const NO_PROJECT = 'Hive knows no project yet, and a session runs in the folder of one. A project is a body of work that you name to Hive with its folder. To make one, write the file projects/<name>/project.toml in the home of Hive (~/.hive, where HIVE_HOME names no other), with the line [[workspace]] and under it path = "<the whole path of the folder>". Then run hive check in a terminal: it gives the id that the file begins with, and says what else is wrong.';

/** How the refusal of a command begins while steer is off, and what is said after it: the page turns it neither on nor off. */
export const STEER_IS_OFF = "The setting steer of the installation is off";
export const TURNS_ON = "You turn it on with hive steer on, in a terminal.";

/** Why the launch is not sent now, or `null` where it may be. */
export function launchWaits(draft: Draft, projects: readonly ProjectView[], stand: LaunchStand | null, named: Named): string | null {
  if (stand?.at === "sending") return "Sending the launch.";
  if (projects.length === 0) return NO_PROJECT;
  if (!projects.some((view) => view.project.id === draft.project)) return "Choose the project in whose folder the session runs.";
  if (draft.folder.trim() !== "" && !isWhole(draft.folder.trim())) return "The folder is not a whole path. Write it as the project file names it, or leave it empty.";
  if (named.at === "making") return "Reading the folder.";
  if (named.at === "unmade") return "The browser cannot name a folder to the daemon on this page. Leave the folder empty.";
  if (draft.brief.trim() === "") return "Write what the session is to do.";
  return fits(draft.brief) ? null : "The brief is longer than 15 KiB, the most that is sent at once. Put it into a file of the project, and name that file in the brief.";
}

/** What is said of a launch. */
export function saidOfLaunch(stand: LaunchStand): string {
  switch (stand.at) {
    case "sending":
      return "Sending the launch.";
    case "refused":
      return `Not launched. ${stand.why}${stand.why.startsWith(STEER_IS_OFF) ? ` ${TURNS_ON}` : ""}`;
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
  readonly named: ShallowRef<Named> = shallowRef({ at: "none" });
  /** Whether the form is open. */
  readonly open: ShallowRef<boolean> = shallowRef(false);
  readonly #given: Given;
  readonly #follow: Follow;
  readonly #lowered: Lowered;
  readonly #node: () => NodeId;
  #event: string | null = null;
  #until = 0;
  /** Which launch of the page it is. What comes of one before it says nothing any more. */
  #nth = 0;

  /** `node` gives the node of the server, on which the folder is. */
  constructor(given: Given, node: () => NodeId) {
    this.#given = given;
    this.#node = node;
    this.#lowered = loweredIn(given);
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
    if (change.folder !== undefined) void this.#names(change.folder.trim());
  }

  /** Makes the id of the workspace of a folder. What comes for a folder that was written over says nothing. */
  async #names(folder: string): Promise<void> {
    if (!isWhole(folder)) {
      this.named.value = { at: "none" };
      return;
    }
    const making: Named = { at: "making" };
    this.named.value = making;
    let named: Named;
    try {
      named = { at: "named", workspace: await workspaceOf(this.#node(), folder) };
    } catch {
      named = { at: "unmade" };
    }
    if (this.named.value === making) this.named.value = named;
  }

  /** The person needs what became of the launch no more. */
  putAway(): void {
    if (this.stand.value?.at === "sending") return;
    this.#follow.ends();
    this.stand.value = null;
  }

  /** The person puts away what became of the launch, with what is said of its tier. */
  dismisses(): void {
    const stand = this.stand.value;
    if ((stand?.at === "recorded" || stand?.at === "there") && stand.session !== null) this.#lowered.putAway(stand.session);
    this.putAway();
  }

  /** Sends what the person wrote. The press sends in the turn of its handler alone. */
  async send(press: Press, projects: readonly ProjectView[]): Promise<void> {
    const body = bodyOf(this.draft.value, this.named.value);
    if (body === null || launchWaits(this.draft.value, projects, this.stand.value, this.named.value) !== null) return;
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
      // The next one is for the same place, and its tier is chosen anew.
      this.writes({ brief: "", tier: null });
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
        if (session !== null && this.stand.value === stand) void this.#lowered.reads(session);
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
  if (launching === undefined) OF.set(shell.api, (launching = new Launching(shell, () => shell.installation.value.node)));
  return launching;
}
