// The rows of the panels of the Cockpit, as words: what a panel draws, made from what a load gave
// by the functions beside this file, with no input or output of their own. A figure is written by
// the words of the shell ([`../../../shell/words.ts`]), so that it reads as the terminal writes it,
// and a field holds the figure alone: the panel writes the label beside it (`cold in`, `today`).
// Every row names the id of what it shows, which the page writes into `data-id`, so that a test
// finds the row of a run, an agent, a session or an account and holds its figures to the API.
//
// What the panels of the first screen show and phase 1 cannot give stays off the page, each with
// the block that brings it: the question of a needs-you item and what it blocks (B33), budgets
// (B36), plans (B45), the progress of tasks (`tasks` is null in phase 1), the name of a workspace
// (B43). An observed placement has no tier, and the row shows its model in the place of the tier.

import type { RunTone } from "../../../shell/words.ts";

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

/** One item of Needs you: a session that waits for the person. */
export interface NeedRow {
  /** The session. */
  id: string;
  /** Its place in the list, from 1. */
  number: number;
  /** The agent, by its name, or the session's id where no loaded tree names it. */
  agent: string;
  /** The project path and the run: `shop-backend/export-214`. */
  run: string;
  /** `waiting`, in a turn for a permission or an answer, or `idle for you`, its turn done. */
  what: string;
  /** How long it has waited: `12m`. */
  since: string;
  /** `9m` to go before its cache goes cold, `cold`, or nothing where no request wrote to a cache. */
  cache: string | null;
  /** What its next message costs once the cache is cold: `$4.10`. */
  coldStart: string | null;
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
  /** More sessions need the person than Needs you shows. */
  needs: boolean;
  /** More runs are live than Runs shows. */
  live: boolean;
  /** More runs ended today than Runs shows: the API cut the list of the runs that ended since the
   * start of today. */
  ended: boolean;
}

/** What the foot of Needs you says where the API cut its list. */
export const MORE_NEEDS = "More sessions need you than are shown here.";
/** What the foot of Runs says where the API cut the list of live runs. */
export const MORE_LIVE = "More runs are live than are shown here.";
/** What the foot of Runs says where the API cut the list of the runs that ended since the start
 * of today: each run of that list ended today, so more ended today than are shown. The terminal
 * cockpit says the same (B16's D42). */
export const MORE_ENDED = "More runs ended today than are shown here.";
/** What Runs says in the place of its rows where it shows no run, and read the list of the runs
 * that ended today whole. */
export const NO_RUN_TODAY = "No run is live, and none ended today.";
/** What Runs says in the place of its rows where it shows no run, and the API cut the list of the
 * runs that ended today: more ended today than the page holds, which its foot says. */
export const NO_RUN_LIVE = "No run is live.";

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
