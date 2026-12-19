// Inside a card: the timeline of the sessions of an agent, with the rotations between them and the
// compactions on them, its table, and what the agent used and was given. On the tree that the
// Cockpit's recording holds of `ep-7` at its last checkpoint and the compactions of its golden log,
// and on answers and events made here: no golden log holds a load of a skill, a tool of a class or
// a compaction with its sizes. The names made here are invented.

import assert from "node:assert/strict";
import { readFileSync } from "node:fs";
import { join } from "node:path";
import { after, before, test } from "node:test";

import type { AccountViewPage, AgentView, Event, EventItem, EventPage, NodeViewPage, RunTreeOne, Uses, UsesOne } from "../../src/api/generated.ts";
import { GIVEN_KINDS, type RunLoaded } from "../../src/tabs/graph/load.ts";
import { type EventsRead, GIVEN_NOT_RECORDED, listsOf, NOT_REPORTED, timelineOf, tokensOf, tokenWords, UNCLASSIFIED } from "../../src/tabs/graph/model/inside.ts";
import { Renderer, UI } from "../kit/render.ts";

const INSIDE = "/src/tabs/graph/parts/Inside.vue";
let renderer: Renderer;

before(async () => {
  renderer = await Renderer.start();
});
after(async () => {
  await renderer.close();
});

interface Recorded {
  answers: { asked: string; answer: unknown }[];
}

const RECORDED = JSON.parse(readFileSync(join(UI, "tests", "cockpit", "fixtures", "ep-7", "10789", "whole.json"), "utf8")) as Recorded;
const answer = <T>(asked: (path: string) => boolean): T => RECORDED.answers.find((one) => asked(one.asked))!.answer as T;
const TREE = answer<RunTreeOne>((path) => path.endsWith("/tree"));
const NODES = answer<NodeViewPage>((path) => path === "/v1/nodes");
const ACCOUNTS = answer<AccountViewPage>((path) => path === "/v1/accounts");
const NAMES = { nodes: NODES.items, accounts: ACCOUNTS.items };
const AT = TREE.at;

const agent = (name: string): AgentView => TREE.item.agents.find((view) => view.agent.name === name)!;
const FINISH = agent("finish");
const COORDINATOR = agent("coordinator");

/** An event as a list gives it, read by the build. */
const item = (event: Event): EventItem => ({ state: "read", cursor: `c-${event.id}`, again: false, event, stored_version: event.version });

/** The compactions of the golden log of `ep-7` up to the time of the recorded tree. */
const LOGGED: EventItem[] = readFileSync(join(UI, "..", "crates", "hive-testkit", "logs", "ep-7", "events.jsonl"), "utf8")
  .split("\n")
  .filter((line) => line.includes('"session.compacted"'))
  .map((line) => JSON.parse(line) as Event)
  .filter((event) => event.at <= AT)
  .map(item);

/** An event of `kind` of an agent of the tree, made here. */
function made(id: string, kind: string, at: string, data: Record<string, unknown>, view: AgentView = FINISH, session?: string): EventItem {
  return item({
    id,
    at,
    node: NODES.items[0]!.node,
    source: "hook",
    run: TREE.item.run.run.id,
    agent: view.agent.id,
    session: session ?? view.current ?? null,
    turn: null,
    actor: null,
    kind,
    version: 1,
    data,
  });
}

const USES: Uses = {
  tools: [
    { tool: "Read", class: "read", calls: 40, failures: 0, time: 30_000 },
    { tool: "Grep", class: "read", calls: 12, failures: 1, time: 45_000 },
    { tool: "Edit", class: "write", calls: 9, failures: 2, time: 150_000 },
    { tool: "tracker_find", class: "connector:tracker", calls: 4, failures: 0, time: 8_000 },
    { tool: "tracker_note", class: "connector:tracker", calls: 2, failures: 1, time: 3_000 },
    { tool: "wiki_page", class: "connector:wiki", calls: 1, failures: 0, time: 1_000 },
    { tool: "odd_tool", class: null, calls: 3, failures: 3, time: 0 },
  ],
};

const SKILLS: EventItem[] = [
  made("s1", "skill.loaded", "2030-01-07T15:10:00.000Z", { harness_id: "call-1", skill: "review" }),
  made("s2", "skill.loaded", "2030-01-07T14:20:00.000Z", { harness_id: null, skill: "tools:deploy" }),
  made("s3", "skill.loaded", "2030-01-07T16:05:00.000Z", { harness_id: "call-2", skill: "review" }),
  made("s4", "skill.loaded", "2030-01-07T16:30:00.000Z", { harness_id: "call-3", skill: "review" }),
];

test("the timeline of finish in ep-7 holds ten bars and nine rotations with their causes", () => {
  const timeline = timelineOf(TREE.item, FINISH.agent.id, [], false, NAMES, AT, "UTC");
  assert.equal(timeline.bars.length, 10);
  assert.deepEqual(
    timeline.bars.map((bar) => bar.generation),
    ["g1", "g2", "g3", "g4", "g5", "g6", "g7", "g8", "g9", "g10"],
  );
  assert.equal(timeline.bars[0]!.rotation, null);
  assert.deepEqual(
    timeline.bars.slice(1).map((bar) => bar.rotation),
    Array<string>(9).fill("context"),
  );
  assert.equal(timeline.from, Date.parse("2030-01-07T14:18:00.000Z"));
  assert.equal(timeline.to, Date.parse("2030-01-07T16:59:00.000Z"));
  // The bars follow each other and fill the timeline: the first starts at its left, the last ends at its right.
  assert.equal(timeline.bars[0]!.left, 0);
  const last = timeline.bars[9]!;
  assert.ok(Math.abs(last.left + last.width - 100) < 1e-9);
  for (const [index, bar] of timeline.bars.entries()) {
    if (index > 0) assert.equal(bar.from, timeline.bars[index - 1]!.to);
    assert.equal(bar.live, false);
  }
});

test("a compaction stands on the bar of its session with the context before and after", () => {
  const logged = timelineOf(TREE.item, COORDINATOR.agent.id, LOGGED, false, NAMES, AT, "UTC");
  assert.equal(logged.compactions.length, 6);
  assert.equal(logged.compactions[0]!.words, "context not reported");
  assert.equal(logged.compactions[0]!.time, "13:20");
  const session = FINISH.current!;
  const sized = timelineOf(
    TREE.item,
    FINISH.agent.id,
    [
      made("k1", "session.compacted", "2030-01-07T16:50:00.000Z", { context_before: 171_000, context_after: 21_000 }),
      made("k2", "session.compacted", "2030-01-07T16:55:00.000Z", { context_before: 1_948_760, context_after: null }),
      // A compaction of another agent's session stands on no bar of this one.
      made("k3", "session.compacted", "2030-01-07T16:51:00.000Z", { context_before: 1, context_after: 1 }, COORDINATOR),
    ],
    false,
    NAMES,
    AT,
    "UTC",
  );
  assert.deepEqual(
    sized.compactions.map((mark) => [mark.session, mark.generation, mark.time, mark.words]),
    [
      [session, "g10", "16:50", "171k to 21k"],
      [session, "g10", "16:55", "1.9M to not reported"],
    ],
  );
  const bar = sized.bars.find((one) => one.session === session)!;
  for (const mark of sized.compactions) assert.ok(mark.left >= bar.left && mark.left <= bar.left + bar.width, `${mark.left} on ${bar.left}+${bar.width}`);
});

test("the table says each generation with its start, its end, its time, its causes, its placement and its figures", () => {
  const timeline = timelineOf(TREE.item, FINISH.agent.id, [], false, NAMES, AT, "UTC");
  assert.equal(timeline.rows.length, 10);
  assert.deepEqual(timeline.rows[0], {
    id: TREE.item.sessions.find((one) => one.session.agent === FINISH.agent.id && one.session.generation === 1)!.session.id,
    generation: "g1",
    started: "14:18",
    ended: "14:34",
    duration: "16m",
    began: "first",
    cause: "rotated",
    tier: "sonnet-5.5",
    account: "",
    node: "laptop",
    compactions: "0",
    context: "ctx 7%",
    requests: "62 req",
    cost: "$2.78",
  });
  const last = timeline.rows[9]!;
  assert.deepEqual([last.generation, last.began, last.cause, last.duration, last.requests, last.cost], ["g10", "context", "closed", "17m", "68 req", "$3.05"]);
});

test("a later session that no rotation started began as continued, and never as first", () => {
  const continued: RunTreeOne["item"] = {
    ...TREE.item,
    sessions: TREE.item.sessions.map((one) =>
      one.session.agent === FINISH.agent.id && one.session.generation === 2 ? { ...one, session: { ...one.session, rotation: null } } : one,
    ),
  };
  const timeline = timelineOf(continued, FINISH.agent.id, [], false, NAMES, AT, "UTC");
  assert.deepEqual(
    timeline.rows.slice(0, 3).map((row) => [row.generation, row.began]),
    [
      ["g1", "first"],
      ["g2", "continued"],
      ["g3", "context"],
    ],
  );
});

test("the times of the table are in the zone of the installation, with the day where it is not the day of the answer", () => {
  const vienna = timelineOf(TREE.item, FINISH.agent.id, [], false, NAMES, AT, "Europe/Vienna");
  assert.deepEqual([vienna.rows[0]!.started, vienna.rows[0]!.ended], ["15:18", "15:34"]);
  // At 22:25 UTC it is the next day in a zone eight hours ahead, so a time of the day before says its day.
  const ahead = timelineOf(TREE.item, FINISH.agent.id, [], false, NAMES, AT, "Asia/Singapore");
  assert.equal(ahead.rows[0]!.started, "Mon 7 Jan 22:18");
  assert.equal(ahead.rows[9]!.ended, "00:59");
});

test("the live session ends at the time of the answer and says live", () => {
  const timeline = timelineOf(TREE.item, COORDINATOR.agent.id, LOGGED, false, NAMES, AT, "UTC");
  assert.equal(timeline.bars.length, 1);
  const bar = timeline.bars[0]!;
  assert.equal(bar.live, true);
  assert.equal(bar.to, Date.parse(AT));
  assert.equal(timeline.to, Date.parse(AT));
  const row = timeline.rows[0]!;
  assert.deepEqual([row.started, row.ended, row.duration, row.cause, row.compactions], ["10:00", "live", "12h25m", "", "6"]);
});

test("an agent in its parent's session has no bar of its own", () => {
  const hosted: RunTreeOne["item"] = {
    ...TREE.item,
    agents: [...TREE.item.agents, { ...FINISH, agent: { ...FINISH.agent, id: "hosted-1", hosting: "in_session" }, current: null, generations: 0 }],
  };
  const timeline = timelineOf(hosted, "hosted-1", LOGGED, false, NAMES, AT, "UTC");
  assert.deepEqual([timeline.bars, timeline.rows, timeline.compactions], [[], [], []]);
});

test("the tools stand under their classes with the sums of the class from the same answer", () => {
  const lists = listsOf(USES, ...pages([]), AT, "UTC");
  assert.deepEqual(
    lists.classes.map((block) => block.name),
    ["read", "write", "connector:tracker", "connector:wiki", UNCLASSIFIED],
  );
  assert.deepEqual(lists.classes[0], {
    name: "read",
    calls: "52",
    failures: "1",
    time: "1m",
    tools: [
      { tool: "Read", calls: "40", failures: "0", time: "<1m" },
      { tool: "Grep", calls: "12", failures: "1", time: "<1m" },
    ],
  });
  assert.deepEqual([lists.classes[1]!.calls, lists.classes[1]!.failures, lists.classes[1]!.time], ["9", "2", "2m"]);
});

test("a tool with no class stands under unclassified", () => {
  const lists = listsOf(USES, ...pages([]), AT, "UTC");
  const block = lists.classes.find((one) => one.name === "unclassified")!;
  assert.deepEqual(
    block.tools.map((line) => line.tool),
    ["odd_tool"],
  );
  assert.ok(!lists.classes.some((one) => one.tools.some((line) => line.tool === "odd_tool") && one !== block));
});

test("an MCP server is a class connector of its tools and says how many it called", () => {
  const lists = listsOf(USES, ...pages([]), AT, "UTC");
  assert.deepEqual(lists.servers, [
    { server: "tracker", called: "2 tools called" },
    { server: "wiki", called: "1 tool called" },
  ]);
});

test("a skill says its first load and how many loads", () => {
  const unread: EventItem = { state: "unread", cursor: "c-u", again: false, unread: { text: "{}", stated: {} } as never };
  const lists = listsOf(USES, ...pages([...SKILLS, unread, ...LOGGED]), AT, "UTC");
  assert.deepEqual(lists.skills, [
    { skill: "tools:deploy", first: "14:20", loads: "1 load" },
    { skill: "review", first: "15:10", loads: "3 loads" },
  ]);
  assert.equal(lists.moreSkills, false);
});

test("a page of events that was cut says that there are more", async () => {
  assert.equal(timelineOf(TREE.item, COORDINATOR.agent.id, LOGGED, true, NAMES, AT, "UTC").more, true);
  assert.equal(listsOf(USES, ...pages(SKILLS, { skills: true }), AT, "UTC").moreSkills, true);
  const html = await renderer.render(INSIDE, props(FINISH, { tools: [] }, SKILLS, "c-next"));
  assert.match(html, /some compactions are not listed/);
  assert.match(html, /it may have loaded more skills/);
  const whole = await renderer.render(INSIDE, props(FINISH, { tools: [] }, SKILLS, null));
  assert.doesNotMatch(whole, /some compactions are not listed|it may have loaded more skills/);
});

test("what the agent was given is said as not recorded and never as an empty list", async () => {
  assert.equal(listsOf(USES, ...pages(SKILLS), AT, "UTC").given, null);
  for (const uses of [USES, { tools: [] }]) {
    const html = await renderer.render(INSIDE, props(FINISH, uses, [], null));
    const given = /<section class="given"[^>]*>([\s\S]*?)<\/section>/.exec(html)?.[1] ?? "";
    assert.ok(given.includes(GIVEN_NOT_RECORDED.replaceAll("'", "&#39;")), given);
    assert.doesNotMatch(given, /<ul|<ol|<table|<li/);
  }
});

/** The sessions of finish in the tree, by their generation, and the generation of each by its id. */
const FINISH_SESSIONS = TREE.item.sessions.filter((one) => one.session.agent === FINISH.agent.id).map((one) => one.session);
const FINISH_GENERATIONS = new Map(FINISH_SESSIONS.map((one) => [one.id as string, one.generation]));
const sessionOf = (generation: number) => FINISH_SESSIONS.find((one) => one.generation === generation)!;
/** The start of the session of finish of `generation`, and a report of `source` on a start. */
const startOf = (generation: number) => made(`start-g${generation}`, "session.started", sessionOf(generation).started_at, {}, FINISH, sessionOf(generation).id);
const report = (id: string, about: string, at: string, on: Record<string, unknown>, session?: string) =>
  made(id, "session.given", at, { about, on: { kind: "started", ...on } }, FINISH, session);

test("the reports on one start add: each list is what any of them states, and a fact one leaves out takes nothing away", async () => {
  const events = [
    startOf(1),
    startOf(2),
    // The hook states every fact of g2; a second source, a minute later, states its tools alone.
    report("g2-hook", "start-g2", "2030-01-07T14:00:00.000Z", { tools: ["Bash"], servers: ["tracker"], skills: ["review"], permission_mode: "default" }),
    report("g2-otel", "start-g2", "2030-01-07T14:01:00.000Z", { tools: ["Read", "Bash"] }),
    // g1 is reported after g2, and states its tools and servers empty, its skills and mode not at all.
    report("g1-hook", "start-g1", "2030-01-07T14:02:00.000Z", { tools: [], servers: [] }),
    report("g1-otel", "start-g1", "2030-01-07T14:03:00.000Z", { tools: [] }),
    ...SKILLS,
  ];
  const lists = listsOf(USES, ...pages(events), AT, "UTC", FINISH_GENERATIONS);
  assert.deepEqual(
    lists.given!.map(({ at: _, ...line }) => line),
    [
      { session: "g1", tools: "none", servers: "none", skills: NOT_REPORTED, mode: NOT_REPORTED },
      { session: "g2", tools: "Bash, Read", servers: "tracker", skills: "review", mode: "default" },
    ],
    "in the order of the generations, the lists added, none only where every stated list is empty",
  );
  assert.deepEqual(lists.unreported, FINISH_SESSIONS.map((one) => one.generation).filter((generation) => generation > 2).sort((a, b) => a - b).map((generation) => `g${generation}`));
  const later = listsOf(USES, ...pages([...events, report("g2-late", "start-g2", "2030-01-07T14:05:00.000Z", { permission_mode: "plan" })]), AT, "UTC", FINISH_GENERATIONS);
  assert.equal(later.given![1]!.mode, "plan", "the mode is that of the latest report that states it");
  assert.equal(later.given![1]!.tools, "Bash, Read");
  assert.equal(lists.skills.length, 2, "the skills are read beside it");
  const html = await renderer.render(INSIDE, props(FINISH, USES, events, null));
  const section = /<section class="given"[^>]*>([\s\S]*?)<\/section>/.exec(html)?.[1] ?? "";
  assert.match(section, /<li>\s*g2, reported at [^:]+:[^:]*: tools Bash, Read; MCP servers tracker; skills review; permission mode default\s*<\/li>/);
  assert.match(section, /<li>\s*g1, reported at [^:]+:[^:]*: tools none; MCP servers none; skills not reported; permission mode not reported\s*<\/li>/);
  assert.match(section, /No report says what g3, [^<]* were given\./);
  assert.doesNotMatch(section, /is not recorded/);
});

test("a report is joined to its start by about, and adds nothing where its start is absent or it is about no start", () => {
  const events = [
    startOf(1),
    // The envelope of the report names the session of g3, its start that of g1: the start decides.
    report("g1-hook", "start-g1", "2030-01-07T14:00:00.000Z", { tools: ["Bash"] }, sessionOf(3).id),
    report("lost", "start-g9", "2030-01-07T14:01:00.000Z", { tools: ["Write"] }),
    made("other", "session.given", "2030-01-07T14:02:00.000Z", { about: "start-g1", on: { kind: "compacted", tools: ["Edit"] } }),
  ];
  const lists = listsOf(USES, ...pages(events), AT, "UTC", FINISH_GENERATIONS);
  assert.deepEqual(lists.given!.map((line) => [line.session, line.tools]), [["g1", "Bash"]]);
  assert.ok(lists.unreported.includes("g3"), "the session in the envelope is not the one reported on");
  assert.equal(listsOf(USES, ...pages(events), AT, "UTC").given![0]!.session, "a session", "a session that the tree does not hold");
  assert.equal(listsOf(USES, ...pages(events.slice(1)), AT, "UTC", FINISH_GENERATIONS).given, null, "no report adds where its start is absent");
});

test("where the page of the starts and the reports was cut, the card says that a session may have been given more, and never that nothing is recorded", async () => {
  const events = [startOf(1), report("g1-hook", "start-g1", "2030-01-07T14:00:00.000Z", { tools: ["Bash"] }), ...SKILLS];
  const cut = listsOf(USES, ...pages(events, { given: true }), AT, "UTC", FINISH_GENERATIONS);
  assert.equal(cut.moreGiven, true);
  assert.equal(cut.moreSkills, false, "a cut of the page of what was given says nothing of the skills");
  assert.equal(listsOf(USES, ...pages(events, { skills: true }), AT, "UTC", FINISH_GENERATIONS).moreGiven, false, "nor a cut of the skills of what was given");
  const html = await renderer.render(INSIDE, props(FINISH, USES, events, null, "c-more"));
  const section = /<section class="given"[^>]*>([\s\S]*?)<\/section>/.exec(html)?.[1] ?? "";
  assert.match(section, /<li>\s*g1, reported at [^<]*tools Bash;/);
  assert.match(section, /No report says what g2, [^<]* were given in the events read\./);
  assert.match(section, /than one page holds: a session may have been given more than this says\./);
  const whole = await renderer.render(INSIDE, props(FINISH, USES, events, null));
  assert.doesNotMatch(whole, /than one page holds: a session may|given in the events read/);
  const none = await renderer.render(INSIDE, props(FINISH, USES, [startOf(1)], null, "c-more"));
  const unread = /<section class="given"[^>]*>([\s\S]*?)<\/section>/.exec(none)?.[1] ?? "";
  assert.ok(!unread.includes(GIVEN_NOT_RECORDED.replaceAll("'", "&#39;")), "a cut page never says that nothing is recorded");
  assert.match(unread, /than one page holds: no report among those read says what a session was given\./);
});

test("the open card says its tokens by class, its generations and what it used", async () => {
  assert.deepEqual(tokensOf(COORDINATOR), [
    { name: "input", count: "3.5M" },
    { name: "output", count: "704k" },
    { name: "cache read", count: "70.4M" },
    { name: "cache written", count: "0" },
  ]);
  // The cache written is the sum of the writes of every lifetime, and not the number of lifetimes.
  const written: AgentView = {
    ...COORDINATOR,
    tokens: {
      ...COORDINATOR.tokens,
      cache_write: [
        { lifetime: 300_000, tokens: 40_000 },
        { lifetime: 3_600_000, tokens: 2_500 },
      ],
    },
  };
  assert.deepEqual(tokensOf(written)[3], { name: "cache written", count: "42k" });
  assert.deepEqual([tokenWords(0), tokenWords(999), tokenWords(1_000), tokenWords(999_999), tokenWords(1_000_000)], ["0", "999", "1k", "999k", "1M"]);
  const html = await renderer.render(INSIDE, props(FINISH, USES, SKILLS, null));
  assert.match(html, /<h3>finish<\/h3>/);
  assert.match(html, /<button type="button">Close<\/button>/);
  assert.equal([...html.matchAll(/<tr data-id="/g)].length, 10);
  assert.match(html, /<th scope="rowgroup">connector:tracker<\/th>/);
  assert.match(html, /<li>tracker: 2 tools called<\/li>/);
  assert.match(html, /<li>review: first at 15:10, 3 loads<\/li>/);
  // The drawing is for the eye alone: the table and the lists say it to a reader.
  assert.match(html, /<div class="track" aria-hidden="true">/);
  assert.match(html, /title="g2, after a rotation for context"/, "the timeline words a rotation as the strip does");
  const hosted = await renderer.render(INSIDE, props({ ...FINISH, agent: { ...FINISH.agent, id: "hosted-1", hosting: "in_session" } }, { tools: [] }, [], null));
  assert.match(hosted, /This agent runs in its parent&#39;s session, and has no session of its own\./);
});

/** Whether an event is of the kinds of the page of what the sessions were given. */
const ofGiven = (item: EventItem): boolean => item.state === "read" && (GIVEN_KINDS as readonly string[]).includes(item.event.kind);

/** The two pages of events of the open card, as the load asks them: its compactions and its skills,
 * and the starts and the reports on them, each with whether it was cut. */
function pages(events: readonly EventItem[], more: { skills?: boolean; given?: boolean } = {}): [EventsRead, EventsRead] {
  return [
    { items: events.filter((item) => !ofGiven(item)), more: more.skills ?? false },
    { items: events.filter(ofGiven), more: more.given ?? false },
  ];
}

/** The props of the open card of `view` in the recorded load, with what it loaded: `events` on the
 * two pages of the load, cut after `next` and `givenNext`. */
function props(view: AgentView, uses: Uses, events: EventItem[], next: string | null, givenNext: string | null = null): Record<string, unknown> {
  const usesOne: UsesOne = { cursor: "c-uses", at: AT, item: uses };
  const [skills, given] = pages(events);
  const page: EventPage = { cursor: "c-events", at: AT, items: [...skills.items], next };
  const givenPage: EventPage = { cursor: "c-given", at: AT, items: [...given.items], next: givenNext };
  const inside = { agent: view.agent.id, uses: usesOne, events: page, given: givenPage };
  const loaded: RunLoaded = {
    run: TREE.item.run.run.id,
    tree: TREE,
    nodes: NODES,
    accounts: ACCOUNTS,
    others: [],
    failed: [],
    findings: { at: AT, cursor: "c-findings", items: [], narrowed: null, next: null },
    inside,
    chosen: null,
    outside: false,
    cursor: TREE.cursor,
    held: [{ part: "tree", cursor: TREE.cursor }],
    at: AT,
    taken: 0,
  };
  return { loaded, inside, view, zone: "UTC" };
}
