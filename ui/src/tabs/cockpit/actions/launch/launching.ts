// The launch of a session that the person asks for in the Cockpit: what they wrote for it, and what became of it. It
// is held for the page, so the brief stands until its session is there, also after a move to another place.
//
// A launch is a command of the API with the person as its actor (`sessions.launch`). The client sends it once more
// under the same id where no answer came, so the daemon does it once, and the page sends none again by itself. The
// answer says that the launch is recorded, and names the event that records it. That event names the session, and the
// daemon starts it after that. So the page asks for the session until the daemon knows it, and then leads to its
// conversation. While the daemon knows none, the page asks the events of the session whether its start failed, and says
// that. Where they do not say so either, it says after some minutes that no session came. From then on it asks as an
// event comes alone, and once a minute at the most. As soon as it knows the id of the session it also asks whether a
// budget lowered its tier (`became.ts`).
//
// The form holds what the launch was sent with, and takes no word, until one of these is known. So what the person wrote
// stands there after a start that failed, and nothing is ever put into a form that they write in. Where the form was left
// for others by then, after those minutes, by the person who put the launch away, or by an answer that came too late, the
// brief waits for the next form that is opened as the launch left it.

import { type ShallowRef, shallowRef } from "vue";

import { type Api, Unreached } from "../../../../api/client.ts";
import type { LaunchBody, NodeId, ProjectView, SessionId, Tier, WorkspaceId } from "../../../../api/generated.ts";
import type { Press } from "../../../../api/press.ts";
import type { Shell } from "../../../../shell/context.ts";
import { FOLLOW_MINUTES, SEND_MS } from "../commands.ts";
import { AGAIN_MOST_MS, Follow, type Given, inTime, sessionOf } from "../follow.ts";
import { type Failed, fits, standOf } from "../words.ts";
import { GIVEN_BACK, type Lowered, loweredIn, type NoStart, readNoStart, saidOfNoStart } from "./became.ts";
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
  /** The daemon recorded it and starts the session, which `session` names as soon as the page knows its id. `aside`
   * is one whose answer came so late that the form holds other words by then. */
  | { at: "recorded"; session: SessionId | null; aside?: true }
  /** The daemon knows the session. */
  | { at: "there"; session: SessionId }
  /** The session never started. */
  | { at: "ended"; session: SessionId; why: NoStart }
  /** The daemon did not come to know the session in the time in which the page asked for it. */
  | { at: "away"; session: SessionId | null };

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
  if (stand?.at === "recorded" && stand.aside) return "Wait until it is known what became of the launch before, or close the form and put it away.";
  if (stand?.at === "sending" || stand?.at === "recorded") return saidOfLaunch(stand);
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
      return stand.aside ? "The launch before is recorded after all, and the daemon now starts its session. What stands in the form is no part of it." : "The launch is recorded, and the daemon now starts the session.";
    case "there":
      return "The session is there.";
    case "ended":
      return `${saidOfNoStart(stand.why)}${stand.why === "failed" ? ` ${GIVEN_BACK}` : ""}`;
    case "away":
      return `The launch was recorded, and Hive knows no session of it after ${FOLLOW_MINUTES} minutes. Nothing says that it failed, so it may still run on the files of the project. Look for its run in Runs, and do not launch again before you know why its session stays away.`;
  }
}

/** Whether two drafts hold the same. */
const isSame = (one: Draft, other: Draft): boolean => one.project === other.project && one.folder === other.folder && one.tier === other.tier && one.brief === other.brief;

/** The launch of a page. */
export class Launching {
  readonly draft: ShallowRef<Draft> = shallowRef(NOTHING);
  readonly stand: ShallowRef<LaunchStand | null> = shallowRef(null);
  readonly named: ShallowRef<Named> = shallowRef({ at: "none" });
  /** Whether the form is open. */
  readonly open: ShallowRef<boolean> = shallowRef(false);
  /** The session that came while the form was locked for it, so that the page may lead to its conversation. One that comes
   * later leads nobody away from what they write by then. */
  readonly leads: ShallowRef<SessionId | null> = shallowRef(null);
  readonly #given: Given;
  readonly #follow: Follow;
  readonly #lowered: Lowered;
  readonly #node: () => NodeId;
  #event: string | null = null;
  /** The launch that is asked of, which goes on where the person put away what is said of it. */
  #asks: { at: "recorded" | "away"; session: SessionId | null } | null = null;
  /** Whether the person put it away before it was known what became of it. A failure is said still. */
  #isQuiet = false;
  #until = 0;
  /** When it was asked for last. */
  #asked = 0;
  /** What the last launch was sent with, and what the page left in the form after it. */
  #sent: Draft = NOTHING;
  #left: Draft = NOTHING;
  /** What launches were sent with whose start failed when the form held it no more, with their sessions. */
  readonly #back: { draft: Draft; session: SessionId }[] = [];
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
    const { draft } = this;
    const { value } = this.stand;
    // What became of the launch before is seen, unless its words still wait for the person or it is not known yet.
    if (value?.at === "there" || (value?.at === "ended" && value.why !== "failed")) this.stand.value = null;
    if (!this.open.value && isSame(draft.value, this.#left) && (this.stand.value === null || this.stand.value.at === "ended")) {
      const back = this.#back.shift();
      if (back !== undefined) {
        this.writes(back.draft);
        this.stand.value = { at: "ended", session: back.session, why: "failed" };
      }
    }
    if (draft.value.project === null) this.writes({ project });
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

  /** The person needs what is said of the launch no more. One that still starts leaves the form free, and is asked of on. */
  putAway(): void {
    const at = this.stand.value?.at;
    if (at === "sending") return;
    this.stand.value = null;
    if (at === "recorded") {
      this.#isQuiet = true;
      if (this.#holdsSent()) this.#launched();
      return;
    }
    // What became of another one may stand while this one is asked of.
    if (!this.#isQuiet) this.#asksNoMore();
  }

  #asksNoMore(): void {
    this.#asks = null;
    this.#follow.ends();
  }

  /** The person puts away what became of the launch, with what is said of its tier. */
  dismisses(): void {
    const stand = this.stand.value;
    if ((stand?.at === "recorded" || stand?.at === "there") && stand.session !== null) this.#lowered.putAway(stand.session);
    this.putAway();
  }

  /** Whether the form holds what was launched, and not what was written since. */
  #holdsSent(): boolean {
    return isSame(this.draft.value, this.#sent);
  }

  /** What was written has its launch. The next one is for the same place, and its tier is chosen anew. */
  #launched(): void {
    this.writes({ brief: "", tier: null });
    this.#left = this.draft.value;
  }

  /** Sends what the person wrote. The press sends in the turn of its handler alone. */
  async send(press: Press, projects: readonly ProjectView[]): Promise<void> {
    const body = bodyOf(this.draft.value, this.named.value);
    if (body === null || launchWaits(this.draft.value, projects, this.stand.value, this.named.value) !== null) return;
    const { api, clock } = this.#given;
    this.#asksNoMore();
    this.#isQuiet = false;
    const nth = (this.#nth += 1);
    this.#sent = this.draft.value;
    this.stand.value = { at: "sending" };
    const cancel = clock.after(SEND_MS, () => {
      press.giveUp();
      if (nth === this.#nth) this.stand.value = standOf(new Unreached("the daemon gave no answer in time"));
    });
    try {
      const { event } = await api.command(press, "sessions.launch", {}, body);
      if (nth !== this.#nth) return;
      this.#goesOn("recorded", null);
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

  /** It is asked of this launch from now on, and said, unless the person put it away. */
  #goesOn(at: "recorded" | "away", session: SessionId | null): void {
    this.#asks = { at, session };
    if (this.#isQuiet) return;
    this.stand.value = at === "away" || this.#holdsSent() ? { at, session } : { at, session, aside: true };
  }

  /** Asks which session the launch is of, and whether the daemon knows it. */
  async #look(): Promise<number | null> {
    const { api, clock } = this.#given;
    const asks = this.#asks;
    if (asks === null || this.#event === null) return null;
    const due = this.#asked + AGAIN_MOST_MS;
    if (asks.at === "away" && clock.now() < due) return due;
    this.#asked = clock.now();
    let { session } = asks;
    if (session === null) {
      try {
        const { item } = await inTime(clock, api.get("events.get", { values: { event: this.#event } }));
        session = item.state === "read" ? (item.event.session ?? null) : null;
        if (session !== null && this.#asks === asks && !this.#isQuiet) void this.#lowered.reads(session);
      } catch {
        // It is asked for again.
      }
    }
    const view = session === null ? null : await sessionOf(this.#given, session);
    const why = session !== null && view === "gone" ? await readNoStart(this.#given, session) : null;
    if (this.#asks !== asks) return null;
    // Whether the form is locked for it.
    const isWaited = asks.at === "recorded" && !this.#isQuiet && this.#holdsSent();
    if (session !== null && view !== null && view !== "gone") {
      if (!this.#isQuiet) this.stand.value = { at: "there", session };
      if (isWaited) {
        this.leads.value = session;
        this.#launched();
      }
    } else if (session !== null && why !== null) {
      // It runs on nothing, so the line of its tier goes too.
      this.#lowered.putAway(session);
      if (why === "failed" && !this.#holdsSent()) this.#back.push({ draft: this.#sent, session });
      if (why === "failed" || !this.#isQuiet) this.stand.value = { at: "ended", session, why };
      if (why !== "failed" && isWaited) this.#launched();
    } else if (clock.now() >= this.#until) {
      this.#goesOn("away", session);
      if (isWaited) this.#launched();
      return null;
    } else {
      this.#goesOn("recorded", session);
      return this.#until;
    }
    this.#asksNoMore();
    return null;
  }
}

/** Whether what became of a launch is that no session came of it, as far as the page knows. */
export const isFailed = (stand: LaunchStand | null): boolean => stand !== null && ["refused", "unknown", "ended", "away"].includes(stand.at);

/** The launch of each shell. */
const OF = new WeakMap<Api, Launching>();

/** The launch of the page under `shell`. */
export function launchingOf(shell: Shell): Launching {
  let launching = OF.get(shell.api);
  if (launching === undefined) OF.set(shell.api, (launching = new Launching(shell, () => shell.installation.value.node)));
  return launching;
}
