// Tests of the live smoke's comparison. Run: node --test tools/canary/*.test.mjs
// No network: the provider's answers are invented files of fixtures/, and the forge and the
// provider are stand-ins.
import { test } from "node:test";
import assert from "node:assert/strict";
import fs from "node:fs";
import os from "node:os";
import path from "node:path";
import { fileURLToPath } from "node:url";
import { PROJECT } from "./bench.mjs";
import { costOf } from "./hive.mjs";
import {
  microDollars,
  agrees,
  askReport,
  checkedPage,
  compare,
  compareDays,
  federationOf,
  hiveNights,
  noComparison,
  providerStep,
  providerToken,
  providerTotals,
  streak,
  windowOf,
  COMPARISON,
  MAPPING,
  NIGHTS,
  PROVIDER,
  WINDOW,
  WITHIN,
} from "./smoke.mjs";

const here = path.dirname(fileURLToPath(import.meta.url));
const provider = path.join(here, "fixtures", "provider");
const answer = (/** @type {string} */ name) => JSON.parse(fs.readFileSync(path.join(provider, name), "utf8"));
/** The invented id of the canary's key, which the invented reports were asked for. */
const KEY = "apikey_canary_0001";
/** The invented ids of federation, as the variable of the repository names them. */
const FEDERATION = JSON.stringify({ audience: "https://example.invalid/audience", organization: "00000000-0000-4000-8000-0000000000a1", rule: "fdrl_invented0001", key: KEY });

/** A folder of its own for a test, removed after it. */
const scratch = (/** @type {import("node:test").TestContext} */ t) => {
  const folder = fs.mkdtempSync(path.join(os.tmpdir(), "canary-smoke-"));
  t.after(() => fs.rmSync(folder, { recursive: true, force: true }));
  return folder;
};

/** The row of a day in a report of the fixtures, which the provider ranks by what was spent. */
const rowOf = (/** @type {any} */ report, /** @type {string} */ day) => {
  const row = report.data.find((/** @type {any} */ one) => one.starting_at === `${day}T00:00:00Z`);
  assert.ok(row, day);
  return row;
};

/** A row of the first day of 2030 in a report, with the metrics given. */
const rowWith = (/** @type {"cost" | "usage"} */ report, /** @type {unknown} */ metrics, group = { api_key_id: KEY }) => ({ starting_at: "2030-01-01T00:00:00Z", ending_at: "2030-01-02T00:00:00Z", group, [report]: metrics });

/** Metrics of a row that hold every figure, each nothing. */
const nil = {
  cost: { currency: "USD", amount: "0.000000", list_amount: "0.000000", requests: 0 },
  usage: { uncached_input_tokens: 0, cache_creation: { ephemeral_1h_input_tokens: 0, ephemeral_5m_input_tokens: 0 }, cache_read_input_tokens: 0, output_tokens: 0, total_tokens: 0, server_tool_use: { web_search_requests: 0 }, requests: 0 },
};

/** The provider's totals of each day of the reports, where they cover it. */
const providerDays = (/** @type {unknown} */ cost, /** @type {unknown} */ usage, /** @type {string[]} */ days) =>
  new Map(days.flatMap((day) => {
    const totals = providerTotals(cost, usage, day, KEY);
    return totals === null ? [] : [[day, totals]];
  }));

/** Totals one in a hundred above the given ones, as Hive's that agree. */
const near = (/** @type {import("./smoke.mjs").Totals} */ totals) =>
  /** @type {import("./smoke.mjs").Totals} */ (Object.fromEntries(Object.entries(totals).map(([name, value]) => [name, Math.round(value * 1.01)])));

test("an amount of the provider, a decimal number of cents, becomes micro-dollars without floating point", () => {
  assert.equal(microDollars("0"), 0);
  assert.equal(microDollars("12"), 120_000);
  assert.equal(microDollars("4.25"), 42_500);
  assert.equal(microDollars("0.000001"), 0);
  assert.equal(microDollars("0.01"), 100);
  assert.equal(microDollars("0.123456"), 1_235);
  assert.equal(microDollars("0.00005"), 1, "a half micro-dollar is rounded up");
  assert.equal(microDollars("0.0000499999"), 0);
  // 0.1 + 0.2 is no 0.3 in floating point; in micro-dollars it is.
  assert.equal(microDollars("0.1") + microDollars("0.2"), microDollars("0.3"));
  assert.equal(microDollars("900719925474"), 9_007_199_254_740_000);
  assert.throws(() => microDollars("9007199254740"), /exactly/);
  assert.throws(() => microDollars("-1"), /decimal number of cents/);
  assert.throws(() => microDollars("1e3"), /decimal number of cents/);
  assert.throws(() => microDollars(" 1"), /decimal number of cents/);
});

test("two figures agree within two in a hundred of the provider's, and nothing agrees only with nothing", () => {
  assert.equal(WITHIN, 20_000);
  assert.equal(NIGHTS, 7);
  assert.ok(agrees(102, 100));
  assert.ok(agrees(98, 100));
  assert.ok(!agrees(103, 100));
  assert.ok(!agrees(97, 100));
  assert.ok(agrees(0, 0));
  assert.ok(!agrees(1, 0));
  assert.ok(!agrees(0, 1));
  assert.ok(agrees(1_020_000, 1_000_000) && !agrees(1_020_001, 1_000_000), "the bound is exact, with no rounding");
});

test("a day agrees where every total agrees", () => {
  const hive = { money: 40_500, input: 1_000, output: 200, cacheRead: 30_000, cacheWrite: 5_000 };
  assert.ok(compare("2020-01-03", hive, { ...hive, money: 41_000 }).agrees);
  const off = compare("2020-01-03", hive, { ...hive, output: 400 });
  assert.ok(!off.agrees);
  assert.deepEqual(off.rows.filter((r) => !r.agrees).map((r) => r.total), ["output"]);
  assert.deepEqual(off.rows.map((r) => r.total), ["money", "input", "output", "cacheRead", "cacheWrite"]);
});

test("the provider's totals of a day are read from its reports of cost and of tokens for one key", () => {
  const [cost, usage] = [answer("cost.json"), answer("usage.json")];
  // The amount is the one at list price, 3.500000 cents, and not the one after a discount; the writes
  // to the cache are summed over their lifetimes.
  assert.deepEqual(providerTotals(cost, usage, "2030-01-01", KEY), { money: 35_000, input: 1_300, output: 250, cacheRead: 32_000, cacheWrite: 5_000 });
  assert.deepEqual(providerTotals(cost, usage, "2030-01-08", KEY), { money: 49_986, input: 1_377, output: 257, cacheRead: 32_700, cacheWrite: 5_000 });
  // A day that both reports cover and that holds nothing is nothing; a day before the reports too.
  const later = (/** @type {any} */ report) => ({ ...report, data_refreshed_at: "2030-01-10T05:00:00Z" });
  assert.deepEqual(providerTotals(later(cost), later(usage), "2030-01-09", KEY), { money: 0, input: 0, output: 0, cacheRead: 0, cacheWrite: 0 });
  // Every row of a day is summed: a day that the provider splits in two has the same totals.
  const split = (/** @type {any} */ report, /** @type {(row: any) => void} */ first, /** @type {(row: any) => void} */ second) => {
    const two = structuredClone(report);
    const row = rowOf(two, "2030-01-01");
    const other = structuredClone(row);
    first(row);
    second(other);
    two.data.unshift(other);
    return two;
  };
  const cost2 = split(cost, (row) => (row.cost.list_amount = "3.100000"), (row) => (row.cost.list_amount = "0.400000"));
  const usage2 = split(usage, (row) => (row.usage = { ...nil.usage, uncached_input_tokens: 1_000, output_tokens: 250, cache_read_input_tokens: 32_000 }), (row) => (row.usage = { ...nil.usage, uncached_input_tokens: 300, cache_creation: { ephemeral_1h_input_tokens: 1_000, ephemeral_5m_input_tokens: 4_000 } }));
  assert.deepEqual(providerTotals(cost2, usage2, "2030-01-01", KEY), providerTotals(cost, usage, "2030-01-01", KEY));
});

test("an answer of the provider of another form than its page describes is an error that says so, and never a total of nothing", () => {
  const [cost, usage] = [answer("cost.json"), answer("usage.json")];
  const totals = (/** @type {unknown} */ one, /** @type {unknown} */ other) => providerTotals(one, other, "2030-01-01", KEY);
  // The form of the provider's older reports: a list of days, each with its results. Read as rows,
  // it would hold no figure, and each day would be one without use.
  const older = (/** @type {any} */ report, /** @type {"cost" | "usage"} */ name) => ({ ...report, data: report.data.map((/** @type {any} */ row) => ({ starting_at: row.starting_at, ending_at: row.ending_at, results: [{ api_key_id: KEY, ...row[name] }] })) });
  assert.throws(() => totals(older(cost, "cost"), usage), /report of cost has not the form that its page describes: a row holds no group with an api_key_id/);
  assert.throws(() => totals(cost, older(usage, "usage")), /report of usage has not the form that its page describes/);
  /** @type {[RegExp, (report: any) => void][]} */
  const altered = [
    [/holds no list data/, (report) => delete report.data],
    [/holds no list data/, (report) => (report.data = {})],
    [/data_refreshed_at says neither/, (report) => delete report.data_refreshed_at],
    [/data_refreshed_at says neither/, (report) => (report.data_refreshed_at = "soon")],
    [/holds rows, and data_refreshed_at says that it was never made/, (report) => (report.data_refreshed_at = null)],
    [/names no starting_at or no ending_at/, (report) => delete report.data[0].starting_at],
    [/stands for no day of UTC, though it is asked for with time_bucket_width=1d/, (report) => (report.data[0].ending_at = report.data[0].starting_at.replace("T00", "T01"))],
    [/no group with an api_key_id/, (report) => delete report.data[0].group.api_key_id],
    [/another key than the canary's, or of none/, (report) => (report.data[0].group.api_key_id = "apikey_other_0002")],
    [/another key than the canary's, or of none/, (report) => (report.data[0].group.api_key_id = null)],
  ];
  for (const [says, alter] of altered) {
    for (const name of /** @type {const} */ (["cost", "usage"])) {
      const report = structuredClone(name === "cost" ? cost : usage);
      alter(report);
      assert.throws(() => (name === "cost" ? totals(report, usage) : totals(cost, report)), says, `${name}: ${says}`);
    }
  }
  // Each figure that a comparison reads has to be there, in the form of the page.
  for (const row of MAPPING) {
    for (const field of row.provider) {
      const report = structuredClone(row.report === "cost" ? cost : usage);
      const names = [row.report, ...field.split(".")];
      const last = /** @type {string} */ (names.pop());
      delete names.reduce((at, name) => at[name], report.data[0])[last];
      assert.throws(() => (row.report === "cost" ? totals(report, usage) : totals(cost, report)), new RegExp(`a row holds no ${row.report}\\.${field}`), field);
    }
  }
  const below = structuredClone(usage);
  below.data.at(-1).usage.output_tokens = -1;
  assert.throws(() => totals(cost, below), /a whole number from 0/);
  const euros = structuredClone(cost);
  euros.data[0].cost.currency = "EUR";
  assert.throws(() => totals(euros, usage), /US dollars/);
  // No text of the answer is in the error, which the log of a public job shows.
  assert.throws(() => checkedPage("usage", { data: "words-of-the-answer" }, KEY), (/** @type {Error} */ error) => !error.message.includes("words-of-the-answer"));
  // A report that the provider has not made for any of the days holds no row, and covers no day.
  const never = { data: [], has_more: false, next_page: null, data_refreshed_at: null };
  assert.equal(totals(never, usage), null);
  assert.equal(totals(cost, never), null);
});

test("a day that the provider's report does not cover yet is compared the night after, and is no failure", () => {
  const [cost, usage] = [answer("cost.json"), answer("usage.json")];
  assert.equal(WINDOW, NIGHTS + 2);
  assert.deepEqual(windowOf("2030-01-10"), ["2030-01-01", "2030-01-02", "2030-01-03", "2030-01-04", "2030-01-05", "2030-01-06", "2030-01-07", "2030-01-08", "2030-01-09"]);
  assert.deepEqual(windowOf("2030-03-01").slice(-2), ["2030-02-27", "2030-02-28"]);
  // The night of 2030-01-10: the reports were made on 2030-01-09 at 05:00.
  const totals = providerDays(cost, usage, windowOf("2030-01-10"));
  const nine = { money: 50_000, input: 1_400, output: 260, cacheRead: 33_000, cacheWrite: 5_000 };
  const hive = new Map([["2030-01-08", [/** @type {import("./smoke.mjs").Totals} */ (totals.get("2030-01-08"))]], ["2030-01-09", [nine]]]);
  const first = compareDays(windowOf("2030-01-10"), hive, cost, usage, KEY);
  assert.deepEqual(first.days.map((day) => [day.day, day.agrees]), [["2030-01-08", true]]);
  assert.deepEqual(first.uncovered, ["2030-01-09"]);
  assert.equal(first.last, "2030-01-08");
  assert.equal(first.streak, 1);
  // A report made exactly as the day ends covers it not: the provider may still add to it.
  const atTheEnd = (/** @type {any} */ report) => ({ ...report, data_refreshed_at: "2030-01-10T00:00:00Z" });
  assert.deepEqual(compareDays(windowOf("2030-01-10"), hive, atTheEnd(cost), atTheEnd(usage), KEY).uncovered, ["2030-01-09"]);
  // The night after, a later report covers 2030-01-09, which the window still holds.
  const after = (/** @type {any} */ report, /** @type {"cost" | "usage"} */ name, /** @type {unknown} */ metrics) => {
    const next = structuredClone(report);
    next.data_refreshed_at = "2030-01-10T05:00:00Z";
    next.data.push({ ...rowWith(name, metrics), starting_at: "2030-01-09T00:00:00Z", ending_at: "2030-01-10T00:00:00Z" });
    return next;
  };
  const cost2 = after(cost, "cost", { ...nil.cost, list_amount: "5.000000" });
  const usage2 = after(usage, "usage", { ...nil.usage, uncached_input_tokens: 1_400, output_tokens: 260, cache_read_input_tokens: 33_000, cache_creation: { ephemeral_1h_input_tokens: 0, ephemeral_5m_input_tokens: 5_000 } });
  const second = compareDays(windowOf("2030-01-11"), hive, cost2, usage2, KEY);
  assert.deepEqual(second.days.map((day) => [day.day, day.agrees]), [["2030-01-08", true], ["2030-01-09", true]]);
  assert.deepEqual(second.uncovered, []);
  assert.equal(second.streak, 2);
});

test("seven nights in a row agree, and a night without a smoke ends the row", () => {
  const [cost, usage] = [answer("cost.json"), answer("usage.json")];
  const days = windowOf("2030-01-10");
  const totals = providerDays(cost, usage, days);
  // Hive's totals are one in a hundred above the provider's on each night but the first, on
  // which Hive missed a request.
  const hive = new Map([...totals].map(([day, provided]) => [day, [day === "2030-01-01" ? { ...provided, output: 200 } : near(provided)]]));
  const night = compareDays(days, hive, cost, usage, KEY);
  assert.deepEqual(night.days.map((day) => day.agrees), [false, true, true, true, true, true, true, true]);
  assert.equal(night.last, "2030-01-08");
  assert.equal(night.streak, NIGHTS);
  // A night without a smoke, 2030-01-05, ends the row: the three nights after it remain.
  hive.delete("2030-01-05");
  const gap = compareDays(days, hive, cost, usage, KEY);
  assert.equal(gap.streak, 3);
  assert.equal(streak(night.days, "2030-01-04"), 3);
  assert.equal(streak(night.days, "2030-01-01"), 0, "a day that does not agree starts no row");
  assert.equal(streak([], "2030-01-08"), 0);
  // A night that compares nothing has no row.
  assert.deepEqual(compareDays(days, new Map(), cost, usage, KEY), noComparison(null, false));
});

test("a night on which Hive counted no request and the provider saw no use is no night of the row, and ends it", () => {
  const days = windowOf("2030-01-10");
  // Each night's session broke at its first screen: Hive answered with a table of nothing, so
  // cost.json holds zeros and no request, and the provider's report covers every day and holds no use.
  const zero = { money: 0, input: 0, output: 0, cacheRead: 0, cacheWrite: 0, requests: 0 };
  const report = { data_refreshed_at: "2030-01-10T02:00:00Z", data: [] };
  const none = compareDays(days, new Map(days.map((day) => [day, [zero]])), report, report, KEY);
  assert.deepEqual([none.days, none.idle, none.last, none.streak], [[], days, null, 0]);
  // Seven nights that agree, and an eighth that saw no use: the row is that of the seven up to the
  // last compared, and a night that agrees after the idle one starts a new row.
  const [cost, usage] = [answer("cost.json"), answer("usage.json")];
  const totals = providerDays(cost, usage, days);
  const agreeing = new Map([...totals].filter(([day]) => day !== "2030-01-08").map(([day, provided]) => [day, [{ ...near(provided), requests: 3 }]]));
  agreeing.set("2030-01-08", [zero]);
  // The provider gives no row for a day without use.
  const without = (/** @type {any} */ report) => ({ ...report, data: report.data.filter((/** @type {any} */ one) => one !== rowOf(report, "2030-01-08")) });
  const [quiet, still] = [without(cost), without(usage)];
  const row = compareDays(days, agreeing, quiet, still, KEY);
  assert.deepEqual(row.idle, ["2030-01-08"]);
  assert.deepEqual([row.last, row.streak], ["2030-01-07", 7]);
  assert.equal(streak(row.days, "2030-01-08"), 0, "the idle night ends the row");
  // A day on which Hive counted no request but the provider saw use is compared, and does not agree.
  const missed = compareDays(days, new Map([["2030-01-08", [zero]]]), cost, usage, KEY);
  assert.deepEqual([missed.days.map((day) => [day.day, day.agrees]), missed.idle], [[["2030-01-08", false]], []]);
  // A cost.json of an earlier canary, which counts no request, is taken as a session that made none.
  const { requests, ...earlier } = zero;
  void requests;
  assert.deepEqual(compareDays(days, new Map([["2030-01-08", [earlier]]]), report, report, KEY).idle, ["2030-01-08"]);
  // Where it holds tokens all the same, the day saw use, and the provider's nothing does not agree.
  const used = compareDays(days, new Map([["2030-01-08", [{ ...earlier, output: 5 }]]]), report, report, KEY);
  assert.deepEqual([used.idle, used.days.map((day) => [day.day, day.agrees])], [[], [["2030-01-08", false]]]);
});

test("a session that ran over midnight in UTC leaves out the days that it touched, and the comparison says so", async (t) => {
  const [cost, usage] = [answer("cost.json"), answer("usage.json")];
  const days = windowOf("2030-01-10");
  const totals = providerDays(cost, usage, days);
  const into = scratch(t);
  // Run 21 ran a session from 2030-01-06 to 2030-01-07, and run 22 one on 2030-01-08 alone.
  const runs = [
    { id: 21, day: "2030-01-06", endDay: "2030-01-07", cost: { ...near(/** @type {any} */ (totals.get("2030-01-06"))), requests: 4 } },
    { id: 22, day: "2030-01-08", endDay: "2030-01-08", cost: { ...near(/** @type {any} */ (totals.get("2030-01-08"))), requests: 4 } },
  ];
  const gh = (/** @type {string[]} */ args) => {
    if (args[0] === "api") return JSON.stringify({ workflow_runs: runs.map(({ id }) => ({ id, created_at: "2030-01-06T03:00:00Z" })) });
    const run = runs.find((one) => String(one.id) === args[2]);
    if (!run) throw new Error(`no such call of gh: ${args.join(" ")}`);
    const folder = path.join(args[args.indexOf("--dir") + 1], "canary-linux");
    fs.mkdirSync(folder, { recursive: true });
    fs.writeFileSync(path.join(folder, "session.json"), JSON.stringify({ day: run.day, endDay: run.endDay }));
    fs.writeFileSync(path.join(folder, "cost.json"), JSON.stringify(run.cost));
    return "";
  };
  const nights = hiveNights("owner/name", days, { gh, fetch: async () => new Response(), today: "2030-01-10", temporary: into, print: () => {} });
  assert.deepEqual([...nights.keys()].sort(), ["2030-01-06", "2030-01-07", "2030-01-08"]);
  assert.ok(nights.get("2030-01-07")?.every((session) => session.crossing === true));
  const smoke = compareDays(days, nights, cost, usage, KEY);
  assert.deepEqual(smoke.crossed, ["2030-01-06", "2030-01-07"]);
  assert.deepEqual(smoke.days.map((day) => [day.day, day.agrees]), [["2030-01-08", true]]);
  assert.equal(smoke.streak, 1, "a day left out ends the row as a night without a smoke does");
});

test("how Hive's totals map to the provider's is one table, which names where Hive defines each and from which the provider's totals are read", () => {
  const root = path.resolve(here, "..", "..");
  assert.deepEqual(MAPPING.map((row) => row.total), ["money", "input", "output", "cacheRead", "cacheWrite"]);
  for (const row of MAPPING) {
    assert.ok(row.defined.length > 0, row.total);
    for (const file of row.defined) assert.ok(fs.existsSync(path.join(root, ...file.split("/"))), `${row.total}: ${file}`);
  }
  // Each field that the table names is read, and none that it does not name.
  const day = (/** @type {unknown[]} */ data) => ({ data_refreshed_at: "2030-01-02T05:00:00Z", data });
  for (const row of MAPPING) {
    for (const field of row.provider) {
      const metrics = /** @type {any} */ (structuredClone(nil[row.report]));
      const names = field.split(".");
      const last = /** @type {string} */ (names.pop());
      names.reduce((at, name) => at[name], metrics)[last] = row.report === "cost" ? "1.000000" : 1;
      const rows = [rowWith(row.report, metrics)];
      const totals = providerTotals(day(row.report === "cost" ? rows : []), day(row.report === "usage" ? rows : []), "2030-01-01", KEY);
      assert.equal(totals?.[row.total], row.report === "cost" ? 10_000 : 1, `${row.total} from ${field}`);
    }
  }
  const unnamed = providerTotals(day([rowWith("cost", { ...nil.cost, amount: "5.000000" })]), day([rowWith("usage", { ...nil.usage, input_tokens: 5, total_tokens: 5 })]), "2030-01-01", KEY);
  assert.deepEqual(unnamed, { money: 0, input: 0, output: 0, cacheRead: 0, cacheWrite: 0 });
  // Hive's side of each token class is the field of the cost table that the table names.
  const table = answer("hive-cost.json");
  const marked = structuredClone(table);
  Object.assign(marked.rows[0].amounts.tokens, { input: 11, output: 12, cache_read: 13, cache_write: [{ lifetime: 300_000, tokens: 7 }, { lifetime: 3_600_000, tokens: 7 }] });
  const filed = costOf(marked).totals;
  for (const row of MAPPING.filter((one) => one.total !== "money")) {
    const named = row.hive.split(":")[0].split(".")[1];
    assert.ok(named in marked.rows[0].amounts.tokens, `${row.total}: ${named}`);
    assert.equal(filed[row.total], { input: 11, output: 12, cache_read: 13, cache_write: 14 }[named], row.total);
  }
});

test("the smoke's own cost is filed under the project hive, and nothing under another project", () => {
  assert.equal(PROJECT.name, "hive");
  // Hive's answer for the session of 2030-01-01, as the step of the session reads it into cost.json.
  const table = answer("hive-cost.json");
  assert.equal(table.rows[0].key[0].project, PROJECT.id);
  const filed = costOf(table);
  assert.deepEqual([filed.money, filed.unpriced, filed.elsewhere], [35_000, false, 0]);
  const { money, input, output, cacheRead, cacheWrite } = filed.totals;
  const session = { money, input, output, cacheRead, cacheWrite };
  assert.deepEqual(session, { money: 35_000, input: 1_300, output: 250, cacheRead: 32_000, cacheWrite: 5_000 });
  // The session is all that the key spent on the provider's first day, and the two agree.
  const day = providerTotals(answer("cost.json"), answer("usage.json"), "2030-01-01", KEY);
  assert.ok(day !== null);
  assert.ok(compare("2030-01-01", session, day).agrees);
  const night = compareDays(["2030-01-01"], new Map([["2030-01-01", [{ ...filed.totals }]]]), answer("cost.json"), answer("usage.json"), KEY);
  assert.deepEqual([night.days.length, night.days[0].agrees], [1, true], "the count of requests beside the totals is no total of the smoke");
  // Money that Hive filed under another project is counted apart, and is no total of the smoke.
  const elsewhere = structuredClone(table);
  const other = { ...table.rows[0].amounts, cost: { money: 700, unpriced: 0 } };
  elsewhere.rows.push({ key: [{ by: "project", project: "01938000-0000-7000-8000-00000000b00c" }], amounts: other });
  elsewhere.total = { ...table.total, cost: { money: 35_700, unpriced: 0 } };
  assert.deepEqual([costOf(elsewhere).elsewhere, costOf(elsewhere).totals], [700, filed.totals]);
});

test("the job provider skips and says why until the repository names the ids of federation", async (t) => {
  assert.match(federationOf(undefined).reason ?? "", /no variable CANARY_FEDERATION yet: the person provides/);
  assert.match(federationOf("{").reason ?? "", /no JSON/);
  assert.match(federationOf(JSON.stringify({ audience: "a", organization: "o" })).reason ?? "", /names no rule, key$/);
  assert.deepEqual(federationOf(FEDERATION).ids, JSON.parse(FEDERATION));
  // A rule that holds for more than one workspace needs the workspace named, and it is taken where it is.
  const wider = JSON.stringify({ ...JSON.parse(FEDERATION), workspace: "wrkspc_invented0001" });
  assert.deepEqual(federationOf(wider).ids, JSON.parse(wider));
  // An id of another form is refused with what it should be, and nothing of the variable is quoted: a
  // filter that names no key would match nothing at the provider, and give no error.
  for (const [name, value, says] of [["key", "sk-invented-0001", /key is the id of the canary's key, apikey_/], ["rule", "rule-invented-0001", /rule is the id of a rule of federation, fdrl_/], ["organization", "org_invented0001", /organization is the UUID/], ["workspace", "default", /workspace is the id of a workspace/]]) {
    const { ids, reason } = federationOf(JSON.stringify({ ...JSON.parse(FEDERATION), [String(name)]: value }));
    assert.equal(ids, null);
    assert.match(reason ?? "", /** @type {RegExp} */ (says));
    assert.ok(!reason?.includes(String(value)) || value === "default", String(name));
  }
  const folder = scratch(t);
  /** @type {string[]} */
  const printed = [];
  const never = () => {
    throw new Error("a job that skips asks nothing");
  };
  assert.equal(await providerStep(folder, {}, { today: "2030-01-10", fetch: never, gh: never, print: (line) => printed.push(line) }), 0);
  assert.deepEqual(fs.readdirSync(folder), ["out"]);
  assert.deepEqual(fs.readdirSync(path.join(folder, "out")), [COMPARISON]);
  const smoke = JSON.parse(fs.readFileSync(path.join(folder, "out", COMPARISON), "utf8"));
  assert.deepEqual(smoke, noComparison(federationOf(undefined).reason, false));
  assert.deepEqual(printed, [`::warning title=The canary::the comparison with the provider is skipped: ${federationOf(undefined).reason}`]);
  // A variable that is set and does not name the ids is a fault that a person mends, and no skip.
  const faulty = scratch(t);
  await assert.rejects(providerStep(faulty, { FEDERATION: "{" }, { today: "2030-01-10", fetch: never, gh: never, print: () => {} }), /CANARY_FEDERATION is no JSON/);
  assert.deepEqual(JSON.parse(fs.readFileSync(path.join(faulty, "out", COMPARISON), "utf8")), noComparison(null, true));
});

/**
 * The forge and the provider as stand-ins: runs of earlier nights with their artifacts, the
 * forge's token, the exchange, and the reports of the fixtures, the report of cost in two pages.
 * @param {string} today
 * @param {{ refuse?: boolean }} [how]
 */
const world = (today, how = {}) => {
  const [cost, usage] = [answer("cost.json"), answer("usage.json")];
  const totals = providerDays(cost, usage, windowOf(today));
  /** @type {string[][]} */
  const asked = [];
  /** @type {{ url: URL, init: RequestInit | undefined }[]} */
  const fetched = [];
  // Run 11 started on 2030-01-07 and its sessions on that day; run 12 kept a session of
  // 2030-01-08 and one that broke before Hive's totals; run 13 kept nothing.
  const runs = [
    { id: 11, created_at: "2030-01-07T03:00:00Z", sessions: { "canary-linux": { day: "2030-01-07", cost: near(/** @type {any} */ (totals.get("2030-01-07"))) } } },
    { id: 12, created_at: "2030-01-08T03:00:00Z", sessions: { "canary-linux": { day: "2030-01-08", cost: totals.get("2030-01-08") }, "canary-windows": { day: "2030-01-08", cost: undefined } } },
    { id: 13, created_at: "2030-01-09T03:00:00Z", sessions: null },
  ];
  const gh = (/** @type {string[]} */ args) => {
    asked.push(args);
    if (args[0] === "api") return JSON.stringify({ total_count: runs.length, workflow_runs: runs.map(({ id, created_at }) => ({ id, created_at })) });
    const run = runs.find((one) => String(one.id) === args[2]);
    if (args[0] !== "run" || args[1] !== "download" || !run) throw new Error(`no such call of gh: ${args.join(" ")}`);
    if (run.sessions === null) throw new Error("no valid artifacts found to download");
    const into = args[args.indexOf("--dir") + 1];
    for (const [artifact, session] of Object.entries(run.sessions)) {
      fs.mkdirSync(path.join(into, artifact), { recursive: true });
      fs.writeFileSync(path.join(into, artifact, "session.json"), JSON.stringify({ release: "0.3.0", system: artifact.slice(7), day: session.day, ending: { ended: "script", step: null, code: 0 }, statusLine: 1 }));
      if (session.cost) fs.writeFileSync(path.join(into, artifact, "cost.json"), JSON.stringify(session.cost));
    }
    fs.mkdirSync(path.join(into, "canary-provider"), { recursive: true });
    fs.writeFileSync(path.join(into, "canary-provider", COMPARISON), "{}");
    return "";
  };
  const reply = (/** @type {number} */ status, /** @type {unknown} */ body) => new Response(JSON.stringify(body), { status, headers: { "content-type": "application/json" } });
  const fetch = async (/** @type {string | URL} */ url, /** @type {RequestInit | undefined} */ init) => {
    const at = new URL(url);
    fetched.push({ url: at, init });
    if (at.origin === "https://forge.invalid") return reply(200, { value: "forge-token-invented-0001" });
    if (at.pathname === PROVIDER.token) return how.refuse ? reply(401, { error: "refused" }) : reply(200, { access_token: "provider-token-invented-0001", token_type: "bearer" });
    if (at.pathname === PROVIDER.cost) {
      const second = at.searchParams.get("page") === "page-2";
      const half = Math.ceil(cost.data.length / 2);
      return reply(200, { ...cost, data: second ? cost.data.slice(half) : cost.data.slice(0, half), has_more: !second, next_page: second ? null : "page-2" });
    }
    if (at.pathname === PROVIDER.usage) return reply(200, usage);
    return reply(404, {});
  };
  const env = { FEDERATION, GITHUB_REPOSITORY: "owner/name", ACTIONS_ID_TOKEN_REQUEST_URL: "https://forge.invalid/token?api-version=2.0", ACTIONS_ID_TOKEN_REQUEST_TOKEN: "forge-request-invented-0001" };
  return { gh, fetch, env, asked, fetched };
};

test("the job provider sums the sessions of earlier nights, asks the provider for the key's reports by day, and keeps only its comparison", async (t) => {
  const folder = scratch(t);
  const { gh, fetch, env, asked, fetched } = world("2030-01-10");
  /** @type {string[]} */
  const printed = [];
  assert.equal(await providerStep(folder, env, { today: "2030-01-10", fetch, gh, print: (line) => printed.push(line) }), 0);
  // The forge: the runs of the workflow on the main branch since the window started, and the
  // artifacts of the sessions of each.
  assert.deepEqual(asked[0], ["api", "repos/owner/name/actions/workflows/canary.yml/runs?branch=main&status=completed&per_page=100&created=%3E%3D2030-01-01"]);
  assert.deepEqual(asked.slice(1).map((args) => [args[2], args.slice(3, 7)]), ["11", "12", "13"].map((id) => [id, ["--repo", "owner/name", "--pattern", "canary-*"]]));
  // The provider: the forge's token for the audience, the exchange under the rule, and each
  // report for the key, a bucket a day, over the window.
  const [token, exchange, ...reports] = fetched;
  assert.equal(token.url.searchParams.get("audience"), "https://example.invalid/audience");
  assert.equal(exchange.url.href, `${PROVIDER.base}${PROVIDER.token}`);
  assert.deepEqual(JSON.parse(String(exchange.init?.body)), { grant_type: "urn:ietf:params:oauth:grant-type:jwt-bearer", assertion: "forge-token-invented-0001", organization_id: "00000000-0000-4000-8000-0000000000a1", federation_rule_id: "fdrl_invented0001" });
  assert.equal(/** @type {Record<string, string>} */ (exchange.init?.headers)["anthropic-version"], "2026-10-21");
  assert.deepEqual(reports.map((one) => [one.url.pathname, one.url.searchParams.get("page")]), [[PROVIDER.cost, null], [PROVIDER.cost, "page-2"], [PROVIDER.usage, null]]);
  for (const report of reports) {
    assert.deepEqual(report.url.searchParams.getAll("api_key_ids[]"), [KEY]);
    assert.deepEqual(report.url.searchParams.getAll("group_by[]"), ["api_key_id"]);
    assert.equal(report.url.searchParams.get("limit"), "1000");
    assert.equal(report.url.searchParams.get("time_bucket_width"), "1d");
    assert.equal(report.url.searchParams.get("starting_at"), "2030-01-01T00:00:00Z");
    assert.equal(report.url.searchParams.get("ending_at"), "2030-01-10T00:00:00Z");
    const headers = /** @type {Record<string, string>} */ (report.init?.headers);
    assert.equal(headers.authorization, "Bearer provider-token-invented-0001");
    // The values are written out, since the form of the answer is that of this version and no other.
    assert.equal(headers["anthropic-beta"], "analytics-usage-cost-2026-08-24");
    assert.equal(headers["anthropic-version"], "2026-10-21");
    assert.equal(report.init?.method ?? "GET", "GET");
  }
  // The comparison: the two nights whose sessions kept their totals agree; the session that
  // broke before Hive's totals adds nothing, and the run that kept nothing had no smoke.
  const smoke = JSON.parse(fs.readFileSync(path.join(folder, "out", COMPARISON), "utf8"));
  assert.deepEqual(smoke.days.map((/** @type {any} */ day) => [day.day, day.agrees]), [["2030-01-07", true], ["2030-01-08", true]]);
  assert.equal(smoke.streak, 2);
  assert.deepEqual(printed, ["2030-01-07: agrees", "2030-01-08: agrees", "nights in a row that agree: 2 of 7"]);
  // Only the comparison is left, and no token is in it or in what the job printed.
  assert.deepEqual(fs.readdirSync(folder), ["out"]);
  assert.deepEqual(fs.readdirSync(path.join(folder, "out")), [COMPARISON]);
  const left = `${fs.readFileSync(path.join(folder, "out", COMPARISON), "utf8")}${printed.join("\n")}`;
  for (const secret of ["forge-token-invented-0001", "provider-token-invented-0001", "forge-request-invented-0001"]) assert.ok(!left.includes(secret), secret);
});

test("a job that compared no day is green and warns of it on the page of the run", async (t) => {
  const { fetch, env } = world("2030-01-10");
  /** @type {string[]} */
  const printed = [];
  const gh = () => JSON.stringify({ workflow_runs: [] });
  assert.equal(await providerStep(scratch(t), env, { today: "2030-01-10", fetch, gh, print: (line) => printed.push(line) }), 0);
  assert.equal(printed.length, 2);
  assert.match(printed[0], /^::warning title=The canary::the comparison with the provider compared no day/);
});

test("a cursor that expired starts the report anew from its first page, and nothing is counted twice", async () => {
  const usage = answer("usage.json");
  const at = { token: "provider-token-invented-0001", key: KEY, from: "2030-01-01T00:00:00Z", to: "2030-01-10T00:00:00Z" };
  /** @type {(string | null)[]} */
  const pages = [];
  /** Answers page by page, and the second page only once its cursor has expired so many times. */
  const asked = (/** @type {number} */ expired) => {
    pages.length = 0;
    let left = expired;
    const fetch = async (/** @type {string | URL} */ url) => {
      const page = new URL(url).searchParams.get("page");
      pages.push(page);
      if (page === null) return new Response(JSON.stringify({ ...usage, data: usage.data.slice(0, 3), has_more: true, next_page: "page-2" }));
      if (left-- > 0) return new Response("{}", { status: 410 });
      return new Response(JSON.stringify({ ...usage, data: usage.data.slice(3), data_refreshed_at: "2030-01-09T09:00:00Z" }));
    };
    return askReport("usage", at, /** @type {any} */ ({ fetch }));
  };
  const whole = await asked(1);
  assert.deepEqual(pages, [null, "page-2", null, "page-2"]);
  assert.deepEqual(whole.data, usage.data);
  assert.equal(whole.data_refreshed_at, "2030-01-09T05:00:00.000Z", "a report is as old as its oldest page");
  // A report of which one page was never made is one that was never made, though the other pages were.
  const half = async (/** @type {string | URL} */ url) =>
    new Response(JSON.stringify(new URL(url).searchParams.has("page") ? { data: [], has_more: false, next_page: null, data_refreshed_at: null } : { ...usage, has_more: true, next_page: "page-2" }));
  assert.equal((await askReport("usage", at, /** @type {any} */ ({ fetch: half }))).data_refreshed_at, null);
  await assert.rejects(asked(9), /report of usage was refreshed between its pages 3 times/);
  assert.equal(pages.length, 6);
});

test("a page that does not say whether another follows, or that names no cursor for it, and a refused question are errors", async () => {
  const usage = answer("usage.json");
  const at = { token: "provider-token-invented-0001", key: KEY, from: "2030-01-01T00:00:00Z", to: "2030-01-10T00:00:00Z" };
  const asked = (/** @type {unknown} */ body, status = 200) => askReport("usage", at, /** @type {any} */ ({ fetch: async () => new Response(JSON.stringify(body), { status }) }));
  await assert.rejects(asked({ ...usage, has_more: undefined }), /has_more does not say/);
  await assert.rejects(asked({ ...usage, has_more: true, next_page: null }), /next_page names none/);
  await assert.rejects(asked({ ...usage, has_more: true, next_page: "the-same" }), /more than 20 pages/);
  await assert.rejects(asked({ buckets: [] }), /holds no list data/);
  const page = askReport("usage", at, /** @type {any} */ ({ fetch: async () => new Response("apikey_0001 and more words") }));
  await assert.rejects(page, (/** @type {Error} */ error) => /has not the form that its page describes: it is no JSON$/.test(error.message) && !error.message.includes("apikey_0001"));
  await assert.rejects(asked({}, 410), /answered 410$/, "a first page has no cursor that could expire");
  await assert.rejects(asked({}, 403), /answered 403: the rule of federation has to grant the scope org:admin, and its service account needs the role admin/);
});

test("a report of another form fails the job, and its comparison says so", async (t) => {
  const folder = scratch(t);
  const { gh, fetch, env } = world("2030-01-10");
  const older = async (/** @type {string | URL} */ url, /** @type {RequestInit | undefined} */ init) =>
    new URL(url).pathname === PROVIDER.usage ? new Response(JSON.stringify({ data: [{ starting_at: "2030-01-08T00:00:00Z", ending_at: "2030-01-09T00:00:00Z", results: [] }], has_more: false, next_page: null, data_refreshed_at: "2030-01-09T05:00:00Z" })) : fetch(url, init);
  await assert.rejects(providerStep(folder, env, { today: "2030-01-10", fetch: older, gh, print: () => {} }), /report of usage has not the form/);
  assert.deepEqual(JSON.parse(fs.readFileSync(path.join(folder, "out", COMPARISON), "utf8")), noComparison(null, true));
});

test("the exchange asks for the workspace that the variable names, and for none where it names none", async () => {
  const ids = JSON.parse(FEDERATION);
  const asked = async (/** @type {any} */ given) => {
    const { fetch, env, fetched } = world("2030-01-10");
    await providerToken(given, env, /** @type {any} */ ({ fetch }));
    return JSON.parse(String(fetched[1].init?.body));
  };
  assert.equal((await asked({ ...ids, workspace: "wrkspc_invented0001" })).workspace_id, "wrkspc_invented0001");
  assert.ok(!("workspace_id" in (await asked(ids))));
});

test("a provider that refuses the exchange leaves a comparison that says the job failed, and no token", async (t) => {
  const folder = scratch(t);
  const { gh, fetch, env } = world("2030-01-10", { refuse: true });
  await assert.rejects(providerStep(folder, env, { today: "2030-01-10", fetch, gh, print: () => {} }), /took no token of the forge under the rule: it answered 401\. The rule may not match this run: its subject has to be the one that the forge gives this repository/);
  const written = fs.readFileSync(path.join(folder, "out", COMPARISON), "utf8");
  assert.deepEqual(JSON.parse(written), { skipped: null, failed: true, days: [], uncovered: [], crossed: [], idle: [], last: null, streak: 0 });
  assert.ok(!written.includes("forge-token-invented-0001"));
  assert.deepEqual(fs.readdirSync(folder), ["out"]);
  // An answer that is no JSON is said to hold no token, and nothing of it is quoted.
  const garbled = async (/** @type {string | URL} */ url, /** @type {RequestInit | undefined} */ init) => (new URL(url).pathname === PROVIDER.token ? new Response("token-words-0001") : fetch(url, init));
  await assert.rejects(providerStep(scratch(t), env, { today: "2030-01-10", fetch: garbled, gh, print: () => {} }), (/** @type {Error} */ error) => /holds no access_token/.test(error.message) && !error.message.includes("token-words"));
  // A job without the right to ask the forge for its token says so.
  await assert.rejects(providerStep(scratch(t), { FEDERATION, GITHUB_REPOSITORY: "owner/name" }, { today: "2030-01-10", fetch, gh, print: () => {} }), /id-token: write/);
});

test("the smoke asks the network only through the fetch that it is given, and runs gh in one place with the timeout of the scripts of CI, ended there by SIGKILL", () => {
  const source = fs.readFileSync(path.join(here, "smoke.mjs"), "utf8");
  assert.doesNotMatch(source, /(?<![.\w])fetch\(|globalThis\.fetch|node:https?\b/);
  assert.match(source, /execFileSync\("gh", args, \{[^{}]*\btimeout: FORGE_LIMIT_MS\b[^{}]*\bkillSignal: "SIGKILL"[^{}]*\}\)/);
  assert.equal((source.match(/execFileSync\(/g) ?? []).length, 1);
});
