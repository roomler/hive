// Inside a card: the timeline of its sessions, and what the agent was given and what it used, as
// phase 1 can fill them (`docs/concepts/run.md`, Inside a card). A pure function of the answers
// that the open card loaded (`../load.ts`): the tree, `GET /v1/agents/{agent}/uses`, and the events
// of the agent of the kinds `session.compacted` and `skill.loaded` from `GET /v1/events`.
//
// **The timeline.** One bar for each session of the agent, by generation, from its start to its
// end, or to the time of the answer for the live one; at the start of each later bar the cause of
// the rotation that started it; on each bar a mark at each compaction, with the context before and
// after it. Beside the drawing, which is for the eye alone, a table says the same to a reader and
// holds the figures: the generation, its start and its end in the zone of the installation, its
// time, why it started, why it ended, its tier or model, its account and its node, its compactions,
// its context, its requests and its cost. The time of a generation is the span between two times
// of one session of one answer, the one figure of the timeline that the API does not give whole.
// The count of compactions in the table is the API's; the marks are the events that the page of
// events holds, and where that page was cut the timeline says that there are more.
//
// **What it used.** The tools by their class, each with its calls, its failures and the time
// inside its calls, as `uses` gives them, the class with the sums of its tools from the same
// answer, and a tool that the adapter does not know under `unclassified`. The MCP servers that it
// called, each a class `connector:<server>` of its tools, with how many of the server's tools it
// called. The skills that it loaded, each by its name with the time of its first load and how many
// loads there were, from the events of `skill.loaded`; where the page of events was cut, the list
// says that there are more.
//
// **What it was given.** No event of phase 1 says what a session was given: its tools, its MCP
// servers and the skills offered. So the card says that the list is not recorded, in words, and
// never shows an empty list, which would say that nothing was given.
//
// A time of day is written in the zone of the installation, with its day before it where that day
// is not the day of the answer. No figure moves by a clock of the page: the live bar ends at the
// time of the answer, and moves when the tree is asked again.

import type { AccountView, AgentId, AgentView, EventItem, NodeView, RunTree, TokenCounts, Uses } from "../../../api/generated.ts";
import { accountName, dayOf, head, money, percent, span, timeOfDay } from "../../../shell/words.ts";

/** What the card says where no event says what the agent was given. */
export const GIVEN_NOT_RECORDED =
  "What this agent was given is not recorded: no event of its harness says which tools, MCP servers and skills a session was offered.";

/** The name under which a tool of no class stands. */
export const UNCLASSIFIED = "unclassified";

/** The class of the tools of one MCP server, before the name of the server. */
const CONNECTOR = "connector:";

/** The names that the card shows in the place of ids: the same shape as the names of a card. */
export interface Names {
  nodes: readonly NodeView[];
  accounts: readonly AccountView[];
}

/** One bar of the timeline. */
export interface Bar {
  session: string;
  /** `g3`. */
  generation: string;
  /** Its start and its end, in milliseconds since 1970. */
  from: number;
  to: number;
  /** Where it starts and how wide it is, as shares of the timeline, from 0 to 100. */
  left: number;
  width: number;
  /** Whether it is the live session, which ends at the time of the answer. */
  live: boolean;
  /** The cause of the rotation that started it, or `null` for the first. */
  rotation: string | null;
}

/** One compaction on the timeline. */
export interface Compaction {
  session: string;
  /** The generation of its session, `g3`. */
  generation: string;
  at: number;
  /** Its time of day, `14:20`. */
  time: string;
  /** Where it stands, as a share of the timeline, from 0 to 100. */
  left: number;
  /** `171k to 21k`. */
  words: string;
}

/** One row of the table of generations. */
export interface GenerationRow {
  /** The session. */
  id: string;
  /** `g3`. */
  generation: string;
  /** Its start, `14:18`, and its end, or `live` for the live one. */
  started: string;
  ended: string;
  /** `16m`. */
  duration: string;
  /** Why it started: `first` for the first session, the cause of the rotation, `context`, `account`, or `continued` for a later session that no rotation started. */
  began: string;
  /** Why it ended: `rotated`, `closed`, `stopped`, or nothing for the live one. */
  cause: string;
  /** The tier, or the model where the placement was observed. */
  tier: string;
  account: string;
  node: string;
  compactions: string;
  /** `ctx 28%`, or nothing where the window is not known. */
  context: string;
  requests: string;
  cost: string;
}

/** The timeline of one agent. */
export interface Timeline {
  /** Its start and its end, in milliseconds since 1970: the first start and the last end. */
  from: number;
  to: number;
  bars: Bar[];
  compactions: Compaction[];
  rows: GenerationRow[];
  /** Whether more events happened than the page of events holds. */
  more: boolean;
}

/** One tool that the agent called. */
export interface ToolLine {
  tool: string;
  calls: string;
  failures: string;
  time: string;
}

/** The tools of one class, with the sums of its tools. */
export interface ClassBlock {
  /** `read`, `connector:tracker`, or `unclassified`. */
  name: string;
  calls: string;
  failures: string;
  time: string;
  tools: ToolLine[];
}

/** One MCP server that the agent called. */
export interface ServerLine {
  server: string;
  /** `2 tools called`. */
  called: string;
}

/** One skill that the agent loaded. */
export interface SkillLine {
  skill: string;
  /** The time of its first load, `19:24`. */
  first: string;
  /** `1 load`, `3 loads`. */
  loads: string;
}

/** What the agent used, and what it was given. */
export interface Lists {
  classes: ClassBlock[];
  servers: ServerLine[];
  skills: SkillLine[];
  /** Whether more events happened than the page of events holds, so that more skills may have
   * been loaded. */
  moreSkills: boolean;
  /** What it was given: `null` in phase 1, which the card says in the words of
   * `GIVEN_NOT_RECORDED`. */
  given: null;
}

/** One class of tokens of the head of the card. */
export interface TokenLine {
  name: string;
  count: string;
}

/** The timeline of `agent` from one answer of the tree at its time `at`, and the events of its
 * compactions, in the zone of the installation. `more` says that the page of events was cut. An
 * agent hosted in its parent's session has no session of its own, and so no bar. */
export function timelineOf(tree: RunTree, agent: AgentId, events: readonly EventItem[], more: boolean, names: Names, at: string, zone: string): Timeline {
  const now = Date.parse(at);
  const sessions = tree.sessions.filter((one) => one.session.agent === agent).sort((a, b) => a.session.generation - b.session.generation);
  const ends = sessions.map((one) => (one.session.end == null ? now : Date.parse(one.session.end.at)));
  const from = sessions.length === 0 ? now : Math.min(...sessions.map((one) => Date.parse(one.session.started_at)));
  const to = sessions.length === 0 ? now : Math.max(...ends);
  const share = (time: number): number => (to > from ? ((time - from) / (to - from)) * 100 : 0);
  const bars = sessions.map((one, index): Bar => {
    const start = Date.parse(one.session.started_at);
    const end = ends[index]!;
    return {
      session: one.session.id,
      generation: `g${one.session.generation}`,
      from: start,
      to: end,
      left: share(start),
      width: share(end) - share(start),
      live: one.session.end == null,
      rotation: one.session.rotation ?? null,
    };
  });
  const ids = new Set(sessions.map((one) => one.session.id));
  const compactions = read(events, "session.compacted")
    .filter((event) => event.session != null && ids.has(event.session))
    .map((event): Compaction => {
      const time = Date.parse(event.at);
      const generation = sessions.find((one) => one.session.id === event.session)?.session.generation ?? 0;
      return { session: event.session!, generation: `g${generation}`, at: time, time: when(time, now, zone), left: share(time), words: compactionWords(event.data) };
    })
    .sort((a, b) => a.at - b.at);
  const rows = sessions.map((one, index): GenerationRow => {
    const start = Date.parse(one.session.started_at);
    const placement = one.session.placement;
    const end = one.session.end ?? null;
    return {
      id: one.session.id,
      generation: `g${one.session.generation}`,
      started: when(start, now, zone),
      ended: end === null ? "live" : when(Date.parse(end.at), now, zone),
      duration: span(ends[index]! - start),
      began: one.session.rotation ?? (index === 0 ? "first" : "continued"),
      cause: end === null ? "" : end.cause.kind,
      tier: placement.kind === "chosen" ? placement.tier : (placement.model ?? ""),
      account: placement.account == null ? "" : accountName(names.accounts, placement.account),
      node: names.nodes.find((node) => node.node === placement.node)?.name ?? "",
      compactions: `${one.compactions}`,
      context: one.context?.share == null ? "" : `ctx ${percent(one.context.share)}`,
      requests: `${one.requests} req`,
      cost: money(one.cost),
    };
  });
  return { from, to, bars, compactions, rows, more };
}

/** The lists of an agent from its uses and the events of its loads of skills, with the times of
 * day in the zone of the installation beside the day of the answer `at`. `more` says that the page
 * of events was cut. */
export function listsOf(uses: Uses, events: readonly EventItem[], more: boolean, at: string, zone: string): Lists {
  const classes: ClassBlock[] = [];
  const tools = new Map<string, Uses["tools"]>();
  for (const tool of uses.tools) {
    const name = tool.class ?? UNCLASSIFIED;
    const same = tools.get(name);
    if (same === undefined) tools.set(name, [tool]);
    else same.push(tool);
  }
  for (const [name, of] of tools) {
    classes.push({
      name,
      calls: `${sum(of.map((tool) => tool.calls))}`,
      failures: `${sum(of.map((tool) => tool.failures))}`,
      time: span(sum(of.map((tool) => tool.time))),
      tools: of.map((tool) => ({ tool: tool.tool, calls: `${tool.calls}`, failures: `${tool.failures}`, time: span(tool.time) })),
    });
  }
  const servers = [...tools]
    .filter(([name]) => name.startsWith(CONNECTOR))
    .map(([name, of]): ServerLine => {
      const called = new Set(of.map((tool) => tool.tool)).size;
      return { server: name.slice(CONNECTOR.length), called: `${called} ${called === 1 ? "tool" : "tools"} called` };
    });
  const loads = new Map<string, { first: number; loads: number }>();
  for (const event of read(events, "skill.loaded")) {
    const skill = event.data["skill"];
    if (typeof skill !== "string") continue;
    const time = Date.parse(event.at);
    const seen = loads.get(skill);
    if (seen === undefined) loads.set(skill, { first: time, loads: 1 });
    else loads.set(skill, { first: Math.min(seen.first, time), loads: seen.loads + 1 });
  }
  const now = Date.parse(at);
  const skills = [...loads]
    .sort(([a, one], [b, other]) => one.first - other.first || (a < b ? -1 : a > b ? 1 : 0))
    .map(([skill, seen]): SkillLine => ({ skill, first: when(seen.first, now, zone), loads: `${seen.loads} ${seen.loads === 1 ? "load" : "loads"}` }));
  return { classes, servers, skills, moreSkills: more, given: null };
}

/** The tokens of an agent by class, for the head of its card. */
export function tokensOf(view: AgentView): TokenLine[] {
  const tokens: TokenCounts = view.tokens;
  return [
    { name: "input", count: tokenWords(tokens.input) },
    { name: "output", count: tokenWords(tokens.output) },
    { name: "cache read", count: tokenWords(tokens.cache_read) },
    { name: "cache written", count: tokenWords(sum(tokens.cache_write.map((write) => write.tokens))) },
  ];
}

/** A count of tokens, cut and not rounded: `912`, `171k`, `3.5M`. */
export function tokenWords(count: number): string {
  if (count < 1_000) return `${count}`;
  if (count < 1_000_000) return `${Math.floor(count / 1_000)}k`;
  return `${Math.floor(count / 100_000) / 10}M`;
}

/** The words of a compaction: the context before and after it, as the harness reported them. */
function compactionWords(data: { [key: string]: unknown }): string {
  const before = data["context_before"];
  const after = data["context_after"];
  const size = (value: unknown): string | null => (typeof value === "number" ? tokenWords(value) : null);
  const a = size(before);
  const b = size(after);
  if (a === null && b === null) return "context not reported";
  return `${a ?? "not reported"} to ${b ?? "not reported"}`;
}

/** A time of day in the zone, with its day before it where that is not the day of `now`. */
function when(time: number, now: number, zone: string): string {
  return dayOf(time, zone) === dayOf(now, zone) ? timeOfDay(time, zone) : head(time, zone).replace(/\s+/g, " ");
}

/** The events of one kind that the build read, in the order of the page. */
function read(events: readonly EventItem[], kind: string): Extract<EventItem, { state: "read" }>["event"][] {
  return events.flatMap((item) => (item.state === "read" && item.event.kind === kind ? [item.event] : []));
}

function sum(values: readonly number[]): number {
  return values.reduce((total, value) => total + value, 0);
}
