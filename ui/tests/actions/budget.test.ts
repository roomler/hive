// The budgets on the page: the amount of a cap and the words, which are held to those of the command line
// (`crates/hive-tui/src/actions/budget.rs`), the list, the command that the page sends and what it says after it, and
// the list and the form drawn. The daemon is a fake that the test answers; the clicks of a person are the flows of
// `ends/`.

import assert from "node:assert/strict";
import { readFileSync } from "node:fs";
import { after, before, test } from "node:test";

import { ref } from "vue";

import { Refused, Unreached } from "../../src/api/client.ts";
import type { BudgetAccepted, BudgetOf, CapPage, CostSum, EventPage, ProjectView, StandingCap } from "../../src/api/generated.ts";
import { Press } from "../../src/api/press.ts";
import type { Shell } from "../../src/shell/context.ts";
import { all, type Mark } from "../../src/shell/live/marks.ts";
import { Budgets, budgetsOf, CHANGED, GAP_MS, MAY_STAND, NOT_LOOKED, NOT_YET, OPEN_GAP_MS, type Read, SHOWN } from "../../src/tabs/cockpit/actions/budget/budgets.ts";
import * as says from "../../src/tabs/cockpit/actions/budget/says.ts";
import { SEND_MS } from "../../src/tabs/cockpit/actions/commands.ts";
import { AGAIN_MS } from "../../src/tabs/cockpit/actions/follow.ts";
import { HandClock } from "../kit/clock.ts";
import { Renderer } from "../kit/render.ts";
import { drawn } from "./within.ts";

/** The source of the words of the command line, with a text of Rust as one of the page. */
const RUST = readFileSync(new URL("../../../crates/hive-tui/src/actions/budget.rs", import.meta.url), "utf8").replaceAll("\r\n", "\n");
const textOf = (rust: string): string => rust.replaceAll('\\"', '"').replace(/\\u\{([0-9a-f]+)\}/g, (_, sign: string) => String.fromCodePoint(Number.parseInt(sign, 16)));
const rust = (name: string): string => {
  const [, text] = new RegExp(`pub const ${name}: &str =\\s*"((?:[^"\\\\]|\\\\.)*)";`).exec(RUST) ?? [];
  assert.ok(text !== undefined, `${name} is a text of the command line`);
  return textOf(text);
};

const PROJECT = "019af463-8f9b-7002-8203-040506070801";
const RUN = "019af463-8f9b-7001-8203-040506070802";
const ACCOUNT = "019af463-8f9b-7009-8203-040506070803";
const EVENT = "019af463-8f9b-7007-8203-040506070804";

/** What `names` of the command line say, as the source lists them. */
const list = (names: string): string[] => names.split(",").map((name) => rust(name.trim()));
const constant = (name: string): string[] => list(new RegExp(`pub const ${name}: \\[&str; \\d+\\] = \\[([^\\]]*)\\]`).exec(RUST)![1]!);

test("the page says of a budget what the command line says, by its place and by the level", () => {
  for (const name of ["WRITTEN", "GOES_ON", "ZERO", "NOT_COUNTING_HELD"] as const) assert.equal(says[name], rust(name), name);
  assert.deepEqual(says.WHAT, constant("WHAT"));
  assert.deepEqual(says.WHAT_OF_ACCOUNT, constant("WHAT_OF_ACCOUNT"));
  // The rows of the table, each with the places and the level that it is of, and the text that it says.
  const rows = [...RUST.matchAll(/\((Place::[\w:| ]+), Router::(\w+)\) => \{?\s*of\([^;{}]*?([A-Z_]{4,})\)/g)].flatMap(([, places, router, name]) => [...places!.matchAll(/Place::(\w+)/g)].map(([, place]) => [place!.toLowerCase(), router!.toLowerCase(), rust(name!)] as const));
  assert.equal(rows.length, 15, "three places at five levels");
  const levels: Record<string, unknown[]> = { shadow: ["shadow"], advise: ["advise"], enforce: ["enforce"], refused: [null], unknown: ["other", "plan", "toString", undefined] };
  for (const [place, router, words] of rows) for (const level of levels[router]!) assert.deepEqual(says.routerSays(level as CapPage["level"], [place as says.Kind]), [words], `${place} at ${level}`);
});

test("over a list each place that stands there has its words, and none twice or against another", () => {
  const both = (level: CapPage["level"]): string[] => says.routerSays(level, ["run", "project", "account", "project"]);
  assert.deepEqual(both("shadow"), [says.IN_SHADOW, says.ACCOUNT_HOLDS_NONE]);
  assert.deepEqual(both("advise"), [says.ASKED, says.ACCOUNT_HOLDS_NONE]);
  assert.deepEqual(both("enforce"), [says.ACCOUNT_STOPS_ALL], "no launch goes, under the budget of a project either");
  assert.deepEqual(both(null), [says.ACCOUNT_RULES_UNREAD], "which says all of the other");
  assert.deepEqual(both("other"), [says.LEVEL_UNKNOWN, says.ACCOUNT_LEVEL_UNKNOWN]);
  assert.deepEqual(says.routerSays("shadow", []), []);
  const at = (level: CapPage["level"], ...items: StandingCap[]): string[] => says.doesAt(pageOf(items, { level }), "project");
  const account = cap({ place: { kind: "account", account: ACCOUNT } });
  assert.deepEqual(at("enforce", cap(), account), [says.ACCOUNT_STOPS_ALL], "so the form of a project says it too");
  assert.deepEqual(at("enforce", cap()), [says.HELD_TO]);
  assert.deepEqual(at("advise", cap(), account), [says.ASKED], "and no more than its own where that holds");
  assert.deepEqual(says.kindsOf(pageOf([cap(), account])), ["project", "account"]);
  // Nothing asks the cap of an account that stands in the file of the accounts alone, so it stops no launch.
  const file = cap({ place: { kind: "account", account: ACCOUNT }, stands: { kind: "accounts_file", file: "accounts.toml" }, set: null });
  assert.deepEqual(at("enforce", cap(), file), [says.HELD_TO]);
  assert.deepEqual(at("enforce", cap(), file, account), [says.ACCOUNT_STOPS_ALL]);
  const over = (level: CapPage["level"], ...items: StandingCap[]): string[] => says.routerSays(level, says.kindsOf(pageOf(items, { level })));
  assert.deepEqual(over("enforce", cap(), file), [says.HELD_TO], "nor does the list say that nothing starts");
  assert.deepEqual(over("enforce", file), []);
  assert.deepEqual(over("advise", file), [says.ACCOUNT_HOLDS_NONE]);
  assert.deepEqual([says.beside(["account"]), says.beside(["account", "run"])], [says.WHAT_OF_ACCOUNT, says.WHAT]);
});

test("what a place spent and what that leaves is said as the command line says it", () => {
  const sum = (money: number, unpriced = 0): CostSum => ({ money, unpriced });
  const day = "so nothing is left for the rest of this day. The next day has the whole cap again.";
  const life = "so nothing is left, and no new day gives it more.";
  for (const words of [day, life]) assert.ok(RUST.includes(`{said}, ${words}`), words);
  const held = { money: 15_000_000, since: "2026-12-22T08:59:00.000Z" };
  for (const [cap, spent, kind, said] of [
    [10_000_000, sum(9_000_000), "project", "Today it has spent $9.00, so $1.00 is left."],
    [10_000_000, sum(9_000_000), "account", "Today it has spent $9.00, so $1.00 is left."],
    [10_000_000, sum(9_000_000), "run", "So far it has spent $9.00, so $1.00 is left."],
    [10_000_000, sum(9_999_999), "run", "So far it has spent $9.99, so less than a cent is left."],
    [10_000_000, sum(9_000_000, 2), "run", "So far it has spent at least $9.00 (2 requests of unknown cost), so at most $1.00 is left."],
    [10_000_000, sum(10_000_000), "project", `Today it has spent $10.00, ${day}`],
    [10_000_000, sum(12_000_000), "run", `So far it has spent $12.00, ${life}`],
    [0, sum(12_000_000), "project", `Today it has spent $12.00. ${says.ZERO}`],
    [10_000_000, null, "project", "What it has spent is not known here."],
    [0, null, "run", `What it has spent is not known here. ${says.ZERO}`],
  ] as const)
    assert.equal(says.ofLeft(cap, spent === null ? null : { spent, estimate: 0, held: null }, kind), said);
  // What is left is what the router has for new work, as the row of the list and the contract say it.
  for (const [cap, known, said] of [
    [300_000_000, { spent: sum(200_000_000), estimate: 0, held }, "Today it has spent $200.00, and $15.00 is held for work that was placed, so $85.00 is left."],
    [300_000_000, { spent: sum(200_000_000, 2), estimate: 2_500_000, held }, "Today it has spent at least $200.00 (2 requests of unknown cost), and the requests of unknown cost are weighed at $2.50, and $15.00 is held for work that was placed, so at most $82.50 is left."],
    [210_000_000, { spent: sum(200_000_000), estimate: 0, held }, "Today it has spent $200.00, and $15.00 is held for work that was placed, so nothing is left now."],
    [200_000_000, { spent: sum(200_000_000), estimate: 0, held }, `Today it has spent $200.00, ${day}`],
    [300_000_000, { spent: sum(200_000_000) }, "Today it has spent $200.00, not counting what running sessions still hold."],
    [200_000_000, { spent: sum(200_000_000) }, `Today it has spent $200.00, ${day}`],
  ] as const)
    assert.equal(says.ofLeft(cap, known, "project"), said);
});

test("an amount is read, and refused, as the command line does", () => {
  const taken = [...RUST.matchAll(/^ {12}\("([^"]*)", ([0-9_]+), "([^"]*)"\),$/gm)];
  assert.ok(taken.length > 5, `${taken.length} amounts of the command line are taken`);
  for (const [, text, micros, said] of taken) {
    const cap = Number(micros!.replaceAll("_", ""));
    assert.deepEqual(says.amount(text!), { cap }, text);
    assert.equal(says.exact(cap), said, text);
    assert.deepEqual(says.amount(says.written(cap)), { cap }, `${says.written(cap)} in the field is the same cap`);
  }
  const WHY: Record<string, RegExp> = {
    NoCurrency: /^The amount names no currency\./,
    OtherCurrency: /^".+" is no currency that a budget counts in/su,
    NotDecimal: /^That is no amount/,
    TooFine: /^The amount has more than 6 places/,
    TooLarge: /^The amount is more than Hive counts/,
  };
  const refused = [...RUST.matchAll(/^ {12}\("([^"]*)", (?:NoAmount::(\w+)|(other)\([^)]*\))\),$/gm)];
  assert.ok(refused.length > 20, `${refused.length} amounts of the command line are refused`);
  for (const [, text, why, other] of refused) {
    const read = says.amount(textOf(text!));
    assert.ok("why" in read, text);
    assert.match(read.why, WHY[other === undefined ? why! : "OtherCurrency"]!, text);
    assert.ok(read.why.endsWith(says.WRITTEN), text);
  }
});

/** A cap of a command at a project, with what `more` changes of it. */
const cap = (more: Partial<StandingCap> = {}): StandingCap => ({
  place: { kind: "project", project: PROJECT },
  counts_as: null,
  cap: 250_000_000,
  unit: "money",
  per: "day",
  stands: { kind: "command" },
  set: { event: EVENT, at: "2026-12-20T09:00:00.000Z", by: EVENT },
  reached: null,
  figures: {
    span: { from: "2026-12-21T23:00:00.000Z", until: "2026-12-22T23:00:00.000Z" },
    spent: { money: 229_129_999, unpriced: 0 },
    estimate: 0,
    unpriced_models: [],
    held: null,
    left: 20_870_001,
  },
  ...more,
});
const figures = (more: Partial<NonNullable<StandingCap["figures"]>>): StandingCap["figures"] => ({ ...cap().figures!, ...more });
const pageOf = (items: StandingCap[], more: Partial<CapPage> = {}): CapPage => ({ at: "2026-12-22T09:00:00.000Z", level: "shadow", items, left_out: 0, unweighed: [], ...more });
const PROJECTS = [{ project: { id: PROJECT }, path: "media/ep-7" }] as ProjectView[];
const NAMES: says.Names = { projects: PROJECTS, accounts: [], runs: new Map([[RUN, "glyphs of media/ep-7"]]) };

test("the list says of each cap what was spent, what is left and what it does not know", () => {
  assert.deepEqual(says.rowsOf(pageOf([]), NAMES), []);
  const [one] = says.rowsOf(pageOf([cap()]), NAMES);
  assert.deepEqual(one, {
    key: one!.key,
    name: "project media/ep-7",
    place: { kind: "project", id: PROJECT },
    cap: "$250.00 a day",
    spent: "$229.12",
    left: "$20.87",
    alarm: false,
    notes: [],
  });
  const row = (more: Partial<StandingCap>): says.Row => says.rowsOf(pageOf([cap(more)]), NAMES)[0]!;
  const run = row({ place: { kind: "run", run: RUN }, per: "run", counts_as: EVENT });
  assert.equal(run.name, `run glyphs of media/ep-7, now part of run ${EVENT}`);
  assert.equal(run.cap, "$250.00 a run");
  assert.deepEqual(run.notes, []);
  assert.deepEqual(row({ per: "run" }).notes, ["It holds each run of the project by itself."]);
  assert.equal(row({ place: { kind: "account", account: ACCOUNT } }).cap, "$250.00 a day");
  const spent = row({ reached: EVENT, figures: figures({ spent: { money: 251_000_000, unpriced: 0 }, left: 0 }) });
  assert.deepEqual([spent.left, spent.alarm, spent.notes], ["nothing", true, ["It was reached."]]);
  const reached = row({ reached: EVENT });
  assert.deepEqual([reached.left, reached.alarm], ["$20.87", true]);
  const gone = row({ figures: figures({ left: 0 }) });
  assert.deepEqual([gone.left, gone.alarm, gone.notes], ["nothing", true, []], "nothing left is an alarm, reached or not");
  assert.equal(row({ figures: figures({ left: 9_999 }) }).left, "less than a cent");
  const unpriced = row({
    figures: figures({ spent: { money: 1_000_000, unpriced: 3 }, estimate: 2_500_000, unpriced_models: [{ model: "model-of-a-test", by: null }], held: { money: 15_000_000, since: "2026-12-22T08:59:00.000Z" } }),
  });
  assert.equal(unpriced.spent, "at least $1.00 (3 requests of unknown cost)");
  assert.equal(unpriced.left, "at most $20.87", "the daemon weighed the requests of unknown cost, and nobody knows them");
  assert.equal(row({ figures: figures({ spent: { money: 1, unpriced: 3 }, left: 9_999 }) }).left, "less than a cent");
  assert.deepEqual(unpriced.notes, [
    "The requests of unknown cost are weighed at $2.50: no table names a price for model-of-a-test.",
    "$15.00 is held for work that was placed and has not spent yet.",
  ]);
  const unknown = row({ figures: null });
  assert.deepEqual([unknown.spent, unknown.left, unknown.alarm], ["not known", "not known", false], "no figures are not nothing spent");
});

test("a row keeps its key whatever comes or goes before it, and no two have the same", () => {
  const keys = (...items: StandingCap[]): string[] => says.rowsOf(pageOf(items), NAMES).map(({ key }) => key);
  const run = cap({ place: { kind: "run", run: RUN }, per: "run" });
  const file = cap({ stands: { kind: "project_file", file: "media/.hive/project.toml" }, set: null });
  const [own] = keys(cap());
  assert.deepEqual(keys(run, cap()).slice(1), [own], "so the focus stays on its button");
  assert.deepEqual(keys(cap({ cap: 1, set: { event: RUN, at: "2026-12-20T09:00:00.000Z", by: EVENT } })), [own], "another cap at the place is the same row");
  const unsaid = cap({ stands: null, set: null });
  const all = keys(run, cap(), file, { ...file, per: "run" }, unsaid, unsaid, unsaid);
  assert.equal(new Set(all).size, 7, "also where the daemon does not say where they stand");
});

test("two places that are called the same are told apart by their ids", () => {
  const projects = [...PROJECTS, { project: { id: EVENT }, path: "media/ep-7" }, { project: { id: RUN }, path: "media" }] as ProjectView[];
  const names = { projects, accounts: [], runs: new Map([[RUN, "glyphs of media"], [EVENT, "glyphs of media"], [PROJECT, "sounds of media"]]) };
  const of = (kind: says.Kind, id: string): string => says.nameOf({ kind, id }, names);
  assert.equal(of("project", PROJECT), "project media/ep-7 (06070801)");
  assert.equal(of("project", RUN), "project media");
  assert.equal(of("run", EVENT), "run glyphs of media (06070804)");
  assert.equal(of("run", PROJECT), "run sounds of media");
});

test("a cap of a file is not changed on the page, and a word of a later revision is named as one", () => {
  const row = (more: Partial<StandingCap>): says.Row => says.rowsOf(pageOf([cap(more)]), NAMES)[0]!;
  const file = row({ place: { kind: "account", account: ACCOUNT }, stands: { kind: "accounts_file", file: "accounts.toml" }, set: null });
  assert.equal(file.place, null);
  assert.equal(file.name, `account ${ACCOUNT}`, "an account that nothing names is its id");
  assert.deepEqual(file.notes, ["It stands in the file accounts.toml, and is changed there.", "No session is held to it yet."]);
  const later = row({ place: { kind: "swarm" }, unit: "share", per: "week", stands: { kind: "organisation" } } as unknown as Partial<StandingCap>);
  assert.deepEqual([later.place, later.name, later.cap, later.spent], [null, "a place that this page does not know", "in a unit that this page does not know", "not known"]);
  assert.deepEqual(later.notes, ["It was set in a way that this page does not know."]);
  const shares = row({ unit: "share" as StandingCap["unit"], figures: figures({ spent: { money: 1, unpriced: 2 }, estimate: 5_000_000, held: { money: 15_000_000, since: "2026-12-22T08:59:00.000Z" } }) });
  assert.deepEqual([shares.place, shares.left, shares.notes], [null, "not known", []], "no amount is said of a cap that counts something else, and it has no button");
  assert.deepEqual(says.missing(pageOf([])), []);
  assert.equal(says.missing(pageOf([], { left_out: 2, unweighed: null })).length, 2);
});

const settled = async (): Promise<void> => {
  for (let i = 0; i < 30; i += 1) await Promise.resolve();
};
const ACCEPTED = { command: "c", event: EVENT, cursor: "m1.ab.9", binds: [], unweighed: [] } as unknown as BudgetAccepted;
const refused = (status: number, error: string, message: string): Refused => new Refused(status, { error, message, parameter: null, cursor: null } as ConstructorParameters<typeof Refused>[1]);

/** An event of the log that sets the budget of `place`. */
const setting = (id: string, budget: object, cap: number | null, at = "2026-12-22T09:00:05.000Z", run: string | null = null) =>
  ({ state: "read", again: false, cursor: id, stored_version: 1, event: { id, at, kind: "budget.set", run, data: { budget, cap, unit: "money" } } }) as unknown as EventPage["items"][number];
const OF_PROJECT = { kind: "project", project: PROJECT };

/** The budgets of a page over a daemon that the test answers. */
function paged(caps: CapPage | Error, isNarrowed = false) {
  const daemon: { /** Whether the time of each answer goes with the clock. */ isLive?: boolean; caps: CapPage | Error; command: unknown; events: (EventPage["items"][number] | Error)[]; runs: Record<string, unknown>; cost: unknown; pages?: Record<string, unknown> } = {
    caps,
    command: ACCEPTED,
    events: [],
    runs: {},
    cost: { rows: [{ key: [{ by: "account", account: { kind: "listed", account: ACCOUNT } }], amounts: { cost: { money: 7_000_000, unpriced: 0 } } }], total: { cost: { money: 200_000_000, unpriced: 1 } } },
  };
  const clock = new HandClock();
  const listeners = new Set<(mark: Mark) => void>();
  const sent: unknown[] = [];
  const asked: string[] = [];
  const asks: unknown[] = [];
  const api = {
    get: async (id: string, ask?: { values?: { run: string }; query?: object }) => {
      asked.push(id);
      asks.push([id, ask?.query ?? ask?.values]);
      if (id === "caps.list") {
        if (daemon.caps instanceof Error) throw daemon.caps;
        return daemon.isLive ? { ...daemon.caps, at: new Date(Date.parse(daemon.caps.at) + clock.now()).toISOString() } : daemon.caps;
      }
      if (id === "events.list") {
        if (daemon.pages !== undefined) return daemon.pages[(ask?.query as { after?: string }).after ?? ""];
        for (const one of daemon.events) if (one instanceof Error) throw one;
        return { items: daemon.events, next: null };
      }
      if (id === "cost.get") {
        if (daemon.cost instanceof Error) throw daemon.cost;
        return daemon.cost;
      }
      if (id === "accounts.list") return { items: [{ account: { id: ACCOUNT, name: "work" } }] };
      const run = { run: { id: RUN, name: "glyphs" }, project_path: "media/ep-7" };
      if (id !== "runs.get") return { items: [run] };
      const own = await (daemon.runs[ask!.values!.run] ?? run);
      if (own instanceof Error) throw own;
      return { item: own };
    },
    command: async (press: Press, id: string, _: object, body: unknown) => {
      press.use();
      sent.push([id, body]);
      const answer = await daemon.command;
      if (answer instanceof Error) throw answer;
      return answer;
    },
  };
  const live = {
    isHidden: ref(false),
    subscribe: (heard: (mark: Mark) => void) => {
      listeners.add(heard);
      return () => listeners.delete(heard);
    },
  };
  const budgets = new Budgets({ api, live, clock } as unknown as ConstructorParameters<typeof Budgets>[0], () => PROJECTS, () => "Europe/Vienna", () => isNarrowed);
  const marks = (): void => {
    for (const heard of listeners) heard(all());
  };
  /** How often the caps were asked for. */
  const looks = (): number => asked.filter((id) => id === "caps.list").length;
  /** The caps that the page shows, as rows. */
  const rows = (): says.Row[] => {
    const now = budgets.now.value;
    return now.at === "read" ? says.rowsOf(now.page, budgets.names.value) : [];
  };
  /** An event comes, and the page looks again. */
  const again = async (): Promise<void> => {
    marks();
    clock.move(GAP_MS);
    await settled();
  };
  const begins = async (): Promise<void> => {
    budgets.begins();
    clock.move(0);
    await settled();
  };
  const send = async (press = new Press("a control of a test")): Promise<void> => {
    void budgets.send(press);
    await settled();
  };
  /** Time goes by with no event, in steps in which each question has its answer. */
  const waits = async (minutes: number): Promise<void> => {
    for (let n = 0; n < 12 * minutes; n += 1) {
      clock.move(5_000);
      await settled();
    }
  };
  return { budgets, api, daemon, clock, live, sent, asked, asks, again, begins, send, marks, looks, rows, waits };
}

test("a budget is set, changed and taken away by one command each, and said back with what it is no promise of", async () => {
  const { budgets, daemon, sent, begins, again, send } = paged(pageOf([]));
  await begins();
  await send();
  assert.deepEqual(sent, [], "nothing is open");
  budgets.opens(null);
  assert.equal(budgets.waits(), "Choose the project whose budget it is.");
  budgets.writes({ id: PROJECT });
  for (const text of ["", "250", "250eur", "1,000usd", "0.0000001usd"]) {
    budgets.writes({ text });
    assert.ok(budgets.waits()?.endsWith(says.WRITTEN), text);
    await send();
  }
  assert.deepEqual(sent, [], "no amount that does not read is sent");
  budgets.writes({ text: "12.505usd" });
  await send();
  assert.deepEqual(sent, [["budgets.set", { place: { kind: "project", project: PROJECT }, cap: 12_505_000, unit: "money" }]]);
  const [first, ...rest] = budgets.became.value!.words;
  assert.equal(first, "$12.505 on each day is the cap of the project media/ep-7 now.");
  assert.deepEqual(rest.slice(-2), [says.IN_SHADOW, says.GOES_ON], "what a budget does in shadow is said after it was set");
  assert.equal(budgets.open.value, null);
  daemon.caps = pageOf([cap()]);
  await again();
  budgets.opens({ kind: "project", id: PROJECT }, "", true);
  assert.equal(budgets.waits(), null);
  await send();
  assert.deepEqual(sent[1], ["budgets.set", { place: { kind: "project", project: PROJECT }, cap: null, unit: "money" }]);
  assert.equal(budgets.became.value!.words[0], "The budget of the project media/ep-7 is taken away.");
});

test("what another command set meanwhile is read before the page writes over it", async () => {
  const { budgets, daemon, sent, begins, again, send } = paged(pageOf([cap()]));
  await begins();
  budgets.opens({ kind: "project", id: PROJECT }, "300usd");
  daemon.caps = pageOf([cap({ cap: 90_000_000, set: { event: ACCOUNT, at: "2026-12-22T09:00:00.000Z", by: EVENT } })]);
  await again();
  assert.equal(budgets.waits(), CHANGED);
  await send();
  assert.deepEqual(sent, []);
  budgets.anew();
  assert.equal(budgets.waits(), null);
  await send();
  assert.equal(sent.length, 1);
});

test("the other caps that hold the work are named, and so is an answer that does not say them", async () => {
  const { budgets, daemon, begins, send } = paged(pageOf([cap()]));
  await begins();
  const sets = async (command: object): Promise<string[]> => {
    daemon.command = command;
    budgets.opens({ kind: "project", id: PROJECT }, "300usd");
    await send();
    return budgets.became.value!.words.slice(3);
  };
  daemon.events = [setting(EVENT, OF_PROJECT, 300_000_000)];
  daemon.caps = pageOf([cap({ set: { event: RUN, at: "2026-12-20T09:00:00.000Z", by: EVENT } })]);
  const bind = { place: { kind: "project", project: PROJECT }, cap: 40_000_000, unit: "money", per: "day", stands: { kind: "project_file", file: "media/.hive/project.toml" } };
  assert.deepEqual(await sets({ ...ACCEPTED, binds: [bind], unweighed: [{ kind: "run_above" }] }), [
    "These caps hold all of this work too, and this command changed none of them:",
    "$40.00 on each day for the project media/ep-7, in the file media/.hive/project.toml.",
    "One more may hold it, since Hive could not ask everything.",
  ]);
  assert.deepEqual(await sets({ command: "c", event: EVENT, cursor: "m1.ab.9" }), ["The answer does not say which other caps hold the same work."]);
});

test("each refusal is said with the words of the daemon, and a command that brought no answer as not known", async () => {
  for (const error of [
    refused(422, "command_refused", "This command is the person's alone."),
    refused(404, "not_found", "No project has this id."),
    refused(400, "bad_body", "The body does not read."),
    refused(501, "not_built", "This server does not serve it yet."),
    refused(503, "busy", "The daemon is busy."),
  ]) {
    const { budgets, daemon, sent, begins, send } = paged(pageOf([cap()]));
    await begins();
    daemon.command = error;
    budgets.opens({ kind: "project", id: PROJECT }, "300usd");
    await send();
    assert.deepEqual([budgets.became.value?.at, budgets.became.value!.words], ["wrong", [`No budget was set. ${error.problem!.message}`]]);
    assert.equal(sent.length, 1, "the page sends nothing by itself again");
  }
  for (const error of [new Unreached("gone"), refused(500, "internal", "Something broke.")]) {
    const { budgets, daemon, begins, send } = paged(pageOf([cap()]));
    await begins();
    daemon.command = error;
    budgets.opens({ kind: "project", id: PROJECT }, "", true);
    await send();
    assert.equal(budgets.became.value?.at, "wrong");
    assert.ok(budgets.became.value!.words[0]?.endsWith(MAY_STAND));
  }
});

test("a daemon that answers late is waited for half a minute, and its answer does not change the words of a later command", async () => {
  const { budgets, daemon, clock, sent, begins, send } = paged(pageOf([cap()]));
  await begins();
  let answer: (taken: unknown) => void = () => undefined;
  daemon.command = new Promise((done) => (answer = done));
  budgets.opens({ kind: "project", id: PROJECT }, "300usd");
  await send();
  assert.equal(budgets.became.value?.at, "sending");
  budgets.opens({ kind: "project", id: PROJECT }, "400usd");
  assert.equal(budgets.open.value, null, "no second command goes out while one is on its way");
  clock.move(SEND_MS);
  assert.deepEqual(budgets.became.value!.words, [`The daemon did not answer. ${MAY_STAND}`]);
  await settled();
  daemon.command = ACCEPTED;
  budgets.opens({ kind: "project", id: PROJECT }, "400usd");
  await send();
  const words = budgets.became.value!.words;
  answer(ACCEPTED);
  await settled();
  assert.equal(budgets.became.value!.words, words);
  assert.match(words![0]!, /\$400\.00/);
  assert.equal(sent.length, 2);
});

test("a daemon that lists no caps is asked once, and one that fails is asked again while what was read stands", async () => {
  for (const error of [refused(501, "not_built", "Not yet."), refused(404, "not_found", "No route.")]) {
    const { budgets, asked, begins, again } = paged(error);
    await begins();
    assert.deepEqual(budgets.now.value, { at: "not_yet" });
    await again();
    assert.deepEqual(asked, ["caps.list"]);
    budgets.opens(null);
    assert.equal(budgets.open.value, null, "nothing is set where nothing is shown");
  }
  const { budgets, daemon, clock, begins, again } = paged(new Unreached("gone"));
  await begins();
  assert.deepEqual(budgets.now.value, { at: "failed", why: "The budgets were not read. The daemon did not answer." });
  daemon.caps = pageOf([cap()]);
  clock.move(AGAIN_MS);
  await settled();
  const now = (): Read => budgets.now.value;
  assert.deepEqual(now(), { at: "read", page: pageOf([cap()]), late: null });
  daemon.caps = new Unreached("gone");
  await again();
  assert.deepEqual(now(), { at: "read", page: pageOf([cap()]), late: "The budgets were not read anew. The daemon did not answer. What stands here is of 10:00, and the page asks again." });
});

test("a run and an account are called by their names, which are asked for once", async () => {
  const MERGED = "019af463-8f9b-7001-8203-040506070899";
  const caps = pageOf([cap({ place: { kind: "run", run: RUN }, per: "run" }), cap({ place: { kind: "account", account: ACCOUNT } }), cap({ place: { kind: "run", run: MERGED }, per: "run" })]);
  const { rows, asked, begins, again } = paged(caps);
  await begins();
  const names = (): string[] => rows().map((row) => row.name);
  assert.deepEqual(names(), ["run glyphs of media/ep-7", "account work", `run ${MERGED}`], "a run that was taken into another one is not called by the name of that one");
  await again();
  assert.deepEqual(asked.sort(), ["accounts.list", "caps.list", "caps.list", "runs.get", "runs.get"]);
});

test("the list stands before the names came, which are asked for a few at a time", async () => {
  const runs = Array.from({ length: 30 }, (_, n) => `019af463-8f9b-7001-8203-${String(n).padStart(12, "0")}`);
  const { budgets, daemon, clock, rows, asked, begins, again } = paged(pageOf(runs.map((run) => cap({ place: { kind: "run", run }, per: "run" }))));
  const names = (): number => asked.filter((id) => id === "runs.get").length;
  let comes: (run: unknown) => void = () => undefined;
  const first = new Promise((done) => (comes = done));
  for (const run of runs) daemon.runs[run] = first;
  await begins();
  assert.equal(rows().length, 30);
  assert.equal(rows()[0]!.name, `run ${runs[0]}`);
  assert.equal(names(), 4);
  budgets.opens(null);
  clock.move(250);
  await settled();
  assert.equal(names(), 4, "a look meanwhile asks for none twice");
  budgets.close();
  daemon.runs[runs[7]!] = refused(503, "busy", "The daemon is busy.");
  daemon.runs[runs[8]!] = refused(404, "not_found", "No run has this id.");
  comes({ run: { id: runs[0], name: "letters" }, project_path: "media/ep-7" });
  for (let n = 0; n < 20; n += 1) await settled();
  assert.equal(names(), 30);
  assert.equal(rows()[0]!.name, "run letters of media/ep-7");
  await again();
  assert.equal(names(), 31, "only the one that the daemon could not say is asked for again");
});

test("each place is sent as what it is, and said with its own time", async () => {
  const places: [says.Place, BudgetOf, string][] = [
    [{ kind: "project", id: PROJECT }, { kind: "project", project: PROJECT }, "$5.00 on each day is the cap of the project media/ep-7 now."],
    [{ kind: "run", id: RUN }, { kind: "run", run: RUN }, "$5.00 over its whole life is the cap of the run glyphs of media/ep-7 now."],
    [{ kind: "account", id: ACCOUNT }, { kind: "account", account: ACCOUNT }, "$5.00 on each day is the cap of the account work now."],
  ];
  for (const [place, named, said] of places) {
    const { budgets, sent, begins, send } = paged(pageOf([]));
    await begins();
    budgets.opens(null);
    await settled();
    budgets.writes({ kind: place.kind });
    budgets.writes({ id: place.id, text: "5usd" });
    await send();
    assert.ok(budgets.became.value!.words.includes(place.kind === "account" ? says.ACCOUNT_HOLDS_NONE : says.IN_SHADOW));
    assert.deepEqual(sent, [["budgets.set", { place: named, cap: 5_000_000, unit: "money" }]]);
    assert.equal(budgets.became.value!.words[0], said);
  }
});

test("another place is another budget, and a cap of a file is none that a command set", async () => {
  const file = cap({ cap: 40_000_000, stands: { kind: "project_file", file: "media/.hive/project.toml" }, set: null });
  const { budgets, daemon, begins, again } = paged(pageOf([file, cap(), cap({ place: { kind: "account", account: ACCOUNT }, set: { event: RUN, at: "2026-12-20T09:00:00.000Z", by: EVENT } })]));
  await begins();
  budgets.opens(null);
  budgets.writes({ id: PROJECT, text: "5usd" });
  assert.equal(budgets.open.value?.seen, EVENT, "the one of the file stands before it");
  budgets.writes({ kind: "account" });
  budgets.writes({ id: ACCOUNT });
  assert.equal(budgets.open.value?.seen, RUN);
  await settled();
  assert.equal(budgets.waits(), null, "nothing changed");
  daemon.caps = pageOf([file]);
  await again();
  assert.equal(budgets.waits(), CHANGED, "the one of the account was taken away");
  budgets.writes({ kind: "project" });
  budgets.writes({ id: PROJECT });
  assert.equal(budgets.open.value?.seen, null, "a file alone holds the project now");
  assert.equal(says.commanded(pageOf([file]), { kind: "project", id: PROJECT }), null);
  assert.deepEqual(says.besideIt(pageOf([file, cap()]), { kind: "project", id: PROJECT }), ["The file media/.hive/project.toml holds a cap of $40.00 there too, on each day, and no command changes it."]);
});

test("the list is read at once after a command of the page, and every second while the form is open", async () => {
  const { budgets, daemon, clock, begins, send, marks, looks, rows } = paged(pageOf([cap()]));
  await begins();
  const soon = async (): Promise<void> => {
    clock.move(250);
    await settled();
  };
  budgets.opens({ kind: "project", id: PROJECT }, "300usd");
  await soon();
  assert.equal(looks(), 2, "as the form opens");
  marks();
  clock.move(OPEN_GAP_MS);
  await settled();
  assert.equal(looks(), 3, "as an event comes while it is open");
  daemon.caps = pageOf([cap({ cap: 300_000_000 })]);
  await send();
  await soon();
  assert.equal(rows()[0]!.cap, "$300.00 a day");
  const before = looks();
  marks();
  clock.move(OPEN_GAP_MS);
  await settled();
  assert.equal(looks(), before, "once it is closed the events share a look again");
});

test("a command that came right before the own one is said, and so is that the page could not see whether one came", async () => {
  const own = setting(EVENT, OF_PROJECT, 300_000_000);
  const other = (cap: number | null, at?: string) => setting(ACCOUNT, OF_PROJECT, cap, at);
  const replaced = (what: string): string => `Another command came right before this one and ${what}. This one has taken its place.`;
  const seen = setting(RUN, OF_PROJECT, 250_000_000, "2026-12-22T09:00:00.000Z");
  for (const [events, said] of [
    [[seen, own], null],
    [[seen, other(50_000_000), own], replaced("had set the cap to $50.00")],
    [[seen, other(null), own], replaced("had taken the budget away")],
    [[other(50_000_000, "2026-12-22T08:59:59.999Z"), seen, own], null],
    [[seen, own, other(50_000_000)], null],
    [[seen, setting(ACCOUNT, { kind: "account", account: { kind: "listed", account: ACCOUNT } }, 1), setting(ACCOUNT, { kind: "run" }, 1, undefined, RUN), own], null],
    [[seen], NOT_LOOKED],
    [[new Unreached("gone")], NOT_LOOKED],
  ] as [(typeof own | Error)[], string | null][]) {
    const { budgets, daemon, begins, send } = paged(pageOf([cap({ set: { event: RUN, at: "2026-12-22T09:00:00.000Z", by: EVENT } })]));
    await begins();
    daemon.events = events;
    budgets.opens({ kind: "project", id: PROJECT }, "300usd");
    await send();
    assert.equal(budgets.became.value!.words[1], said ?? says.IN_SHADOW);
  }
  for (const [place, budget, run] of [
    [{ kind: "account", id: ACCOUNT }, { kind: "account", account: { kind: "listed", account: ACCOUNT } }, null],
    [{ kind: "run", id: RUN }, { kind: "run" }, RUN],
  ] as const) {
    const { budgets, daemon, begins, send } = paged(pageOf([]));
    await begins();
    daemon.events = [setting(PROJECT, budget, 2_000_000, undefined, run), setting(EVENT, budget, 300_000_000, undefined, run)];
    budgets.opens(place, "300usd");
    await send();
    assert.equal(budgets.became.value!.words[1], replaced("had set the cap to $2.00"));
  }
});

test("a command that the person has read already is not said to have come right before their own one", async () => {
  const at = (second: number): string => `2026-12-22T09:00:0${second}.000Z`;
  const stands = (event: string, second: number): CapPage => pageOf([cap({ set: { event, at: at(second), by: EVENT } })], { at: at(second) });
  const { budgets, daemon, begins, again, send } = paged(stands(RUN, 1));
  await begins();
  budgets.opens({ kind: "project", id: PROJECT }, "300usd");
  // Two commands come while the form stands open, and the person reads what the later one set.
  daemon.caps = stands(ACCOUNT, 4);
  await again();
  assert.equal(budgets.waits(), CHANGED);
  budgets.anew();
  daemon.events = [setting(RUN, OF_PROJECT, 1, at(1)), setting(PROJECT, OF_PROJECT, 2, at(3)), setting(ACCOUNT, OF_PROJECT, 3, at(4)), setting(EVENT, OF_PROJECT, 300_000_000, at(7))];
  await send();
  assert.equal(budgets.became.value!.words[1], says.IN_SHADOW);
});

test("a command with no answer stays one that nobody knows of until the list shows it, and is sent no second time", async () => {
  const set = (event: string, cap_: number): CapPage => pageOf([cap({ cap: cap_, set: { event, at: "2026-12-22T09:00:05.000Z", by: EVENT } })]);
  for (const [takes, shown, said] of [
    [false, set(RUN, 300_000_000), "$300.00 on each day is the cap of the project media/ep-7 now."],
    [false, set(RUN, 50_000_000), null],
    [false, set(EVENT, 300_000_000), null],
    [true, pageOf([]), "The budget of the project media/ep-7 is taken away."],
    [true, set(EVENT, 250_000_000), null],
  ] as const) {
    const { budgets, daemon, clock, begins, send, looks } = paged(pageOf([cap()]));
    await begins();
    daemon.command = new Promise(() => undefined);
    budgets.opens({ kind: "project", id: PROJECT }, takes ? "" : "300usd", takes);
    const press = new Press("a control of a test");
    await send(press);
    assert.equal(press.givenUp, false);
    clock.move(SEND_MS - 1);
    await settled();
    const before = looks();
    daemon.caps = shown;
    clock.move(1);
    assert.equal(press.givenUp, true, "the client sends it no second time");
    assert.deepEqual(budgets.became.value, { at: "wrong", words: [`The daemon did not answer. ${MAY_STAND}`] });
    assert.doesNotMatch(MAY_STAND, /shows what stands/);
    clock.move(250);
    await settled();
    assert.equal(looks(), before + 1, "the list is read at once");
    if (said === null) assert.equal(budgets.became.value?.at, "wrong");
    else assert.deepEqual([budgets.became.value?.at, ...budgets.became.value!.words.slice(0, 3)], ["taken", SHOWN, NOT_LOOKED, said]);
  }
});

test("half a minute after an answer nothing more is said of the command", async () => {
  for (const [command, at] of [[ACCEPTED, "taken"], [refused(404, "not_found", "No project has this id."), "wrong"]] as const) {
    const { budgets, daemon, clock, begins, send } = paged(pageOf([]));
    await begins();
    daemon.command = command;
    daemon.events = [setting(EVENT, OF_PROJECT, 0)];
    daemon.caps = pageOf([cap({ cap: 0 })]);
    budgets.opens(null);
    budgets.writes({ id: PROJECT, text: "0usd" });
    const press = new Press("a control of a test");
    await send(press);
    const said = budgets.became.value;
    assert.equal(said?.at, at);
    assert.equal(said?.words.includes(says.ZERO), at === "taken", "a cap of nothing is said to be one");
    clock.move(SEND_MS);
    await settled();
    assert.equal(budgets.became.value, said);
    assert.equal(press.givenUp, false);
  }
});

test("a budget that another command changed is not taken away, and the form does not outlive the visit", async () => {
  const { budgets, daemon, sent, begins, again, send } = paged(pageOf([cap()]));
  await begins();
  budgets.opens({ kind: "project", id: PROJECT }, "", true);
  daemon.caps = pageOf([cap({ cap: 90_000_000, set: { event: ACCOUNT, at: "2026-12-22T09:00:00.000Z", by: EVENT } })]);
  await again();
  assert.equal(budgets.waits(), CHANGED);
  await send();
  assert.deepEqual(sent, []);
  budgets.anew();
  daemon.command = refused(404, "not_found", "No project has this id.");
  await send();
  assert.equal(sent.length, 1);
  assert.deepEqual(budgets.became.value?.words, ["Nothing was taken away. No project has this id."]);
  budgets.opens({ kind: "project", id: PROJECT }, "5usd");
  budgets.ends();
  assert.equal(budgets.open.value, null);
});

test("the log is read on to the own command, page after page", async () => {
  const { budgets, daemon, asks, begins, send } = paged(pageOf([cap({ set: { event: RUN, at: "2026-12-22T09:00:00.000Z", by: EVENT } })]));
  await begins();
  const first = { items: [setting(ACCOUNT, OF_PROJECT, 50_000_000)], next: "m1.ab.10" };
  daemon.pages = { "": first, "m1.ab.10": { items: [setting(EVENT, OF_PROJECT, 300_000_000)], next: null } };
  budgets.opens({ kind: "project", id: PROJECT }, "300usd");
  await send();
  assert.match(budgets.became.value!.words[1]!, /had set the cap to \$50\.00/);
  assert.equal(asks.filter((one) => (one as unknown[])[0] === "events.list").length, 2);
  daemon.pages = { "": first, "m1.ab.10": { ...first, next: "m1.ab.10" } };
  budgets.opens({ kind: "project", id: PROJECT }, "300usd");
  await send();
  assert.equal(budgets.became.value!.words[1], NOT_LOOKED, "a log with no end is given up");
});

test("what is said of a command goes as the list shows another budget or another level, and with the next visit", async () => {
  const at = (event: string, of: number, more: Partial<CapPage> = {}): CapPage => pageOf([cap({ cap: of, set: { event, at: "2026-12-22T09:00:05.000Z", by: EVENT } })], more);
  const before = at(RUN, 250_000_000);
  const mine = at(EVENT, 300_000_000);
  for (const [takes, lists, stays] of [
    [false, [mine, mine], true],
    [false, [mine, at(ACCOUNT, 50_000_000)], false],
    [false, [at(ACCOUNT, 50_000_000)], false],
    [false, [mine, pageOf([])], false],
    [false, [mine, pageOf([], { left_out: 1 })], true],
    [false, [mine, at(EVENT, 300_000_000, { level: "advise" })], false],
    [false, [before], true],
    [false, [before, before], false],
    [false, [before, mine], true],
    [true, [pageOf([]), pageOf([])], true],
    [true, [pageOf([]), at(ACCOUNT, 50_000_000)], false],
    [true, [before], true],
  ] as [boolean, CapPage[], boolean][]) {
    const { budgets, daemon, clock, begins, send, again } = paged(before);
    await begins();
    daemon.events = [setting(EVENT, OF_PROJECT, takes ? null : 300_000_000)];
    budgets.opens({ kind: "project", id: PROJECT }, takes ? "" : "300usd", takes);
    clock.move(250);
    await settled();
    daemon.caps = lists[0]!;
    await send();
    assert.equal(budgets.became.value?.at, "taken");
    clock.move(250);
    await settled();
    for (const list of lists.slice(1)) {
      daemon.caps = list;
      await again();
    }
    assert.equal(budgets.became.value !== null, stays, JSON.stringify([takes, lists]));
  }
  for (const [command, stays] of [[ACCEPTED, false], [refused(404, "not_found", "No project has this id."), false], [new Unreached("gone"), true], [new Promise(() => undefined), true]] as const) {
    const { budgets, daemon, begins, send } = paged(before);
    await begins();
    daemon.command = command;
    budgets.opens({ kind: "project", id: PROJECT }, "300usd");
    await send();
    budgets.ends();
    budgets.begins();
    assert.equal(budgets.became.value !== null, stays, "what nobody knows yet is still said");
  }
});

test("an answer that comes after half a minute is the answer, whatever the list shows after it", async () => {
  const theirs = pageOf([cap({ cap: 300_000_000, set: { event: EVENT, at: "2026-12-22T09:00:05.000Z", by: EVENT } })]);
  for (const [late, first] of [
    [ACCEPTED, "$300.00 on each day is the cap of the project media/ep-7 now."],
    [refused(404, "not_found", "No project has this id."), "No budget was set. No project has this id."],
  ] as const) {
    const { budgets, daemon, clock, begins, send, rows } = paged(pageOf([cap({ set: { event: RUN, at: "2026-12-20T09:00:00.000Z", by: EVENT } })]));
    await begins();
    let answer: (taken: unknown) => void = () => undefined;
    daemon.command = new Promise((done) => (answer = done));
    budgets.opens({ kind: "project", id: PROJECT }, "300usd");
    await send();
    clock.move(SEND_MS);
    await settled();
    assert.equal(budgets.became.value?.at, "wrong");
    answer(late);
    await settled();
    assert.equal(budgets.became.value!.words[0], first);
    daemon.caps = theirs;
    clock.move(250);
    await settled();
    assert.equal(rows()[0]!.cap, "$300.00 a day", "the list shows what the command had asked for");
    assert.equal(budgets.became.value!.words[0], first);
  }
});

test("the list is read each minute with no event, with projects chosen more often while the form is open, and not on a hidden page", async () => {
  const { budgets, clock, live, begins, waits, looks } = paged(pageOf([cap()]), true);
  await begins();
  await waits(3);
  assert.equal(looks(), 4);
  live.isHidden.value = true;
  await waits(3);
  assert.equal(looks(), 4);
  live.isHidden.value = false;
  clock.move(0);
  await settled();
  assert.equal(looks(), 5, "at once as it is shown again");
  budgets.opens({ kind: "project", id: PROJECT }, "300usd");
  clock.move(250);
  await settled();
  const before = looks();
  clock.move(GAP_MS);
  await settled();
  assert.equal(looks(), before + 1);
  for (const [chosen, more] of [[[PROJECT], 1], [null, 0]] as const) {
    const own = paged(pageOf([cap()]));
    const shell = { api: { ...own.api }, live: own.live, clock: own.clock, projects: ref(PROJECTS), installation: ref({ zone: "Europe/Vienna" }), chosen: ref(chosen) } as unknown as Shell;
    const shown = budgetsOf(shell);
    assert.equal(budgetsOf(shell), shown, "one for each shell");
    shown.begins();
    own.clock.move(0);
    await settled();
    shown.opens({ kind: "project", id: PROJECT }, "300usd");
    own.clock.move(250);
    await settled();
    const before = own.looks();
    own.clock.move(GAP_MS);
    await settled();
    assert.equal(own.looks(), before + more, "the shell says which projects are chosen, and every event comes where none is");
  }
  const whole = paged(pageOf([cap()]));
  await whole.begins();
  await whole.waits(3);
  assert.equal(whole.looks(), 4);
  // The person wrote the level into the file of rules, which no event says.
  whole.daemon.caps = pageOf([cap()], { level: "advise" });
  await whole.waits(1);
  const now = whole.budgets.now.value;
  assert.deepEqual(now.at === "read" ? says.routerSays(now.page.level, says.kindsOf(now.page)) : [], [says.ASKED]);
});

test("a command with no answer that the list shows is held against the log as well", async () => {
  const { budgets, daemon, begins, send, again } = paged(pageOf([cap()]));
  await begins();
  daemon.command = new Unreached("gone");
  budgets.opens({ kind: "project", id: PROJECT }, "300usd");
  await send();
  assert.equal(budgets.became.value?.at, "wrong");
  daemon.events = [setting(ACCOUNT, OF_PROJECT, 50_000_000), setting(RUN, OF_PROJECT, 300_000_000)];
  daemon.caps = pageOf([cap({ cap: 300_000_000, set: { event: RUN, at: "2026-12-22T09:00:05.000Z", by: EVENT } })]);
  await again();
  assert.deepEqual(budgets.became.value!.words.slice(0, 2), [SHOWN, "Another command came right before this one and had set the cap to $50.00. This one has taken its place."]);
});

test("a list that was asked for before the command was sent does not show that it was taken", async () => {
  const { budgets, daemon, clock, begins, send, looks } = paged(pageOf([cap()]));
  await begins();
  const theirs = pageOf([cap({ cap: 300_000_000, set: { event: RUN, at: "2026-12-22T09:00:05.000Z", by: EVENT } })]);
  let comes: (page: CapPage) => void = () => undefined;
  daemon.caps = new Promise<CapPage>((done) => (comes = done)) as unknown as CapPage;
  budgets.opens({ kind: "project", id: PROJECT }, "300usd");
  clock.move(250);
  await settled();
  const before = looks();
  daemon.command = new Unreached("gone");
  clock.move(1);
  await send();
  daemon.caps = new Promise(() => undefined) as unknown as CapPage;
  comes(theirs);
  await settled();
  assert.equal(budgets.now.value.at === "read" && budgets.now.value.page, theirs);
  assert.equal(budgets.became.value?.at, "wrong", "somebody else had set the same cap");
  daemon.caps = theirs;
  clock.move(250);
  await settled();
  assert.ok(looks() > before, "another look follows the one that ran");
});

test("a day that ends and what is held are read anew at that time with no event", async () => {
  const until = "2026-12-22T09:30:30.000Z";
  const of = (more: object): CapPage => pageOf([cap({ reached: EVENT, figures: figures({ span: { from: "2026-12-21T09:30:30.000Z", until }, left: 0, ...more }) })]);
  const day = paged(of({}));
  day.daemon.isLive = true;
  await day.begins();
  await day.waits(30);
  assert.equal(day.looks(), 31, "each minute, and nothing ends before");
  day.daemon.caps = new Unreached("gone");
  day.clock.move(30_000);
  assert.deepEqual([day.rows()[0]!.spent, day.rows()[0]!.left, day.rows()[0]!.alarm, day.rows()[0]!.notes], ["not known", "not known", false, []], "the spend of the day before is none of the day that runs");
  await settled();
  assert.equal(day.looks(), 32, "at the end of the day, ahead of the minute");
  day.daemon.caps = pageOf([cap({ figures: figures({ spent: { money: 0, unpriced: 0 }, left: 250_000_000 }) })]);
  day.clock.move(AGAIN_MS);
  await settled();
  assert.equal(day.rows()[0]!.left, "$250.00");

  const held = paged(pageOf([cap({ figures: figures({ held: { money: 1, since: "2026-12-22T08:54:30.000Z" } }) })]));
  held.daemon.isLive = true;
  await held.begins();
  await held.waits(4);
  assert.equal(held.looks(), 5);
  held.daemon.caps = pageOf([cap()]);
  held.clock.move(30_000);
  await settled();
  assert.equal(held.looks(), 6, "what is held counts for ten minutes");

  held.budgets.ends();
  assert.equal(held.clock.waiting, 0, "nothing is left of a page that the person left");
});

test("a hidden page reads nothing that no event asks for", async () => {
  const until = "2026-12-22T09:30:30.000Z";
  const { daemon, live, clock, begins, again, waits, looks, rows } = paged(pageOf([cap({ figures: figures({ span: { from: "2026-12-21T09:30:30.000Z", until } }) })]));
  await begins();
  live.isHidden.value = true;
  await waits(31);
  assert.equal(looks(), 1);
  assert.equal(rows()[0]!.spent, "not known", "the figures of the day before go all the same");
  daemon.caps = new Unreached("gone");
  await again();
  await waits(60);
  assert.equal(looks(), 2, "a look that failed is not tried again");
  daemon.caps = pageOf([cap()], { at: "2026-12-22T10:30:30.000Z" });
  live.isHidden.value = false;
  clock.move(0);
  await settled();
  assert.equal(looks(), 3);
  assert.equal(rows()[0]!.spent, "$229.12");
});

test("a look that fails long after the page opened is tried again, and the old figures are said to be old", async () => {
  const { budgets, daemon, clock, begins, again, waits, looks } = paged(pageOf([cap()]));
  await begins();
  await waits(120);
  const before = looks();
  daemon.caps = refused(503, "busy", "The daemon is busy.");
  await again();
  await waits(60);
  assert.ok(looks() - before > 50, `${looks() - before} looks in an hour`);
  const now = budgets.now.value;
  assert.match(now.at === "read" ? now.late! : "", /The daemon is busy\. What stands here is of 10:00, and the page asks again\./);
  daemon.caps = pageOf([]);
  await waits(1);
  assert.deepEqual(budgets.now.value, { at: "read", page: pageOf([]), late: null });
  daemon.caps = new Unreached("gone");
  await again();
  const failed = looks();
  clock.move(AGAIN_MS);
  await settled();
  assert.equal(looks(), failed + 1, "the first new try after one that read comes soon again");
});

test("what a place with no cap spent today is asked for as the form names it", async () => {
  const { budgets, daemon, asks, begins } = paged(pageOf([cap({ figures: null }), cap({ place: { kind: "account", account: RUN } })], { at: "2026-12-21T23:30:00.000Z" }));
  await begins();
  const spent = async (kind: says.Kind, id: string) => {
    budgets.writes({ kind });
    budgets.writes({ id });
    await settled();
    return budgets.spent.value;
  };
  budgets.opens(null);
  assert.deepEqual(await spent("project", PROJECT), { id: PROJECT, sum: { money: 200_000_000, unpriced: 1 } });
  const today = { from: "2026-12-22", to: "2026-12-22" };
  const costs = (): unknown[] => asks.filter((one) => (one as unknown[])[0] === "cost.get");
  assert.deepEqual(costs(), [["cost.get", { ...today, project: [PROJECT] }]], "the day in the zone of the installation");
  assert.deepEqual(await spent("account", ACCOUNT), { id: ACCOUNT, sum: { money: 7_000_000, unpriced: 0 } });
  assert.deepEqual(costs().at(-1), ["cost.get", { ...today, by: ["account"] }]);
  assert.equal(await spent("account", RUN), null, "the list says it");
  assert.equal(await spent("run", RUN), null, "the API has no sum of a run with those below it");
  assert.equal(costs().length, 2);
  daemon.cost = new Unreached("gone");
  assert.deepEqual(await spent("project", PROJECT), { id: PROJECT, sum: null });
  let comes: (cost: unknown) => void = () => undefined;
  daemon.cost = new Promise((done) => (comes = done));
  await spent("project", PROJECT);
  daemon.cost = { rows: [], total: { cost: { money: 1, unpriced: 0 } } };
  await spent("account", ACCOUNT);
  comes({ rows: [], total: { cost: { money: 200_000_000, unpriced: 0 } } });
  assert.deepEqual(await spent("account", ACCOUNT), { id: ACCOUNT, sum: { money: 0, unpriced: 0 } }, "the answer on the place before is not that of this one");
});

test("what that place spent is asked for anew while the form is open, and at the end of the day", async () => {
  const { budgets, daemon, clock, asks, begins, marks } = paged(pageOf([], { at: "2026-12-22T22:58:59.000Z" }));
  await begins();
  const cost = (money: number): object => ({ rows: [], total: { cost: { money, unpriced: 0 } } });
  const costs = (): unknown[] => asks.filter((one) => (one as unknown[])[0] === "cost.get").map((one) => ((one as unknown[])[1] as { from: string }).from);
  daemon.cost = cost(1);
  budgets.opens({ kind: "project", id: PROJECT }, "5usd");
  await settled();
  daemon.cost = cost(2);
  marks();
  clock.move(OPEN_GAP_MS);
  await settled();
  assert.equal(budgets.spent.value?.sum?.money, 1, "not with each event");
  clock.move(GAP_MS);
  await settled();
  marks();
  clock.move(OPEN_GAP_MS);
  await settled();
  assert.equal(budgets.spent.value?.sum?.money, 2);
  assert.deepEqual(costs(), ["2026-12-22", "2026-12-22"]);
  daemon.caps = pageOf([], { at: "2026-12-22T22:59:30.000Z" });
  marks();
  clock.move(OPEN_GAP_MS);
  await settled();
  daemon.cost = new Promise(() => undefined);
  daemon.caps = pageOf([], { at: "2026-12-22T23:00:00.000Z" });
  clock.move(30_000);
  await settled();
  assert.equal(budgets.spent.value, null, "the spend of the day before is none of the day that runs");
  assert.equal(costs().at(-1), "2026-12-23");
});

let renderer: Renderer;
before(async () => (renderer = await Renderer.start()));
after(() => renderer.close());
const FOLDER = "/src/tabs/cockpit/actions/budget/";

test("the list and the form are drawn with what stands, and a cap of a file has no button", async (t) => {
  const file = cap({ cap: 40_000_000, stands: { kind: "project_file", file: "media/.hive/project.toml" }, set: null });
  const list = (items: StandingCap[], waits = false): Promise<string> => drawn(renderer, `${FOLDER}List.vue`, { page: pageOf(items), names: NAMES, waits });
  const draft = { kind: "project", id: PROJECT, text: "300usd", takes: false, fixed: true, seen: EVENT, at: "2026-12-22T09:00:00.000Z" };
  const form = (more: object, waits: string | null = null, props: object = {}): Promise<string> => drawn(renderer, `${FOLDER}Form.vue`, { draft: { ...draft, ...more }, page: pageOf([cap()]), late: null, names: NAMES, runs: [RUN], spent: null, waits, ...props });
  const empty = await list([]);
  assert.match(empty, /No budget stands\./);
  assert.match(empty, /Set a budget/);
  assert.equal((await list([file])).match(/<button/g)?.length, 1, "the one that sets a new one");
  const off = (html: string): number => html.match(/aria-disabled="true"/g)?.length ?? 0;
  assert.deepEqual([off(await list([cap()])), off(await list([cap()], true))], [0, 3], "no button of the list opens anything while a command is on its way");
  const set = await form({});
  const plain = (html: string): string => html.replaceAll("&#39;", "'").replaceAll("&quot;", '"').replaceAll("&lt;", "<").replaceAll("&gt;", ">");
  const openly = (html: string): string => plain(html.replace(/<details[^]*<\/details>/, ""));
  const said = openly(set);
  for (const words of ["The budget of the project media/ep-7: $300.00 on each day.", "The cap is $250.00 on each day until now.", "Today it has spent $229.12, so $70.87 is left.", says.IN_SHADOW, says.GOES_ON]) assert.ok(said.includes(words), words);
  assert.ok(said.indexOf(says.IN_SHADOW) < said.indexOf("The cap is"), "what the router does stands ahead of the rest");
  for (const words of says.WHAT) assert.ok(plain(set).includes(words), words);
  assert.ok(openly(await list([cap()])).includes(says.IN_SHADOW), "it stands over the caps");
  const caps = plain(await list([cap()]));
  for (const words of says.WHAT) assert.ok(caps.includes(words), `under the list: ${words}`);
  const account = cap({ place: { kind: "account", account: ACCOUNT } });
  const mixed = openly(await list([cap(), account]));
  assert.ok(mixed.includes(says.IN_SHADOW) && mixed.includes(says.ACCOUNT_HOLDS_NONE), "each place that stands there has its words over the list");
  const ofAccount = { kind: "account", id: ACCOUNT, fixed: false };
  const before = plain(await form(ofAccount));
  assert.ok(openly(before).indexOf(says.ACCOUNT_HOLDS_NONE) > 0 && openly(before).indexOf(says.ACCOUNT_HOLDS_NONE) < before.indexOf("<input"), "that a budget of an account holds nothing stands ahead of the amount");
  assert.ok(!before.includes(says.IN_SHADOW) && !before.includes(says.HARNESS), "and nothing that is so of another place alone");
  assert.ok(!empty.includes(says.IN_SHADOW), "and nowhere where no cap stands");
  const unnamed = { id: RUN, fixed: false, kind: "run" };
  assert.ok(openly(await form(unnamed)).includes("No budget of a command stands there.</p>"));
  const beside = openly(await form({ text: "20usd" }, null, { page: pageOf([file]), spent: null }));
  assert.ok(beside.includes("The file media/.hive/project.toml holds a cap of $40.00 there too"), "a cap of a file is named before the press");
  assert.ok(beside.includes("so nothing is left for the rest of this day"), "a cap under what was spent is said to leave nothing");
  const asked = openly(await form({ text: "20usd" }, null, { page: pageOf([]), spent: { id: PROJECT, sum: { money: 200_000_000, unpriced: 0 } } }));
  assert.ok(asked.includes("Today it has spent $200.00, so nothing is left"), "what the place spent is said where no cap stood");
  const other = openly(await form({ text: "20usd" }, null, { page: pageOf([]), spent: { id: RUN, sum: { money: 200_000_000, unpriced: 0 } } }));
  assert.ok(other.includes("What it has spent is not known here.") && !other.includes("$200.00"), "the spend of another place is not taken for that of this one");
  const holding = openly(await form({ text: "300usd" }, null, { page: pageOf([cap({ figures: figures({ held: { money: 15_000_000, since: "2026-12-22T08:59:00.000Z" } }) })]) }));
  assert.ok(holding.includes("Today it has spent $229.12, and $15.00 is held for work that was placed, so $55.87 is left."), "the form says what the row says");
  assert.match(openly(await form({}, null, { late: "The budgets were not read anew." })), /<div role="status">\s*<p class="alarm">The budgets were not read anew\.<\/p>/, "a reading that failed is told to whoever does not see it");
  t.assert.snapshot([await list([cap(), file]), set, await form({ takes: true }), await form({ id: null, fixed: false, text: "" }, "Choose the project whose budget it is.")].join("\n\n"));
});

test("how far the budgets were read is said in a live region, and as what goes on while it does", async () => {
  const panel = await drawn(renderer, `${FOLDER}Panel.vue`, {}, {}, { projects: ref(PROJECTS), chosen: ref(null), installation: ref({ zone: "Europe/Vienna" }) });
  assert.match(panel, /aria-busy="true"/);
  assert.match(panel, /<div role="status">\s*<p[^>]*>The budgets are being read\.<\/p>/);
});

test("a daemon that lists no caps yet is said on the page", () => {
  assert.match(NOT_YET, /hive steer budget/);
});
