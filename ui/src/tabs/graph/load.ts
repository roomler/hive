// What the graph asks the API, and in which order. The graph adds no parameter that the contract
// does not name, and draws only what the answers say: no second model of a run of its own.
//
// | # | Route | For |
// |---|---|---|
// | 1 | `installation.get`, then `runs.list?ended=false&empty=false`, and `runs.list?ended=true&limit=50&empty=false` with its `next` on "more" | the list of runs, where the address names none |
// | 2 | `runs.tree` | the run card, the agent cards, and where each stands |
// | 3 | `nodes.list` and `accounts.list` | the names of the nodes and the accounts on the cards |
// | 4 | the cards of other kinds, each kind its own (`./kinds.ts`) | the cards of B50 |
// | 5 | `agents.uses` of the open card | what it used |
// | 6 | `events.list?agent=<id>&kind=session.compacted,skill.loaded&limit=1000` of the open card | its compactions and its skills |
// | 7 | `events.list?agent=<id>&kind=session.started,session.given&limit=1000` of the open card | what its sessions were given, on a page of its own |
// | 8 | `findings.list?run=<id>&limit=1000` | the findings on the cards that they concern (`./model/findings.ts`) |
//
// The lists of route 1 leave out the empty runs, in which nothing was asked. They are asked without
// `empty`, and give those too, once the person asked for them, before which no load needs the
// installation, and where the installation names a revision of the API before the parameter
// (`followRuns` of `./follow.ts`).
//
// Routes 1 and 3 are narrowed to the chosen projects with `project=`, as the Cockpit narrows them.
// A tree is the tree of one run and is not narrowed, and neither are its findings or what the open
// card loads, which is of one agent of that run. A run outside the chosen projects is not drawn: the load says so
// (`outside`), from the projects that the narrowed answer of the nodes names, and the page offers
// every project.
//
// A load after a mark asks only what the mark makes stale: the tree, the cards of other kinds, the
// nodes, the accounts, the findings and the open card on a mark of the run drawn or of everything. An open card
// that changed asks only what is inside it, and a mark of the lists alone asks nothing more. The
// cursor of a load is the cursor of the oldest answer that it holds, after which the stream
// follows, as the Cockpit's (B16, D17): an event between two answers is seen again, and none is
// missed. A cursor is the server's own text, which the page never compares: the answers are
// ordered by when they came.

import type { Api } from "../../api/client.ts";
import type {
  AccountViewPage,
  AgentId,
  Cursor,
  EventPage,
  FindingViewPage,
  NodeViewPage,
  ProjectId,
  RunId,
  RunTreeOne,
  RunViewPage,
  UsesOne,
} from "../../api/generated.ts";
import type { Mark } from "../../shell/live/marks.ts";
import type { CardKind, OtherCard } from "./kinds.ts";
import { loadFindings } from "./model/findings.ts";

/** The ended runs that a page of the list of runs holds. */
export const ENDED_PAGE = 50;

/** The events that the open card reads on each of its pages of events. */
export const EVENTS_MOST = 1_000;

/** The kinds of events that the open card reads of its compactions and its skills. */
export const INSIDE_KINDS = ["session.compacted", "skill.loaded"] as const;

/** The kinds of events that the open card reads of what its sessions were given: the starts and
 * the reports on them, on a page of their own, so that many compactions or loads of skills never
 * crowd a start or a report out of its page. A start and its reports come once for each session,
 * so this page is cut only for an agent of hundreds of sessions, and the card then says so. */
export const GIVEN_KINDS = ["session.started", "session.given"] as const;

/** The list of runs to pick from. */
export interface RunsLoaded {
  live: RunViewPage;
  /** The ended runs, newest first: every page asked so far, as one. */
  ended: RunViewPage;
  /** Whether more ended runs can be asked: the API says that more ended, and the list does not
   * ask the most that one answer gives. */
  more: boolean;
  /** How many empty runs, in which nothing was asked, the two lists left out. */
  empty: number;
}

/** What the open card loaded. */
export interface InsideLoaded {
  agent: AgentId;
  uses: UsesOne;
  /** Its compactions and its loads of skills (`INSIDE_KINDS`). */
  events: EventPage;
  /** The starts of its sessions and the reports on them (`GIVEN_KINDS`). */
  given: EventPage;
}

/** The answers that a load holds, each with its cursor: the tree with the cards of other kinds,
 * the names of the nodes and the accounts, the findings of the run, and what is inside the open
 * card. */
export type Part = "tree" | "names" | "findings" | "inside";

/** The cursor of an answer that a load holds. */
export interface Held {
  part: Part;
  cursor: Cursor;
}

/** One load of a run. */
export interface RunLoaded {
  run: RunId;
  tree: RunTreeOne;
  nodes: NodeViewPage;
  accounts: AccountViewPage;
  /** The cards of the other kinds, in the order of the kinds. */
  others: OtherCard[];
  /** The kinds whose cards failed to load, by name: the page says so, and draws the rest. */
  failed: string[];
  /** The findings about the run, as `findings.list` gave them. */
  findings: FindingViewPage;
  /** What is inside the open card, or `null` where no agent card is open. */
  inside: InsideLoaded | null;
  /** The projects that the load was narrowed to, as the page chose them, or `null` for all. */
  chosen: ProjectId[] | null;
  /** Whether the run lies outside the chosen projects and their subtrees: then it is not drawn. */
  outside: boolean;
  /** The cursor of the oldest answer held, after which a stream that starts follows. */
  cursor: Cursor;
  /** The cursors of the answers held, oldest first. */
  held: Held[];
  /** The `at` of the tree. */
  at: string;
  /** The reading of the clock of the page when the tree came. */
  taken: number;
}

/** The list of runs, narrowed to `chosen`, with `pages` pages of ended runs as one. The list is
 * asked whole again on every mark of the lists, so the ended runs that "more" showed stay, and the
 * API's `next` of the answer says that more ended than it holds. The empty runs, in which nothing was
 * asked, are left out and counted, unless `whole` asks for them too: the person wants them, or the
 * daemon is of a revision before the parameter. */
export async function loadRuns(api: Api, chosen: ProjectId[] | null, pages: number, signal: AbortSignal | undefined, whole: boolean): Promise<RunsLoaded> {
  const project = chosen ?? undefined;
  const empty = whole ? undefined : false;
  const live = await api.get("runs.list", { query: { project, ended: false, empty } }, signal);
  const ended = await api.get("runs.list", { query: { project, ended: true, limit: endedLimit(pages), empty } }, signal);
  const more = ended.next != null && endedLimit(pages + 1) > endedLimit(pages);
  return { live, ended, more, empty: (live.left_out ?? 0) + (ended.left_out ?? 0) };
}

/** The most ended runs that one answer gives (the API's most of `limit`). */
export const ENDED_MOST = 1_000;

/** The ended runs asked for `pages` pages, the first page at least and never more than the API
 * gives. */
export function endedLimit(pages: number): number {
  return Math.min(ENDED_MOST, ENDED_PAGE * Math.max(1, Math.floor(pages)));
}

/** Whether a mark makes the run stale. */
export function marksRun(mark: Mark, run: RunId): boolean {
  return mark.all || mark.runs.has(run);
}

/** A load of a run, or of what a mark makes stale of the load `before`. `open` is the open card,
 * whose inside is asked where it is an agent of the tree. `taken` reads the clock of the page. */
export async function loadRun(
  api: Api,
  run: RunId,
  open: AgentId | null,
  kinds: readonly CardKind[],
  chosen: ProjectId[] | null,
  before: RunLoaded | null,
  mark: Mark,
  taken: () => number,
  signal?: AbortSignal,
): Promise<RunLoaded> {
  // A load of other projects is a load of a run anew: what it holds was narrowed otherwise.
  const kept = before !== null && before.run === run && sameIds(before.chosen, chosen) ? before : null;
  const whole = kept === null || marksRun(mark, run);
  const fresh: Held[] = [];
  let tree: RunTreeOne;
  let at: string;
  let tookAt: number;
  let others: OtherCard[];
  let failed: string[];
  let nodes: NodeViewPage;
  let accounts: AccountViewPage;
  let findings: FindingViewPage;
  if (whole) {
    tree = await api.get("runs.tree", { values: { run } }, signal);
    at = tree.at;
    tookAt = taken();
    fresh.push({ part: "tree", cursor: tree.cursor });
    ({ others, failed } = await othersOf(api, run, kinds, signal));
    const project = chosen ?? undefined;
    nodes = await api.get("nodes.list", { query: { project } }, signal);
    fresh.push({ part: "names", cursor: nodes.cursor });
    accounts = await api.get("accounts.list", { query: { project } }, signal);
    findings = await loadFindings(api, run, signal);
    fresh.push({ part: "findings", cursor: findings.cursor });
  } else {
    ({ tree, at, taken: tookAt, others, failed, nodes, accounts, findings } = kept);
  }
  const agent = open !== null && tree.item.agents.some((view) => view.agent.id === open) ? open : null;
  let inside: InsideLoaded | null = null;
  if (agent !== null && (whole || kept.inside?.agent !== agent)) {
    const uses = await api.get("agents.uses", { values: { agent } }, signal);
    fresh.push({ part: "inside", cursor: uses.cursor });
    const events = await api.get("events.list", { query: { agent, kind: [...INSIDE_KINDS], limit: EVENTS_MOST } }, signal);
    const given = await api.get("events.list", { query: { agent, kind: [...GIVEN_KINDS], limit: EVENTS_MOST } }, signal);
    inside = { agent, uses, events, given };
  } else if (agent !== null) {
    inside = kept?.inside ?? null;
  }
  // What an earlier load gave and this one keeps is older than what this one asked.
  const asked = new Set(fresh.map((one) => one.part));
  const held = [
    ...(kept?.held ?? []).filter((one) => !asked.has(one.part) && (one.part !== "inside" || inside !== null)),
    ...fresh,
  ];
  const oldest = held[0];
  if (oldest === undefined) throw new Error("a load of a run holds its tree");
  const narrowed = nodes.narrowed ?? null;
  return {
    run,
    tree,
    nodes,
    accounts,
    others,
    failed,
    findings,
    inside,
    chosen,
    outside: chosen !== null && narrowed !== null && !narrowed.includes(tree.item.run.run.project),
    cursor: oldest.cursor,
    held,
    at,
    taken: tookAt,
  };
}

/** The cards of every kind, in the order of the kinds. A kind that fails is named in `failed`, and
 * the agents and the other kinds are drawn without it. A load that is cancelled throws. */
async function othersOf(api: Api, run: RunId, kinds: readonly CardKind[], signal?: AbortSignal): Promise<{ others: OtherCard[]; failed: string[] }> {
  const others: OtherCard[] = [];
  const failed: string[] = [];
  for (const kind of kinds) {
    try {
      others.push(...(await kind.load(api, run, signal)));
    } catch (error) {
      if (signal?.aborted === true) throw error;
      failed.push(kind.name);
    }
  }
  return { others, failed };
}

/** Whether two choices of projects name the same projects. */
function sameIds(a: readonly ProjectId[] | null, b: readonly ProjectId[] | null): boolean {
  if (a === null || b === null) return a === b;
  return a.length === b.length && a.every((id) => b.includes(id));
}
