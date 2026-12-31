// The rows of the panels of the Cockpit, as words: what a panel draws, made from what a load gave
// by the functions beside this file, with no input or output of their own. A figure is written by
// the words of the shell ([`../../../shell/words.ts`]), so that it reads as the terminal writes it,
// and a field holds the figure alone: the panel writes the label beside it (`cold in`, `today`).
// Every row names the id of what it shows, which the page writes into `data-id`, so that a test
// finds the row of a run, an agent, a session or an account and holds its figures to the API.
//
// What the panels of the first screen show and phase 1 cannot give stays off the page, each with
// the block that brings it: budgets (B36), plans (B45), the progress of tasks (`tasks` is null in
// phase 1), the name of a workspace (B43). An observed placement has no tier, and the row shows its model in the place of the tier.

import type { ItemState } from "../../../api/generated.ts";
import type { RunTone } from "../../../shell/words.ts";
import type { WentWord } from "./went.ts";

/** The head of the page. */
export interface HeadRow {
  /** The name of the home node, or its id where no landscape names it. */
  node: string;
  /** `3 nodes online`, or `1 node online`. */
  online: string;
  /** `projects: all`, or the chosen paths. */
  projects: string;
  /** The day and the time in the zone of the installation: `Fri 4 Jan 22:14`. */
  time: string;
}

/** One row of Needs you: an item of the inbox, where the installation serves it, or a session that
 * waits for the person. */
export interface NeedRow {
  /** The item, or the session of a row with no item. */
  id: string;
  /** The item of the inbox, or nothing for a session that no item names. */
  item: string | null;
  /** Where the item stands, as the API says it, or nothing for a session that no item names. */
  state: ItemState | null;
  /** How far the answer in force of the item came on its way to its session, as the API says it, or nothing
   * where it says nothing of it (`./went.ts`). */
  went: WentWord | null;
  /** Whether it waits for the person: a session that waits, an item that is open or that a rule took,
   * one in a state that this page does not know, which may, and an answered one whose answer asks something
   * of the person again. A row that does not is no alarm, and the count of the panel leaves it out. */
  waits: boolean;
  /** The session that waits, or nothing for an item of no session, such as a plan, and for one whose
   * session ended, as a failure, on which no part can act. */
  session: string | null;
  /** The in-session worker that asked, by its id, where the item is one of a worker: `session` is then
   * that of its host. Nothing where the agent of the session itself asked, or no agent. */
  worker: string | null;
  /** The number of the item, which `hive answer` takes, or the place in a list of sessions, from 1.
   * Nothing for a session beside the items that none of them names. */
  number: number | null;
  /** The agent, by its name, or the session's id where no loaded tree names it, or `Hive` for an
   * item that no agent asked. */
  agent: string;
  /** The project path and the run: `shop-backend/export-214`. The project alone for an item of no
   * run, and nothing for one of no project. */
  run: string;
  /** The node of the session, by its name or its id, where the installation has more than one and a
   * loaded answer holds the session. */
  node: string | null;
  /** What waits. Of an item, its kind: `permission`, `question`. Of a session `waiting`, in a turn
   * for a permission or an answer, or `idle for you`, its turn done. */
  what: string;
  /** How long it has waited: `12m`. */
  since: string;
  /** `9m` to go before its cache goes cold, `cold`, or nothing where no request wrote to a cache. */
  cache: string | null;
  /** What its next message costs once the cache is cold: `$4.10`. */
  coldStart: string | null;
  /** What more an item says, each in a few words: `3 blocked`, `a late answer costs $4.10`, `put
   * aside until 22:15`, `answered by the rule late-yes`. Of an answered item whose session may wait still they begin with
   * that and with how far the answer came. Of an item that waits no more it is what became of it alone:
   * `answered`. */
  notes: string[];
  /** The words of the item, or nothing for a session that no item names. */
  said: SaidRow | null;
  /** What Hive says of the words before the way to answer: that some are missing, that some were
   * cut. A person who answers here has then not seen all of what the answer allows. */
  unseen: string[];
  /** Whether it cannot be answered here: no item names the session, or the item goes back by
   * attaching to the terminal alone. */
  elsewhere: boolean;
}

/** The words of an item. They come from an agent, and an answer to them may grant a permission, so
 * what Hive says of them is never in one text with them: the number of an option, the mark of the
 * recommended one and what became of the item are fields of their own, which the panel draws in
 * elements of their own. Words that the server does not hold are `null`, and are said to be missing. */
export interface SaidRow {
  question: Text | null;
  options: OptionRow[];
  /** The answer in force, where it was given in words. */
  answer: Text | null;
}

/** One text of an agent. */
export interface Text {
  words: string;
  /** Whether the API cut it. The page says so outside the words, which could say it too. */
  cut: boolean;
}

/** One option of an item. */
export interface OptionRow {
  /** Its place from 1, by which it is answered. It keeps it where its words are missing. */
  number: number;
  recommended: boolean;
  text: Text | null;
  /** What the agent does when it is chosen. */
  then: Text | null;
}

/** One run, with the rows of its tree. */
export interface RunBlock {
  id: string;
  name: string;
  /** The path of its project. */
  project: string;
  /** `3h12m`, from its trigger to its end or to now. */
  duration: string;
  /** `7h40m`, the time of its agents added up. */
  agentTime: string;
  cost: string;
  /** `4/6`, or nothing while the run records no task. */
  tasks: string | null;
  /** `running`, `needs you`, `needs you (2)`, `quiet since 14:02, closes 15:02`, or the outcome
   * of its end: `met`, `given up`, `closed 15:02`. */
  state: string;
  /** For a quiet run, the time left to its close: `38m`, or `<1m` (`countdown`); nothing
   * where its close has passed or the run is not quiet. */
  closesIn: string | null;
  /** Where it stands, which the panel marks by its style beside the words. */
  tone: RunTone;
  /** The rows of its agents in the order of the tree, or `null` for an ended run not opened. */
  agents: AgentRow[] | null;
}

/** One agent of a run's tree. */
export interface AgentRow {
  id: string;
  /** Its session, where it has one of its own that has not ended, for a part that acts on it; else
   * nothing, as for a worker inside its parent's session. */
  session: string | null;
  /** The last session of its own, where that has ended, and when: `09:54`, with the day before it where
   * that is another one. A part reads it and acts on nothing; else nothing. */
  last: { session: string; ended: string } | null;
  /** Its card number: its place in the order of the tree, from 1. */
  number: number;
  /** The branches before its name: `|- `, `` `- ``, and the lines above it. */
  branch: string;
  /** How deep it stands, the coordinator at 1, which the style indents by. */
  level: number;
  name: string;
  /** Its role, by the name of a role or as the harness reported it, or nothing. */
  role: string;
  /** The harness of its session, or `in-session` for a worker inside its parent's session. */
  harness: string;
  /** The tier, or the model where the placement was observed. */
  tier: string;
  account: string;
  node: string;
  /** The same node, by its name or its id, where the installation has more than one. */
  on: string | null;
  /** `g2`, or nothing for a worker inside its parent's session. */
  generation: string;
  duration: string;
  /** `warm 38m` or `cold` where its session has a clock of a cache, and nothing where it has none,
   * or no session of its own: no clock says that no request of the session wrote a cache, and not
   * that none read one (B16, D23). */
  cache: string | null;
  /** `ctx 41%`, or nothing where the window of its model is not known. */
  context: string | null;
  /** `done`, `running`, `WAITING 12m`, `no session` where its session ended and it has not, or
   * `other` for a state of a later revision of the API. */
  state: string;
  /** Whether it waits for the person, which the style marks beside the word. */
  waiting: boolean;
  /** Whether nothing runs in it now, `no session` or `other`, which the style draws in the dim
   * ink, as the terminal does (B16, D19). */
  dim: boolean;
  /** `52 req`. */
  requests: string;
  cost: string;
}

/** How near a window is to its limit: said in words beside its bar, never by the colour alone. */
export type Level = "room" | "near" | "at";

/** One window of an account. */
export interface WindowRow {
  /** `5h`, `wk`, or the name that the harness reported. */
  label: string;
  /** The share used now, from 0 to 1,000,000, for the bar. */
  used: number;
  /** `46%`. */
  percent: string;
  /** `near` above 75 %, `at` above 95 %, else `room`. */
  level: Level;
  /** `9%/h`, or `no rate` where too few recent readings give one (B10, D16). */
  burn: string;
  /** `resets in 2h10m at 14:00`, `reset at 14:00` once that has passed, or `reset time unknown`. */
  reset: string;
  /** `out in 1h20m` where the rate uses the window up before its reset (a forecast), `full` where it
   * is used up (a fact), or nothing (B10, D16). */
  usedUp: string | null;
}

/** One account of Limits, in the person's order. */
export interface AccountRow {
  /** Its id in the person's list, or its fingerprint. */
  id: string;
  /** Its place in the order, `1`, or nothing for one known by its fingerprint alone. */
  order: string | null;
  /** Its name, or the first eight characters of its fingerprint. */
  name: string;
  windows: WindowRow[];
  /** What it spent today: `$18.40`. */
  today: string;
  /** What the chosen projects spent on it today, where projects are chosen: `$6.10`. */
  chosen: string | null;
}

/** One line of Spend: today and the last seven days. */
export interface SpendRow {
  /** The project path, the tier (`no tier` for an observed placement), or the role (`no role`). */
  key: string;
  today: string;
  week: string;
}

/** Spend by project, tier and role. */
export interface SpendPanel {
  total: SpendRow;
  byProject: SpendRow[];
  byTier: SpendRow[];
  byRole: SpendRow[];
}

/** One session of Cache: a live session with a cache, the one that goes cold first at the top. */
export interface CacheRow {
  /** The session. */
  id: string;
  agent: string;
  run: string;
  /** `9m` to go, or `cold`. */
  state: string;
  /** Whether it is still warm, which the style marks beside the word. */
  warm: boolean;
  /** `1h00m` or `5m`. */
  lifetime: string;
  /** What its next message costs once it is cold: `$4.10`. */
  coldStart: string;
}

/** The cache of today, at the foot of Cache. */
export interface TodayCache {
  /** `97%`: the cache read against every class of input, or nothing where nothing was read. */
  hit: string | null;
  /** How many times a cache was written again after it went cold: `4`. */
  coldStarts: string;
  /** What the cold starts cost: `$11.00`. */
  coldStartCost: string;
}

/** What a list of the API holds beyond what the page shows, where the API cut it (`next`): the
 * page says so, and leaves nothing out unsaid (B16, D20 and D22). */
export interface More {
  /** More items or sessions need the person than Needs you shows. */
  needs: boolean;
  /** More runs are live than Runs shows. */
  live: boolean;
  /** More runs ended today than Runs shows: the API cut the list of the runs that ended since the
   * start of today. */
  ended: boolean;
  /** How many empty runs, in which nothing was asked, the lists of the runs left out. */
  empty: number;
}

/** What the foot of Needs you says where the API cut the list of the sessions. */
export const MORE_NEEDS = "More sessions need you than are shown here.";
/** What the foot of Needs you says where the API cut the inbox. */
export const MORE_ITEMS = "More needs you than is shown here.";
/** What a row says that cannot be answered here. */
export const ELSEWHERE = "cannot be answered here";
/** What stands before the way to answer where the API cut the words of an item: its bound is 2048
 * bytes for a text (`WORDS_MOST` of `hive-api`). Nobody allows a command whose end they were not
 * shown. */
export const PARTIAL = "Only the first 2048 bytes of a text of this item are shown here.";
/** What stands under a text that the API cut, named by what it is: `the question`. */
export const cutHere = (of: string): string => `Cut here: ${of} goes on after its first 2048 bytes.`;
/** What stands under a text of which a part is out of sight in its box, and where the page could not
 * measure whether one is. */
export const GOES_ON = "Part of this text is out of sight: scroll in its box to the end.";
export const MAY_GO_ON = "Part of this text may be out of sight: scroll in its box to the end.";
/** What stands there where the server does not hold words of an item. */
export const MISSING = "Words of this item are missing here.";
/** What follows either: where the whole is read, for an item that a session asked, and for one that
 * no session asked. */
export const READ_IN_SESSION = "Read the whole where it was asked, in the session itself, before you answer.";
export const READ_FIRST = "Do not answer before you have read the whole.";
/** What stands in the place of the words that are missing. */
export const NO_QUESTION = "what it asks is missing";
export const NO_TEXT = "the words of this option are missing";
export const NO_THEN = "what the agent then does is missing";
/** What Needs you says where the read of the inbox failed: its rows are the sessions that wait, and
 * an item of no session has none. */
export const INBOX_UNREAD = "The inbox could not be read, so what waits may be missing here. Below are the sessions that wait. The tab asks again.";
/** What Needs you says of a closed sanitizer above its rows: for how long, what that costs, what the person
 * does, and why. The terminal cockpit says the same. */
export const sanitizerClosed = (lasts: string, why: string): string => `Sanitizer closed ${lasts}, no body stored: make the vault answer (hive doctor). Why: ${why}`;
/** How many of the secrets to rotate Needs you names. The daemon names 50 at the most, and says how many there are. */
const ROTATE_NAMED = 5;
/** What it says of the secrets that the person has to rotate, by their handles, how many more there are, what the person
 * runs and when, and what ends the line, which no answer to an item of the inbox does. It is `null` where there is none.
 * The terminal cockpit says the same. */
export function secretsToRotate(handles: string[], given: number): string | null {
  const count = Math.max(given, handles.length);
  if (count === 0) return null;
  const named = handles.slice(0, ROTATE_NAMED);
  const more = count - named.length;
  const last = more > 0 && named.length > 0 ? `${more} more` : named.length > 0 ? named.pop()! : count === 1 ? "1 secret" : `${count} secrets`;
  const which = named.length === 0 ? last : `${named.join(", ")} and ${last}`;
  return `Rotate ${which}: hive secrets rotated <handle>, once the source has a new value. This line goes when ${count === 1 ? "it is" : "they are"} rotated.`;
}
/** What it says of a state that this page does not show, as one of a later revision, which is not taken for an open
 * sanitizer. */
export const SANITIZER_OTHER = "The daemon says something of the sanitizer that this page does not show: a newer hive shows it.";
/** What Needs you says of the events of the log that are not known, as where a disk lost what they said: how many they are,
 * what may be among them, the command that names them, and what holds until each is known. It is `null` where there is none.
 * It promises no question, since Hive asks about a worker only where the router holds workers. The terminal cockpit
 * says the same. */
export function eventsLost(count: number): string | null {
  if (count === 0) return null;
  const [events, them] = count === 1 ? ["1 log event", "it"] : [`${count} log events`, "them"];
  return `${events} not known, maybe your stop or a limit: hive db check names ${them}. Meanwhile Hive starts nothing on its own, and a launch needs your yes.`;
}
/** What the foot of Runs says where the API cut the list of live runs. */
export const MORE_LIVE = "More runs are live than are shown here.";
/** What the foot of Runs says where the API cut the list of the runs that ended since the start
 * of today: each run of that list ended today, so more ended today than are shown. The terminal
 * cockpit says the same (B16's D42). */
export const MORE_ENDED = "More runs ended today than are shown here.";
/** What the foot of Runs says of the empty runs that were left out, in which nothing was asked, and
 * how they are seen; `null` where none was. */
export function emptySaid(count: number): string | null {
  if (count === 0) return null;
  const [runs, are] = count === 1 ? ["run", "is"] : ["runs", "are"];
  return `${count} ${runs} in which nothing was asked ${are} left out here: hive runs --empty shows them too.`;
}
/** What Runs says in the place of its rows where it shows no run, and read the list of the runs
 * that ended today whole. */
export const NO_RUN_TODAY = "No run is live, and none ended today.";
/** What Runs says in the place of its rows where it shows no run, and the API cut the list of the
 * runs that ended today: more ended today than the page holds, which its foot says. */
export const NO_RUN_LIVE = "No run is live.";
/** What Runs says in the place of its rows where it shows no run and empty ones were left out, which
 * its foot counts: one of them may live, or have ended today. */
export const NO_RUN_SHOWN = "No run to show.";

/** What Runs says of the runs that ended today beside its rows. */
export interface EndedSaid {
  /** The sentence in the place of the rows, where the panel shows no run. */
  empty: string | null;
  /** The sentence at the foot, where the API cut the list of the runs that ended today. */
  foot: string | null;
}

/** The whole page of the Cockpit. */
export interface CockpitPage {
  head: HeadRow;
  needs: NeedRow[];
  /** The read of the inbox failed: Needs you says so, and never that nothing needs the person. */
  inboxUnread: boolean;
  /** What the sanitizer cannot do now, a line for each thing, above the rows of Needs you. It is empty while the
   * sanitizer does all that it is for. */
  sanitizer: string[];
  /** What is said below that of the events of the log that are not known, or `null` where each is known. */
  lost: string | null;
  runs: RunBlock[];
  /** How many runs are live and not quiet, of those that the page shows. */
  live: number;
  /** How many live runs are quiet: every session of a run started by hand ended, and the run
   * waits for its close. */
  quiet: number;
  more: More;
  limits: AccountRow[];
  spend: SpendPanel;
  cache: CacheRow[];
  today: TodayCache;
  /** Nothing has run on the installation and no account is known: no run is live and none ever
   * ended (D49). The page shows one sentence in the place of its panels. A narrowed page shows its
   * panels, each saying that it is empty. */
  nothing: boolean;
}
