// What the Cockpit asks the API, and in which order. Every route but the project tree is narrowed
// to the chosen projects with `project=`, and the tab adds no parameter that the contract does
// not name. The routes are those of the terminal cockpit (B16), in its order, with the inbox where
// the installation serves it, and the cost of the last seven days by project, tier and role for the
// Spend panel:
//
// | # | Route | For |
// |---|---|---|
// | 1 | `installation.get`, unnarrowed | Needs you: what the sanitizer cannot do now, and how many events of the log are not known; Runs: whether the lists take `empty` |
// | 2 | `nodes.list` | the head: the home node and the nodes online |
// | 3 | `projects.list`, unnarrowed | the paths of the projects that Spend names |
// | 4 | `sessions.list?needs_you=true` | Needs you |
// | 5 | `inbox.list`, where the installation serves the inbox | Needs you |
// | 6 | `runs.list?ended=false&empty=false` | Runs: the live ones |
// | 7 | `runs.list?ended=true&ended_since=<day start>&limit=50&empty=false` | Runs: those that ended today |
// | 8 | `runs.tree` of every live run, and of an ended run that the person opened | Runs, Cache, Needs you |
// | 9 | `accounts.list` | Limits, and the names of the accounts on the cards |
// | 10 | `cost.get?by=day&from=<6 days back>&to=<today>`, and `by=project,day`, `by=tier,day`, `by=role,day` | Spend, and today's cache |
// | 11 | `runs.list?ended=true&limit=1`, where the load holds nothing | whether a run ever ended |
//
// Needs you stands on two of them. The sessions that wait are asked first and the inbox after them,
// so an item raised between the two answers is in the inbox. A read of the inbox that fails fails
// no load: the page shows the sessions that wait and says that the inbox was not read (`Inbox`),
// and the tab asks again (`./follow.ts`).
//
// `accounts.list` is narrowed too: the API leaves the windows of an account whole under a
// narrowing, and adds what the chosen projects spent on it today (`narrowed_today`), which Limits
// marks beside the whole. The zone and what the installation serves are the shell's, which asked it
// when the door opened. A load asks it again for its sanitizer, which closes and opens while the tab is
// shown, for how many events of the log are not known, and for the revision of its API, since a daemon
// of another build may have taken its place.
//
// Today is the day of the `at` of the first list in the zone of the installation, so the days of
// Spend are the server's and never the browser's. The runs that ended today are asked since the
// start of that day in that zone (`dayStart`), so one page holds the runs that ended today, and a
// `next` of that page says that more ended today than it holds, whenever they started (B16's D42).
// A list is read from its first page, which holds a hundred items, as the terminal cockpit reads
// it, and the list of ended runs from a page of `ENDED_MOST`.
// Both lists of runs leave out the empty runs, in which nothing was asked, and say how many they
// left out (`left_out`), which the foot of Runs says. A daemon whose answer to route 1 names a revision
// before the parameter is asked without it, and gives the whole lists.
//
// That nothing has run on the installation rests on whether any run ever ended, and not on the
// runs of today (D49). So where the load holds no narrowing, no live run, no run that ended since
// the start of today, no account and no item of the inbox (`holdsNothing`), it asks the list of the
// runs that ended with no time, a page of one, last; a load that holds anything asks nothing more.
//
// While an answer is on its way to its session the inbox alone is read again (`readInbox`), since how far it came
// changes with no event.
//
// A load after a mark asks only what the mark makes stale: the lists, and the trees of the marked
// runs. It keeps the rest of the load before, and drops the tree of a run that left the page, and
// of a run that ended while the page showed it and that the person did not open, as a load of a new
// page shows that run. A load's cursor is the cursor of the oldest answer that it holds, after which
// a stream that starts follows (B16, D17): the first answer of the lists where they are fresh, and
// the answer of a tree that an earlier load gave where it is kept, so that an event between two
// answers is seen again and none is missed. A cursor is the server's own text, which the page never
// compares: the answers are ordered by when they came.

import { type Api, Refused, Unreached } from "../../api/client.ts";
import { sifts } from "../../api/empty.ts";
import type {
  AccountViewPage,
  CostTable,
  Cursor,
  Day,
  InboxItemViewPage,
  NodeViewPage,
  ProjectId,
  ProjectViewPage,
  RunId,
  RunTreeOne,
  RunView,
  RunViewPage,
  SanitizerState,
  SessionViewPage,
  Timestamp,
} from "../../api/generated.ts";
import type { Mark } from "../../shell/live/marks.ts";
import { dayOf, dayStart } from "../../shell/words.ts";

/** The most runs that ended today that the tab asks for. */
export const ENDED_MOST = 50;

/** The days that Spend sums, today among them. */
export const WEEK_DAYS = 7;

/** The cost tables of Spend: by day, and by each of project, tier and role with the day. */
export interface Costs {
  day: CostTable;
  project: CostTable;
  tier: CostTable;
  role: CostTable;
}

/** The cursor of an answer that a load holds: that of the lists, with the accounts and the costs
 * that come with them, where `run` is `null`, or that of the tree of `run`. */
export interface Held {
  run: RunId | null;
  cursor: Cursor;
}

/** What a load read of the inbox: nothing, where the installation does not serve it; that the read
 * failed, with why; or its items that wait, in their order. */
export type Inbox = { read: "not_served" } | { read: "failed"; why: string } | { read: "whole"; page: InboxItemViewPage };

/** What one load gave, with when it came on the clock of the page. */
export interface Loaded {
  projects: ProjectViewPage;
  nodes: NodeViewPage;
  /** What the sanitizer cannot do now, or `null` while it does all that it is for. */
  sanitizer: SanitizerState | null;
  /** How many events of the log are not known that may have been a stop or a limit, and 0 where there is none. */
  unknownEvents: number;
  needs: SessionViewPage;
  inbox: Inbox;
  live: RunViewPage;
  /** The runs that ended since the start of `today`, newest first, as the API gave them: the page
   * shows those that ended in `today`. */
  ended: RunViewPage;
  /** The trees of the live runs and of the runs of today that the person opened. */
  trees: Map<RunId, RunTreeOne>;
  accounts: AccountViewPage;
  costs: Costs;
  /** The list of the runs that ended, asked with no time and a page of one, where the load holds
   * nothing else (`holdsNothing`), so its one run says that a run ever ended on the installation;
   * `null` where the load holds anything, and did not ask it. */
  everEnded: RunViewPage | null;
  /** The projects that the load was narrowed to, as the page chose them, or `null` for all. The
   * head names them, and never a choice whose load is in flight or failed. */
  chosen: ProjectId[] | null;
  /** The chosen projects with their subtrees, as the answers name them, or `null` for all. */
  narrowed: ProjectId[] | null;
  /** The day of the lists' `at` in the zone of the installation, and the first day of Spend. */
  today: Day;
  weekStart: Day;
  /** The cursor of the oldest answer held, after which a stream that starts follows. */
  cursor: Cursor;
  /** The cursors of the answers held, oldest first. */
  held: Held[];
  /** The `at` of the first answer. */
  at: string;
  /** The reading of the clock of the page when the first answer came. */
  taken: number;
}

/** What a load needs to know. */
export interface Asking {
  chosen: ProjectId[] | null;
  /** The zone of the installation, which today is counted in. */
  zone: string;
  /** Whether the installation serves the inbox. */
  inbox: boolean;
  /** Ended runs that the person opened, whose trees are asked too. */
  opened: ReadonlySet<RunId>;
}

/** The day `count` days before `day`, by the calendar. */
export function daysBefore(day: Day, count: number): Day {
  const [year, month, date] = day.split("-").map(Number) as [number, number, number];
  return new Date(Date.UTC(year, month - 1, date - count)).toISOString().slice(0, 10);
}

/** The runs of a list that ended on `today` in `zone`. The list of the runs that ended since the
 * start of today may hold one that ended after the next midnight, while the load was under way:
 * that run waits for the load that midnight makes. */
export function endedOn(ended: RunViewPage, today: Day, zone: string): RunView[] {
  return ended.items.filter((view) => view.run.end != null && dayOf(Date.parse(view.run.end.at), zone) === today);
}

/** The runs that the page shows as ended today: those of the list of ended runs that ended on the
 * day of the lists, less a run that the list of live runs of the same load holds. Such a run ended
 * between the two answers, and stands once, as the live list gave it, until the next load. */
export function endedToday(lists: Pick<Loaded, "live" | "ended" | "today">, zone: string): RunView[] {
  const live = new Set(lists.live.items.map((view) => view.run.id));
  return endedOn(lists.ended, lists.today, zone).filter((view) => !live.has(view.run.id));
}

/** How many empty runs the lists of the live runs and of those that ended today left out. */
export function emptyOf(lists: Pick<Loaded, "live" | "ended">): number {
  return (lists.live.left_out ?? 0) + (lists.ended.left_out ?? 0);
}

/** Whether a load holds nothing: no narrowing, no live run, no empty run that was left out, no run
 * that ended since the start of today, no account, and no item of the inbox, nor a failed read of
 * it, which may hold one. Only then does it ask whether any run ever ended (D49). */
export function holdsNothing(lists: Pick<Loaded, "narrowed" | "live" | "ended" | "accounts" | "inbox">): boolean {
  const waits = lists.inbox.read === "failed" || (lists.inbox.read === "whole" && lists.inbox.page.items.length > 0);
  return lists.narrowed === null && !waits && emptyOf(lists) === 0 && lists.live.items.length === 0 && lists.ended.items.length === 0 && lists.accounts.items.length === 0;
}

/** The inbox, narrowed as every list is. A refused credential ends the load, as on every route. */
async function inboxOf(api: Api, asking: Asking): Promise<Inbox> {
  if (!asking.inbox) return { read: "not_served" };
  try {
    return { read: "whole", page: await api.get("inbox.list", { query: { project: asking.chosen ?? undefined } }) };
  } catch (error) {
    if (error instanceof Refused && !error.ended) return { read: "failed", why: error.message };
    if (error instanceof Unreached) return { read: "failed", why: error.message };
    throw error;
  }
}

/** Reads the inbox again by itself, over the load `before`, which stands with its time, its cursors and the projects
 * that it was narrowed to, also where the person chose others and the load of those has not come. It gives
 * `before` itself where the inbox is as it was, so that nothing is drawn anew, and `null` where the read brought no
 * answer. */
export async function readInbox(api: Api, asking: Asking, before: Loaded): Promise<Loaded | null> {
  const inbox = await inboxOf(api, { ...asking, chosen: before.chosen });
  if (inbox.read !== "whole") return null;
  const what = (one: Inbox): string => (one.read === "whole" ? JSON.stringify([one.page.items, one.page.next ?? null]) : "");
  return what(inbox) === what(before.inbox) ? before : { ...before, inbox };
}

/** The time since which the runs that ended today are asked: the start of `today` in `zone`, as
 * the API writes a time. */
export function endedSince(today: Day, zone: string): Timestamp {
  return new Date(dayStart(today, zone)).toISOString();
}

/** Loads what `mark` makes stale, keeping the rest of `before`. A load without `before`, or after a
 * mark of everything, asks everything. `now` reads the clock of the page. */
export async function load(api: Api, asking: Asking, mark: Mark, before: Loaded | null, now: () => number): Promise<Loaded> {
  const kept = mark.all ? null : before;
  const project = asking.chosen ?? undefined;
  const seen: { first: { at: string; taken: number } | null } = { first: null };
  const took = <T extends { cursor: Cursor; at: string }>(answer: T): T => {
    seen.first ??= { at: answer.at, taken: now() };
    return answer;
  };
  /** The answers of this load that it holds, in the order in which they came. */
  const fresh: Held[] = [];

  let lists: Pick<Loaded, "sanitizer" | "unknownEvents" | "nodes" | "projects" | "needs" | "inbox" | "live" | "ended" | "narrowed" | "today" | "weekStart">;
  if (kept !== null && !mark.lists) {
    lists = kept;
  } else {
    const installation = await api.get("installation.get");
    const empty = sifts(installation) ? false : undefined;
    const nodes = took(await api.get("nodes.list", { query: { project } }));
    fresh.push({ run: null, cursor: nodes.cursor });
    const projects = took(await api.get("projects.list"));
    const today = dayOf(Date.parse(nodes.at), asking.zone);
    const endedFrom = endedSince(today, asking.zone);
    lists = {
      sanitizer: installation.sanitizer ?? null,
      unknownEvents: installation.unknown_events ?? 0,
      nodes,
      projects,
      needs: took(await api.get("sessions.list", { query: { project, needs_you: true } })),
      inbox: await inboxOf(api, asking),
      live: took(await api.get("runs.list", { query: { project, ended: false, empty } })),
      ended: took(await api.get("runs.list", { query: { project, ended: true, ended_since: endedFrom, limit: ENDED_MOST, empty } })),
      narrowed: nodes.narrowed ?? null,
      today,
      weekStart: daysBefore(today, WEEK_DAYS - 1),
    };
  }

  const trees = new Map<RunId, RunTreeOne>();
  const shown = [
    ...lists.live.items.map((view) => ({ run: view.run.id, live: true })),
    ...endedToday(lists, asking.zone).map((view) => ({ run: view.run.id, live: false })),
  ];
  for (const { run, live } of shown) {
    const had = kept?.trees.get(run);
    const wanted = live || asking.opened.has(run);
    if (wanted && (had === undefined || mark.runs.has(run))) {
      const tree = took(await api.get("runs.tree", { values: { run } }));
      fresh.push({ run, cursor: tree.cursor });
      trees.set(run, tree);
    } else if (had !== undefined && wanted) {
      trees.set(run, had);
    }
  }

  let rest: Pick<Loaded, "accounts" | "costs" | "everEnded">;
  if (kept !== null && !mark.lists) {
    rest = kept;
  } else {
    const days = { from: lists.weekStart, to: lists.today };
    const accounts = took(await api.get("accounts.list", { query: { project } }));
    const costs = {
      day: took(await api.get("cost.get", { query: { project, by: ["day"], ...days } })),
      project: took(await api.get("cost.get", { query: { project, by: ["project", "day"], ...days } })),
      tier: took(await api.get("cost.get", { query: { project, by: ["tier", "day"], ...days } })),
      role: took(await api.get("cost.get", { query: { project, by: ["role", "day"], ...days } })),
    };
    const everEnded = holdsNothing({ ...lists, accounts }) ? took(await api.get("runs.list", { query: { project, ended: true, limit: 1 } })) : null;
    rest = { accounts, costs, everEnded };
  }

  const from = seen.first ?? (kept === null ? null : { at: kept.at, taken: kept.taken });
  if (from === null) throw new Error("a load that asked nothing has no answer to stand on");
  // What an earlier load gave and this one keeps is older than what this one asked.
  const freshLists = fresh.some((one) => one.run === null);
  const freshTrees = new Set(fresh.flatMap((one) => (one.run === null ? [] : [one.run])));
  const held = [
    ...(kept?.held ?? []).filter((one) => (one.run === null ? !freshLists : trees.has(one.run) && !freshTrees.has(one.run))),
    ...fresh,
  ];
  const oldest = held[0];
  if (oldest === undefined) throw new Error("a load holds the lists");
  return {
    sanitizer: lists.sanitizer,
    unknownEvents: lists.unknownEvents,
    nodes: lists.nodes,
    projects: lists.projects,
    needs: lists.needs,
    inbox: lists.inbox,
    live: lists.live,
    ended: lists.ended,
    chosen: asking.chosen,
    narrowed: lists.narrowed,
    today: lists.today,
    weekStart: lists.weekStart,
    trees,
    accounts: rest.accounts,
    costs: rest.costs,
    everEnded: rest.everEnded,
    cursor: oldest.cursor,
    held,
    at: from.at,
    taken: from.taken,
  };
}
