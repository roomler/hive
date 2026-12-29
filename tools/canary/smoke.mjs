// The live smoke: Hive's totals of the canary's own sessions against the provider's, within two
// in a hundred, night after night (block B24, step 6).
//
// Hive's totals of a session are those that the run's Hive filed under the canary's project
// (`costOf` of `hive.mjs`), which the session leaves in `out/cost.json` of its bench beside
// `session.json`, with the count of its requests;
// the totals of a day are the sum over the sessions that started on that day, in UTC
// ([`hiveNights`]). The provider's are those of its reports of cost and of tokens for the API
// account's key, a row for each day that has use ([`providerTotals`]). How each total of Hive's maps to the
// provider's, and where Hive defines its side, is the one table [`MAPPING`].
//
// The provider's report trails by hours and says when it was made (`data_refreshed_at`), so a day
// is compared once a report made after the day ended covers it; a day that it does not cover yet
// is no failure, and a later night compares it ([`compareDays`]). A day counts only where a request
// was made: one on which Hive counted no request and the provider no use is no night of the row,
// and ends it. A session that ran over midnight in UTC has its requests in two buckets of the
// provider and its totals on one day of Hive's, so the days that it touched are left out of the
// comparison, and the comparison says so. The cron starts the night far from midnight in UTC.
//
// The job `provider` reaches the provider through workload identity federation: the run's token
// of the forge (OIDC) is exchanged for a token of the provider under a rule that only the
// environment `canary-provider` meets ([`providerToken`]). The rule grants the scope `org:admin`,
// the one scope of a federated token that the reports take, and so its service account has the role
// `admin` in the provider's organisation; the scope `read:analytics` belongs to a key of another
// kind of organisation, and no rule grants it. The ids that the exchange needs are
// the variable `CANARY_FEDERATION` of the repository, never a file ([`federationOf`]); until the
// person provides them, the job skips and says why (D2).
//
// The forms of the answers are those of the provider's pages "Get Token Usage By Dimension" and "Get
// Cost By Dimension" of its API reference, and those of the exchange of its page "WIF reference". An
// answer of another form is an error that says what is missing, and never a total of nothing: a day
// totals nothing only where a report of the described form covers it and holds no row for it
// ([`checkedPage`]).
//
// No function here reads the clock or waits: the day of the night and a fetch with its bound are
// given by `main.mjs`, and by a test.

import { execFileSync } from "node:child_process";
import fs from "node:fs";
import path from "node:path";
import { FORGE_LIMIT_MS } from "../ci/scope.mjs";

/** The most that Hive's total may differ from the provider's, in millionths: two in a hundred. */
export const WITHIN = 20_000;

/** The nights in a row that the line of the checklist asks for. */
export const NIGHTS = 7;

/**
 * The days before the night that a night compares: a row of [`NIGHTS`], and two days more, since
 * the report of the provider may trail by a day.
 */
export const WINDOW = NIGHTS + 2;

/** The provider, its reports of cost and of tokens, the exchange of tokens, and the versions that the canary reads. */
export const PROVIDER = {
  base: "https://api.anthropic.com",
  cost: "/v1/organizations/analytics/cost",
  usage: "/v1/organizations/analytics/usage",
  token: "/v1/oauth/token",
  beta: "analytics-usage-cost-2026-08-24",
  version: "2026-10-21",
};

/** The file of the comparison in `out/` of the job `provider`, the one file of its artifact. */
export const COMPARISON = "comparison.json";

/** The most pages of one report that a night reads. */
const PAGES = 20;

/** The rows that a page of a report is asked to hold, the most that the provider gives. */
const ROWS = 1_000;

/** How often a night asks for one report from its first page, where the cursor of a page expired. */
const STARTS = 3;

/** The answer of the provider to a cursor that expired, since its data was refreshed between two pages. */
const EXPIRED = 410;

/** One day in milliseconds. */
const DAY_MS = 86_400_000;

/**
 * The totals of a day: money in micro-dollars, and tokens by their class.
 * @typedef {{ money: number, input: number, output: number, cacheRead: number, cacheWrite: number }} Totals
 */

/**
 * How Hive's totals map to the provider's, one row a total, in the order of a comparison:
 * what Hive's side is, the files that define it, and the fields of the provider's report that it is
 * compared with, which [`providerTotals`] reads from this table and no other place. Money is at
 * list price on both sides, and tokens are counted under the provider's own definitions.
 *
 * Beside the totals, two things are mapped that are no total. The requests that Hive counted
 * (`requests` of the row, `CostAmounts` of `crates/hive-api/src/contract/cost.rs`) say whether a
 * session made a request, and a total of the provider above nothing says whether it saw use. The
 * day of Hive's side is the day in UTC on which a session of the canary started (`day` of
 * `out/session.json`), the canary's own and not the day of Hive's zone that a cost table by day
 * holds (`docs/concepts/cost.md`, Prices); the provider's is the bucket of a day in UTC, which
 * holds each request on the day it was made.
 * @type {readonly { total: keyof Totals, hive: string, defined: string[], report: "cost" | "usage", provider: string[], means: string }[]}
 */
export const MAPPING = [
  {
    total: "money",
    hive: "cost.money: the tokens of each class times the list price of the dated price table, in micro-dollars",
    defined: ["crates/hive-registry/src/kinds/prices/mod.rs", "docs/concepts/cost.md"],
    report: "cost",
    provider: ["list_amount"],
    means: "the amount at list price, in cents of US dollars, before any discount of the account",
  },
  {
    total: "input",
    hive: "tokens.input: fresh input, read neither from the cache nor written to it",
    defined: ["crates/hive-core/src/cost/tokens.rs"],
    report: "usage",
    provider: ["uncached_input_tokens"],
    means: "input that was neither read from the cache nor written to it",
  },
  {
    total: "output",
    hive: "tokens.output: output, thinking included",
    defined: ["crates/hive-core/src/cost/tokens.rs"],
    report: "usage",
    provider: ["output_tokens"],
    means: "output, thinking included",
  },
  {
    total: "cacheRead",
    hive: "tokens.cache_read: input read from the prompt cache",
    defined: ["crates/hive-core/src/cost/tokens.rs"],
    report: "usage",
    provider: ["cache_read_input_tokens"],
    means: "input read from the cache",
  },
  {
    total: "cacheWrite",
    hive: "tokens.cache_write: input written to the prompt cache, summed over its lifetimes",
    defined: ["crates/hive-core/src/cost/tokens.rs"],
    report: "usage",
    provider: ["cache_creation.ephemeral_5m_input_tokens", "cache_creation.ephemeral_1h_input_tokens"],
    means: "input written to the cache for five minutes, and for an hour",
  },
];

/** The names of the totals, in the order of a comparison. */
const TOTALS = MAPPING.map((row) => row.total);

/** A field of the metrics of a row of the provider's report, by its path of names joined by `.`. */
const fieldOf = (/** @type {any} */ metrics, /** @type {string} */ field) => field.split(".").reduce((at, name) => at?.[name], metrics);

/** Totals of nothing. */
const nothing = () => /** @type {Totals} */ ({ money: 0, input: 0, output: 0, cacheRead: 0, cacheWrite: 0 });

/** The start of a day of UTC, in milliseconds. */
const startOf = (/** @type {string} */ day) => {
  if (!/^\d{4}-\d{2}-\d{2}$/.test(day) || Number.isNaN(Date.parse(`${day}T00:00:00Z`))) throw new Error(`no day of the form YYYY-MM-DD: ${JSON.stringify(day)}`);
  return Date.parse(`${day}T00:00:00Z`);
};

/** The day of UTC that a time falls in. */
const dayOf = (/** @type {number} */ ms) => new Date(ms).toISOString().slice(0, 10);

/** A whole number of Hive's totals, or 0 where they hold none. */
const count = (/** @type {unknown} */ value) => {
  if (value === undefined || value === null) return 0;
  if (typeof value !== "number" || !Number.isSafeInteger(value) || value < 0) throw new Error("a count of tokens or of money is a whole number from 0");
  return value;
};

/** An error for an answer of a report whose form is not the one that the provider's page describes. It quotes nothing of the answer. */
const otherForm = (/** @type {string} */ report, /** @type {string} */ what) => new Error(`the provider's report of ${report} has not the form that its page describes: ${what}`);

/**
 * What an answer holds as JSON, or undefined where it is none: the reader's own error would quote the
 * start of the answer.
 * @param {Response} answer
 * @returns {Promise<any>}
 */
const jsonOf = async (answer) => {
  const text = await answer.text();
  try {
    return JSON.parse(text);
  } catch {
    return undefined;
  }
};

/** Whether a value is an object with names, and no list. */
const named = (/** @type {unknown} */ value) => typeof value === "object" && value !== null && !Array.isArray(value);

/**
 * Micro-dollars from a text of a decimal number of cents, as the provider writes an amount, by
 * whole numbers alone: a cent is 10 000 micro-dollars, and a part below a micro-dollar is rounded
 * half up.
 * @param {string} cents
 * @returns {number}
 */
export function microDollars(cents) {
  const m = /^(\d+)(?:\.(\d{1,12}))?$/.exec(cents);
  if (!m) throw new Error("an amount of the provider is a decimal number of cents");
  const part = (m[2] ?? "").padEnd(6, "0");
  const micro = Number(m[1]) * 10_000 + Number(part.slice(0, 4)) + (Number(part[4]) >= 5 ? 1 : 0);
  if (!Number.isSafeInteger(micro)) throw new Error("an amount of the provider is past what a JSON reader holds exactly");
  return micro;
}

/**
 * A row of a report of the provider for the canary's key: its day, and its metrics (`usage` or
 * `cost` of the row).
 * @typedef {{ day: string, metrics: any }} Row
 */

/**
 * A report of the provider, or a page of one, held against the form that its page describes: when it
 * was made, null where the provider has made none over any part of the days, and its rows. A row
 * stands for one day of UTC and names the key under `group`, since the report is asked for with
 * `time_bucket_width=1d` and `group_by[]=api_key_id`, and holds every figure that [`MAPPING`] reads.
 * Whatever is not so is an error, so that no answer of another form is taken for a day without use. A
 * row of another key than the one asked for is refused too, since the filter did not hold.
 * @param {"cost" | "usage"} report
 * @param {any} answer
 * @param {string} key the id of the canary's key, which the report was asked for
 * @returns {{ refreshed: number | null, rows: Row[] }}
 */
export function checkedPage(report, answer, key) {
  if (!named(answer) || !Array.isArray(answer.data)) throw otherForm(report, "it holds no list data");
  const refreshed = answer.data_refreshed_at === null ? null : Date.parse(typeof answer.data_refreshed_at === "string" ? answer.data_refreshed_at : "");
  if (Number.isNaN(refreshed)) throw otherForm(report, "data_refreshed_at says neither when it was made nor null");
  if (refreshed === null && answer.data.length > 0) throw otherForm(report, "it holds rows, and data_refreshed_at says that it was never made");
  const rows = answer.data.map((/** @type {any} */ row) => {
    const start = Date.parse(typeof row?.starting_at === "string" ? row.starting_at : "");
    const end = Date.parse(typeof row?.ending_at === "string" ? row.ending_at : "");
    if (Number.isNaN(start) || Number.isNaN(end)) throw otherForm(report, "a row names no starting_at or no ending_at");
    if (start % DAY_MS !== 0 || end !== start + DAY_MS) throw otherForm(report, "a row stands for no day of UTC, though it is asked for with time_bucket_width=1d");
    if (!named(row.group) || row.group.api_key_id === undefined) throw otherForm(report, "a row holds no group with an api_key_id");
    if (row.group.api_key_id !== key) throw new Error(`the provider's report of ${report} holds the figures of another key than the canary's, or of none`);
    const metrics = row[report];
    if (!named(metrics)) throw otherForm(report, `a row holds no ${report}`);
    if (report === "cost" && metrics.currency !== "USD") throw new Error("the provider's report of cost is in another currency than US dollars, which Hive's is in");
    for (const field of MAPPING.filter((one) => one.report === report).flatMap((one) => one.provider)) {
      const value = fieldOf(metrics, field);
      if (report === "cost" ? typeof value !== "string" : typeof value !== "number") throw otherForm(report, `a row holds no ${report}.${field}`);
    }
    return { day: dayOf(start), metrics };
  });
  return { refreshed, rows };
}

/**
 * The provider's totals of a day, from the answers of its reports of cost and of tokens for one
 * key: the sum of every row of the day. An amount of cost is its list amount, in cents. A day that
 * either report does not cover yet is null: the report was made before the day ended, or never. A
 * day that both cover and that has no row is nothing, since the provider gives a row only where it
 * saw use.
 * @param {unknown} cost
 * @param {unknown} tokens
 * @param {string} day `YYYY-MM-DD`, a day of UTC
 * @param {string} key the id of the canary's key, which the reports were asked for
 * @returns {Totals | null}
 */
export function providerTotals(cost, tokens, day, key) {
  const end = startOf(day) + DAY_MS;
  const reports = { cost: checkedPage("cost", cost, key), usage: checkedPage("usage", tokens, key) };
  if (Object.values(reports).some(({ refreshed }) => refreshed === null || refreshed <= end)) return null;
  const totals = nothing();
  for (const { total, report, provider } of MAPPING) {
    for (const { metrics } of reports[report].rows.filter((row) => row.day === day)) {
      for (const field of provider) totals[total] += report === "cost" ? microDollars(fieldOf(metrics, field)) : count(fieldOf(metrics, field));
    }
  }
  return totals;
}

/**
 * Whether two figures agree: Hive's within [`WITHIN`] of the provider's. Nothing agrees only with
 * nothing.
 * @param {number} hive
 * @param {number} provider
 * @returns {boolean}
 */
export function agrees(hive, provider) {
  if (provider === 0) return hive === 0;
  return Math.abs(hive - provider) * 1_000_000 <= WITHIN * provider;
}

/**
 * The comparison of one day: each total, Hive's figure, the provider's, and whether they agree.
 * @typedef {{ day: string, agrees: boolean, rows: { total: keyof Totals, hive: number, provider: number, agrees: boolean }[] }} Comparison
 */

/**
 * Compares Hive's totals of a day with the provider's. The day agrees where every total agrees.
 * @param {string} day
 * @param {Totals} hive
 * @param {Totals} provider
 * @returns {Comparison}
 */
export function compare(day, hive, provider) {
  const rows = TOTALS.map((total) => ({ total, hive: hive[total], provider: provider[total], agrees: agrees(hive[total], provider[total]) }));
  return { day, agrees: rows.every((row) => row.agrees), rows };
}

/**
 * The nights in a row, up to the last, on which the totals agreed. A day without a comparison
 * ends the row, since a night without a smoke proves nothing.
 * @param {Comparison[]} comparisons by day, in any order
 * @param {string} last the last day of the row
 * @returns {number}
 */
export function streak(comparisons, last) {
  const by = new Map(comparisons.map((comparison) => [comparison.day, comparison]));
  let row = 0;
  for (let at = startOf(last); by.get(dayOf(at))?.agrees === true; at -= DAY_MS) row += 1;
  return row;
}

/**
 * The sum of totals.
 * @param {Totals[]} all
 * @returns {Totals}
 */
export function sum(all) {
  const totals = nothing();
  for (const one of all) for (const total of TOTALS) totals[total] += count(one?.[total]);
  return totals;
}

/**
 * Hive's totals of one session, from its `out/cost.json`, with the requests that Hive counted, and
 * whether the session ran over midnight in UTC. A file of an earlier canary that counts no request
 * is taken as one whose session made none.
 * @typedef {Totals & { requests?: number, crossing?: boolean }} Used
 */

/**
 * The days that a night compares: the [`WINDOW`] days before it, the oldest first.
 * @param {string} today the day of the night
 * @returns {string[]}
 */
export function windowOf(today) {
  return Array.from({ length: WINDOW }, (_, at) => dayOf(startOf(today) - (WINDOW - at) * DAY_MS));
}

/**
 * What the job `provider` leaves in `out/comparison.json`: why it skipped, or that it failed, or
 * each day of the window on which a session ran, that the provider's report covers and on which a
 * request was made, the days that it does not cover yet, the days that a session over midnight
 * touched, the days on which neither side saw use, the newest day compared, and the nights in a
 * row up to it.
 * @typedef {{ skipped: string | null, failed: boolean, days: Comparison[], uncovered: string[],
 *   crossed: string[], idle: string[], last: string | null, streak: number }} Smoke
 */

/**
 * A comparison of no day, for a job that skipped or failed.
 * @param {string | null} skipped
 * @param {boolean} failed
 * @returns {Smoke}
 */
export const noComparison = (skipped, failed) => ({ skipped, failed, days: [], uncovered: [], crossed: [], idle: [], last: null, streak: 0 });

/**
 * Compares Hive's totals of each day with the provider's. A day that a session over midnight
 * touched is left out; a day on which Hive counted no request and the provider no use is idle,
 * and neither is a night of the row.
 * @param {string[]} days
 * @param {Map<string, Used[]>} hive the totals of each session, by the day it started, and a
 *   session over midnight also by the day it ended
 * @param {unknown} cost the provider's report of cost over the days
 * @param {unknown} tokens the provider's report of tokens over the days
 * @param {string} key the id of the canary's key
 * @returns {Smoke}
 */
export function compareDays(days, hive, cost, tokens, key) {
  /** @type {Comparison[]} */
  const compared = [];
  /** @type {string[]} */
  const uncovered = [];
  /** @type {string[]} */
  const crossed = [];
  /** @type {string[]} */
  const idle = [];
  for (const day of days) {
    const sessions = hive.get(day);
    if (!sessions || sessions.length === 0) continue;
    if (sessions.some((session) => session.crossing === true)) {
      crossed.push(day);
      continue;
    }
    const provider = providerTotals(cost, tokens, day, key);
    if (provider === null) {
      uncovered.push(day);
      continue;
    }
    const requests = sessions.reduce((all, session) => all + count(session.requests), 0);
    const totals = sum(sessions);
    if (requests === 0 && TOTALS.every((total) => totals[total] === 0 && provider[total] === 0)) idle.push(day);
    else compared.push(compare(day, totals, provider));
  }
  const last = compared.at(-1)?.day ?? null;
  return { skipped: null, failed: false, days: compared, uncovered, crossed, idle, last, streak: last === null ? 0 : streak(compared, last) };
}

/**
 * The ids of federation.
 * @typedef {{ audience: string, organization: string, rule: string, key: string, workspace?: string }} Ids
 */

/**
 * The form of each id of the variable `CANARY_FEDERATION` that has one, and what it is. An id of
 * another form is refused before anything is asked, since the reports answer a filter that names no
 * key with no row and no error, and the exchange answers any id that it does not know with the
 * same refusal.
 * @type {Record<string, { form: RegExp, means: string }>}
 */
const FORMS = {
  organization: { form: /^[0-9a-f]{8}(?:-[0-9a-f]{4}){3}-[0-9a-f]{12}$/i, means: "the UUID of the provider's organisation" },
  rule: { form: /^fdrl_\w+$/, means: "the id of a rule of federation, fdrl_..." },
  key: { form: /^apikey_\w+$/, means: "the id of the canary's key, apikey_..., and never the key itself" },
  workspace: { form: /^wrkspc_\w+$/, means: "the id of a workspace, wrkspc_..." },
};

/**
 * The ids that the exchange of tokens needs, from the variable `CANARY_FEDERATION`, an object of
 * JSON: `audience`, the audience of the forge's token that the rule asks for; `organization` and
 * `rule`, the provider's organisation and its rule of federation; `key`, the id of the canary's key,
 * whose reports are read; and `workspace` only where the rule holds for more than one workspace of
 * that organisation, since the exchange then asks for one. Null, with the reason, where the variable
 * does not name them; the reason quotes nothing of the variable.
 * @param {string | undefined} text
 * @returns {{ ids: Ids | null, reason: string | null }}
 */
export function federationOf(text) {
  if (!text) return { ids: null, reason: "the repository has no variable CANARY_FEDERATION yet: the person provides the provider's organisation and its rule of federation, which grants the scope org:admin (D2), and the row of seven nights waits" };
  let ids;
  try {
    ids = JSON.parse(text);
  } catch {
    return { ids: null, reason: "the variable CANARY_FEDERATION is no JSON" };
  }
  const missing = ["audience", "organization", "rule", "key"].filter((name) => typeof ids?.[name] !== "string" || ids[name] === "");
  if (missing.length > 0) return { ids: null, reason: `the variable CANARY_FEDERATION names no ${missing.join(", ")}` };
  const workspace = ids.workspace === undefined ? {} : { workspace: String(ids.workspace) };
  /** @type {Ids} */
  const taken = { audience: ids.audience, organization: ids.organization, rule: ids.rule, key: ids.key, ...workspace };
  const other = Object.entries(taken).filter(([name, id]) => FORMS[name] !== undefined && !FORMS[name].form.test(id));
  if (other.length > 0) return { ids: null, reason: `the variable CANARY_FEDERATION holds an id of another form: ${other.map(([name]) => `${name} is ${FORMS[name].means}`).join("; ")}` };
  return { ids: taken, reason: null };
}

/**
 * A line of the log that the forge shows as a warning on the page of the run as well, so that a
 * green job that measured nothing is told from one that did. The words are the canary's own.
 * @param {string} text one line
 * @returns {string}
 */
export const warning = (text) => `::warning title=The canary::${text}`;

/**
 * What the job `provider` asks of the world, which a test gives as stand-ins: a fetch with its
 * bound, the forge through `gh`, the day of the night, a folder for the artifacts of earlier
 * runs, and where it prints.
 * @typedef {{ fetch: (url: string | URL, init?: RequestInit) => Promise<Response>,
 *   gh: (args: string[]) => string, today: string, temporary: string,
 *   print: (line: string) => void }} ProviderIo
 */

/**
 * Hive's totals of each session of the canary's runs on the days of the window, from the
 * artifacts of the runs on the main branch: each `cost.json` of the artifact of a session, by the
 * day of its `session.json`. A session whose `session.json` names another day on which it ended
 * ran over midnight, and is kept under both days as crossing. A run whose sessions kept nothing
 * had no smoke.
 * @param {string} repository `<owner>/<name>`
 * @param {string[]} days
 * @param {ProviderIo} io
 * @returns {Map<string, Used[]>}
 */
export function hiveNights(repository, days, io) {
  if (!/^[\w.-]+\/[\w.-]+$/.test(repository)) throw new Error(`no repository of the form <owner>/<name>: ${JSON.stringify(repository)}`);
  const asked = `repos/${repository}/actions/workflows/canary.yml/runs?branch=main&status=completed&per_page=100&created=${encodeURIComponent(`>=${days[0]}`)}`;
  const listed = JSON.parse(io.gh(["api", asked]));
  /** @type {Map<string, Used[]>} */
  const nights = new Map();
  for (const run of listed?.workflow_runs ?? []) {
    if (!Number.isSafeInteger(run?.id)) continue;
    const into = path.join(io.temporary, `canary-run-${run.id}`);
    fs.rmSync(into, { recursive: true, force: true });
    try {
      io.gh(["run", "download", String(run.id), "--repo", repository, "--pattern", "canary-*", "--dir", into]);
    } catch {
      continue;
    }
    for (const artifact of fs.existsSync(into) ? fs.readdirSync(into) : []) {
      const [cost, session] = ["cost.json", "session.json"].map((name) => path.join(into, artifact, name));
      if (!fs.existsSync(cost)) continue;
      const out = fs.existsSync(session) ? JSON.parse(fs.readFileSync(session, "utf8")) : null;
      const day = out !== null ? String(out?.day ?? "") : String(run.created_at ?? "").slice(0, 10);
      const ended = out !== null && typeof out?.endDay === "string" ? out.endDay : day;
      /** @type {Used} */
      const used = JSON.parse(fs.readFileSync(cost, "utf8"));
      if (ended !== day) used.crossing = true;
      for (const touched of new Set([day, ended])) if (days.includes(touched)) nights.set(touched, [...(nights.get(touched) ?? []), used]);
    }
  }
  return nights;
}

/** What a person looks at where the provider refuses the exchange (401), which gives one answer whatever did not fit. */
const REFUSED = " The rule may not match this run: its subject has to be the one that the forge gives this repository for the environment canary-provider, letter for letter, with the ids of the owner and of the repository where the forge writes them (docs/testing.md says how to read it), and its audience the one of CANARY_FEDERATION. Or the variable names another rule or organisation. The history of the workload identity in the provider's Console may say why.";

/**
 * The provider's token, by the exchange of the run's token of the forge under the rule of
 * federation. Neither token is printed or written.
 * @param {Pick<Ids, "audience" | "organization" | "rule" | "workspace">} ids
 * @param {Record<string, string | undefined>} env
 * @param {ProviderIo} io
 * @returns {Promise<string>}
 */
export async function providerToken(ids, env, io) {
  if (!env.ACTIONS_ID_TOKEN_REQUEST_URL || !env.ACTIONS_ID_TOKEN_REQUEST_TOKEN) throw new Error("the job has no token of the forge to exchange: it needs id-token: write");
  const asked = new URL(env.ACTIONS_ID_TOKEN_REQUEST_URL);
  asked.searchParams.set("audience", ids.audience);
  const forge = await io.fetch(asked, { headers: { authorization: `bearer ${env.ACTIONS_ID_TOKEN_REQUEST_TOKEN}` } });
  if (!forge.ok) throw new Error(`the forge gave no token: it answered ${forge.status}`);
  const assertion = (await jsonOf(forge))?.value;
  if (typeof assertion !== "string" || assertion === "") throw new Error("the forge's answer holds no token");
  const exchanged = await io.fetch(`${PROVIDER.base}${PROVIDER.token}`, {
    method: "POST",
    headers: { "content-type": "application/json", "anthropic-version": PROVIDER.version },
    body: JSON.stringify({ grant_type: "urn:ietf:params:oauth:grant-type:jwt-bearer", assertion, organization_id: ids.organization, federation_rule_id: ids.rule, ...(ids.workspace === undefined ? {} : { workspace_id: ids.workspace }) }),
  });
  if (!exchanged.ok) throw new Error(`the provider took no token of the forge under the rule: it answered ${exchanged.status}.${exchanged.status === 401 ? REFUSED : ""}`);
  const token = (await jsonOf(exchanged))?.access_token;
  if (typeof token !== "string" || token === "") throw new Error("the provider's answer to the exchange holds no access_token");
  return token;
}

/**
 * One report of the provider over the days, for one key, a row a day that has use, every page of it,
 * each held against the form that the provider's page describes ([`checkedPage`]). The report as a
 * whole was made when its oldest page says. A cursor expires where the provider refreshes its data
 * between two pages: the report is then asked for again from its first page, and what was read of
 * it is let go, at most [`STARTS`] times in all.
 * @param {"cost" | "usage"} report
 * @param {{ token: string, key: string, from: string, to: string }} at
 * @param {ProviderIo} io
 * @returns {Promise<{ data: unknown[], data_refreshed_at: string | null }>}
 */
export async function askReport(report, at, io) {
  for (let starts = 0; starts < STARTS; starts++) {
    const whole = await pagesOf(report, at, io);
    if (whole !== null) return whole;
  }
  throw new Error(`the provider's report of ${report} was refreshed between its pages ${STARTS} times, and was not read whole`);
}

/**
 * Every page of a report from its first ([`askReport`]), or null where the cursor of a page expired.
 * @param {"cost" | "usage"} report
 * @param {{ token: string, key: string, from: string, to: string }} at
 * @param {ProviderIo} io
 * @returns {Promise<{ data: unknown[], data_refreshed_at: string | null } | null>}
 */
async function pagesOf(report, at, io) {
  /** @type {unknown[]} */
  const data = [];
  /** @type {(number | null)[]} */
  const made = [];
  /** @type {string | null} */
  let page = null;
  for (let pages = 0; pages < PAGES; pages++) {
    const url = new URL(`${PROVIDER.base}${PROVIDER[report]}`);
    url.searchParams.set("starting_at", at.from);
    url.searchParams.set("ending_at", at.to);
    url.searchParams.set("time_bucket_width", "1d");
    url.searchParams.append("group_by[]", "api_key_id");
    url.searchParams.append("api_key_ids[]", at.key);
    url.searchParams.set("limit", String(ROWS));
    if (page !== null) url.searchParams.set("page", page);
    const answer = await io.fetch(url, { headers: { authorization: `Bearer ${at.token}`, "anthropic-version": PROVIDER.version, "anthropic-beta": PROVIDER.beta } });
    if (page !== null && answer.status === EXPIRED) return null;
    if (!answer.ok) throw new Error(`the provider's report of ${report} answered ${answer.status}${answer.status === 403 ? ": the rule of federation has to grant the scope org:admin, and its service account needs the role admin" : ""}`);
    const body = await jsonOf(answer);
    if (body === undefined) throw otherForm(report, "it is no JSON");
    made.push(checkedPage(report, body, at.key).refreshed);
    data.push(...body.data);
    if (typeof body.has_more !== "boolean") throw otherForm(report, "has_more does not say whether another page follows");
    if (!body.has_more) {
      const oldest = made.reduce((least, one) => (least === null || one === null ? null : Math.min(least, one)));
      // Rows with a page that was never made contradict each other, and say so where they are read.
      return { data, data_refreshed_at: oldest === null ? null : new Date(oldest).toISOString() };
    }
    if (typeof body.next_page !== "string" || body.next_page === "") throw otherForm(report, "has_more says that another page follows, and next_page names none");
    page = body.next_page;
  }
  throw new Error(`the provider's report of ${report} has more than ${PAGES} pages for ${WINDOW} days`);
}

/**
 * `provider <folder>`: the comparison of the days before the night, in `out/comparison.json` of
 * the folder, which is all that the job keeps. Where the repository has no variable of the ids of
 * federation it skips and says why; where the variable does not name them, or the forge or the
 * provider fails, it says that it failed, and the log says why. A job that skipped, or that compared
 * no day, is green and has measured nothing, so it says so as a warning of the run ([`warning`]).
 * @param {string} folder
 * @param {Record<string, string | undefined>} env
 * @param {Pick<ProviderIo, "fetch" | "today"> & Partial<ProviderIo>} given
 * @returns {Promise<number>}
 */
export async function providerStep(folder, env, given) {
  /** @type {ProviderIo} */
  const io = {
    // Ended at its bound by SIGKILL, which no program can ignore, as every command that the canary starts is.
    gh: (args) => execFileSync("gh", args, { encoding: "utf8", stdio: ["ignore", "pipe", "pipe"], timeout: FORGE_LIMIT_MS, killSignal: "SIGKILL", maxBuffer: 1 << 26 }),
    temporary: path.join(folder, "runs"),
    print: (line) => process.stdout.write(`${line}\n`),
    ...given,
  };
  const out = path.join(folder, "out");
  fs.mkdirSync(out, { recursive: true });
  const write = (/** @type {Smoke} */ smoke) => fs.writeFileSync(path.join(out, COMPARISON), `${JSON.stringify(smoke, null, 2)}\n`);
  const { ids, reason } = federationOf(env.FEDERATION);
  if (ids === null) {
    if (env.FEDERATION) {
      write(noComparison(null, true));
      throw new Error(reason ?? "the variable CANARY_FEDERATION names no ids");
    }
    write(noComparison(reason, false));
    io.print(warning(`the comparison with the provider is skipped: ${reason}`));
    return 0;
  }
  let smoke;
  try {
    const days = windowOf(io.today);
    fs.mkdirSync(io.temporary, { recursive: true });
    const hive = hiveNights(env.GITHUB_REPOSITORY ?? "", days, io);
    const token = await providerToken(ids, env, io);
    const span = { token, key: ids.key, from: `${days[0]}T00:00:00Z`, to: `${io.today}T00:00:00Z` };
    smoke = compareDays(days, hive, await askReport("cost", span, io), await askReport("usage", span, io), ids.key);
  } catch (error) {
    write(noComparison(null, true));
    throw error;
  } finally {
    fs.rmSync(io.temporary, { recursive: true, force: true });
  }
  write(smoke);
  for (const day of smoke.days) io.print(`${day.day}: ${day.agrees ? "agrees" : `differs in ${day.rows.filter((row) => !row.agrees).map((row) => row.total).join(", ")}`}`);
  for (const day of smoke.uncovered) io.print(`${day}: the provider's report does not cover it yet`);
  for (const day of smoke.crossed) io.print(`${day}: a session ran over midnight in UTC, and the day is left out`);
  for (const day of smoke.idle) io.print(`${day}: neither Hive nor the provider saw a request, and the day is no night of the row`);
  if (smoke.days.length === 0) io.print(warning("the comparison with the provider compared no day: no night of the window has a session with a request that the provider's report covers"));
  io.print(`nights in a row that agree: ${smoke.streak} of ${NIGHTS}`);
  return 0;
}
