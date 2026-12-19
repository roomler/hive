// The comparison of Hive's totals with the recount: by agent, by model and by class of tokens,
// within 2 %, and every difference explained.
//
// Three figures stand side by side for every row:
//
// - `hive`: what Hive shows, from `GET /v1/cost`, or nothing where the comparison is given no cost
//   table, as on a sample whose events alone Hive's tests record;
// - `held`: the requests that Hive holds, each of its events priced by the recount;
// - `recount`: the requests of the transcripts, priced by the recount, and the side requests. The
//   transcripts alone are kept beside, as `transcripts` (decision D3 of #26).
//
// `hive` against `held` is the pricing: Hive's projection against the recount's table and
// arithmetic, over the same tokens. `held` against `recount` is the reading: what each side took
// from the harness. Each request is matched by the harness's id of it, and each that the two sides
// do not hold alike gets one cause, with what it moves from `held` to `recount`. Those moves sum to
// the gap between the two, and a row whose gap they do not make is `unexplained`.
//
// Side requests are the requests that the harness writes to its telemetry and to no transcript, as
// the title of a session and a compaction. Hive holds them from telemetry. The recount cannot read
// them, so it prices the tokens that Hive holds for them and adds them (decision D3 of #26). A
// request is taken as a side request only where it is of an agent and a session of Hive of which the
// recount read a request: a request of a transcript that the recount did not read, which Hive also
// holds from telemetry, is `only_in_hive`, and never a side request that the recount takes over.
//
// Two billings are alike where they name the same uses, the same `uses_unreported`, and the same
// conditions once the settings that the table names neutral are left out of both: a neutral
// setting changes no price, whether a side names it or not.
//
// The rules of the verdict, with `hive`, or `held` where there is no `hive`:
// - the run's money, and its tokens of each class, differ by less than 2 % from the recount's;
// - each row by agent and by model does the same, or differs by less than one cent;
// - no difference is `unexplained`;
// - something was compared: a side holds a request of known cost.
// `within` where all four hold, `outside` where a total or a row does not, `unexplained` where a
// difference has no cause, and `nothing_compared` where neither side holds a request of known
// cost, as where neither holds a request at all. A difference with a cause still counts against the
// 2 %, and a request of unknown cost on one side is money that the other side counts.

import { add, nothing } from "./recount.mjs";
import { classesOf, cost } from "./prices.mjs";
import { tokensOf } from "./hive.mjs";
import { roundOnce } from "./money.mjs";

/** @typedef {import("./recount.mjs").Recount} Recount */
/** @typedef {import("./recount.mjs").Amounts} Amounts */
/** @typedef {import("./hive.mjs").Side} Side */
/** @typedef {import("./hive.mjs").HiveRequest} HiveRequest */
/** @typedef {import("./prices.mjs").Table} Table */
/** @typedef {import("./prices.mjs").Cost} Cost */
/** @typedef {import("./prices.mjs").Condition} Condition */
/** @typedef {import("./transcript.mjs").Request} Request */

/** The share within which two totals agree: two in a hundred. */
export const WITHIN = { numerator: 2n, denominator: 100n };

/** A difference that a row may have whatever its share: one cent, in micro-dollars. */
export const CENT = 10_000n;

/** How long before the newest request of a live run a request may be on one side alone. */
export const IN_FLIGHT_MS = 300_000;

/** The source of the events of a harness's telemetry. */
export const TELEMETRY = "telemetry";

/**
 * Why the two sides do not hold a request alike, each with the one test that gives it:
 *
 * - `side_request`: Hive alone, from telemetry, and no line of the transcripts names it;
 * - `in_flight`: one side alone, while the run is live, within `IN_FLIGHT_MS` of the newest request;
 * - `copied_in_hive`: Hive holds a request that the recount set aside as a copy of a fork;
 * - `twice_in_hive`: Hive holds a further event of a request that it holds already;
 * - `only_in_hive`: Hive alone, from any other source;
 * - `only_in_recount`: the recount alone, in a file of which Hive holds other requests;
 * - `not_in_run`: the recount alone, in a file of which Hive holds no request in this run;
 * - `model_differs`, `tokens_differ`, `billing_differs`: both hold it, and that part differs;
 * - `agent_differs`: Hive gives the requests of one file to more than one agent;
 * - `unpriced_in_hive`, `unpriced_in_recount`: both hold it alike but for a billing that one side
 *   prices and the other does not, as a setting of `inference_geo` that the table does not name
 *   (decision D11 of #26);
 * - `pricing`: a row whose `hive` and `held` differ, in money beyond half a micro-dollar a request,
 *   in requests, or in requests of unknown cost;
 * - `unexplained`: a request that both hold alike and that the recount prices otherwise, or a row
 *   whose gap between `held` and `recount` the causes above do not make.
 *
 * `side_request` and `in_flight` follow from how the harness writes and are no finding. Every other
 * cause is a finding, filed against the block that owns the path. `unexplained` fails the verdict.
 * @typedef {"side_request" | "in_flight" | "copied_in_hive" | "twice_in_hive" | "only_in_hive" | "only_in_recount" | "not_in_run" | "model_differs" | "tokens_differ" | "billing_differs" | "agent_differs" | "unpriced_in_hive" | "unpriced_in_recount" | "pricing" | "unexplained"} Cause
 */

/** Every cause, in the order of the table. @type {Cause[]} */
export const CAUSES = [
  "side_request",
  "in_flight",
  "copied_in_hive",
  "twice_in_hive",
  "only_in_hive",
  "only_in_recount",
  "not_in_run",
  "model_differs",
  "tokens_differ",
  "billing_differs",
  "agent_differs",
  "unpriced_in_hive",
  "unpriced_in_recount",
  "pricing",
  "unexplained",
];

/** The causes that follow from how the harness writes, and that no block has to fix. */
export const BY_DESIGN = new Set(["side_request", "in_flight"]);

/**
 * @typedef {object} Difference
 * @property {Cause} cause
 * @property {string | null} request the harness's id, kept on the node
 * @property {string | null} agent Hive's id of the agent, kept on the node
 * @property {string | null} model
 * @property {bigint} moves what it adds to `held` against `recount`, in micro-dollars
 * @property {bigint} worth the known cost of what it is about, in micro-dollars
 * @property {string} says what differs, in words, with no name
 */

/**
 * @typedef {object} Row
 * @property {string} key an agent's id, a model, or a class; "" for no agent
 * @property {Amounts | null} hive
 * @property {Amounts} held
 * @property {Amounts} recount
 * @property {boolean} within
 */

/**
 * @typedef {object} ClassRow
 * @property {string} key a class of tokens
 * @property {number | null} hive tokens
 * @property {number} held tokens
 * @property {number} recount tokens
 * @property {bigint} heldMicros the money of the class, rounded once over the class
 * @property {bigint} recountMicros
 * @property {boolean} within
 */

/**
 * @typedef {object} Comparison
 * @property {Row} total
 * @property {Amounts} transcripts the requests of the transcripts alone, without the side requests
 * @property {Row[]} byAgent
 * @property {Row[]} byModel
 * @property {ClassRow[]} byClass
 * @property {Difference[]} differences
 * @property {Record<Cause, { count: number, micros: bigint }>} byCause
 * @property {boolean} live the run had not ended when it was compared
 * @property {boolean} priced whether Hive's own cost table was there to compare
 * @property {Record<string, string | null>} roots the parent of each agent of Hive, null for a root
 * @property {Verdict} verdict
 */

/** @typedef {"within" | "outside" | "unexplained" | "nothing_compared"} Verdict */

/** Every verdict, in the order of the rules. @type {Verdict[]} */
export const VERDICTS = ["within", "outside", "unexplained", "nothing_compared"];

/** @param {bigint} a */
const abs = (a) => (a < 0n ? -a : a);

/**
 * Whether two whole numbers differ by less than two in a hundred of the second. Nothing agrees
 * only with nothing.
 * @param {bigint} a
 * @param {bigint} b
 * @returns {boolean}
 */
export function within(a, b) {
  const d = abs(a - b);
  if (b === 0n) return a === 0n;
  return d * WITHIN.denominator < WITHIN.numerator * abs(b);
}

/**
 * Whether two figures of a row by agent or by model agree: their money within 2 %, or within a cent.
 * @param {Amounts} a
 * @param {Amounts} b
 */
const rowWithin = (a, b) => within(a.micros, b.micros) || abs(a.micros - b.micros) < CENT;

/**
 * The question to the table about a request that Hive holds.
 * @param {Table} table
 * @param {HiveRequest} request
 * @returns {Cost}
 */
export function heldCost(table, request) {
  return cost(table, { model: request.model, at: request.at, tokens: request.tokens, conditions: request.conditions, uses: request.uses, usesUnreported: request.usesUnreported });
}

/**
 * A billing as a text to compare, without the settings that the table names neutral.
 * @param {Table} table
 * @param {Condition[]} conditions
 * @param {Record<string, number>} uses
 * @param {boolean} unreported
 */
function billingOf(table, conditions, uses, unreported) {
  const kept = conditions.filter((c) => !table.neutral.some((n) => n.name === c.name && n.setting === c.setting)).map((c) => `${c.name}=${c.setting}`);
  const counted = Object.entries(uses)
    .filter(([, n]) => n > 0)
    .map(([unit, n]) => `${unit}=${n}`);
  return JSON.stringify([kept.sort(), counted.sort(), unreported]);
}

/** @param {import("./prices.mjs").Tokens} t */
const tokensText = (t) =>
  JSON.stringify([
    t.input,
    t.output,
    t.cacheRead,
    Object.entries(t.cacheWrite)
      .filter(([, n]) => n > 0)
      .sort(),
  ]);

/** @param {Cost | undefined} c */
const knownOf = (c) => (c?.known ? c.micros : 0n);

/**
 * Amounts from one entry `amounts` of a cost table of the API, `CostAmounts`.
 * @param {any} amounts
 * @returns {Amounts}
 */
export function amountsOf(amounts) {
  const out = nothing();
  out.requests = Number(amounts?.requests ?? 0);
  out.micros = BigInt(amounts?.cost?.money ?? 0);
  out.unpriced = Number(amounts?.cost?.unpriced ?? 0);
  out.tokens = tokensOf(amounts?.tokens) ?? out.tokens;
  return out;
}

/**
 * Adds amounts into amounts, in place: requests, tokens, money and requests of unknown cost.
 * @param {Amounts} into
 * @param {Amounts} more
 */
function addAmounts(into, more) {
  into.requests += more.requests;
  into.micros += more.micros;
  into.unpriced += more.unpriced;
  into.tokens.input += more.tokens.input;
  into.tokens.output += more.tokens.output;
  into.tokens.cacheRead += more.tokens.cacheRead;
  for (const [ms, n] of Object.entries(more.tokens.cacheWrite)) into.tokens.cacheWrite[ms] = (into.tokens.cacheWrite[ms] ?? 0) + n;
}

/**
 * The comparison of one run.
 * @param {Recount} recount
 * @param {Side} side
 * @param {Table} table the table that the recount priced with, for the requests that Hive holds
 * @returns {Comparison}
 */
export function compare(recount, side, table) {
  /** @type {Difference[]} */
  const differences = [];
  /** @type {Map<string, HiveRequest[]>} */
  const hiveById = new Map();
  for (const request of [...side.requests].sort((a, b) => a.at - b.at || (a.event < b.event ? -1 : a.event > b.event ? 1 : 0))) {
    hiveById.set(request.id, [...(hiveById.get(request.id) ?? []), request]);
  }
  /** @type {Map<string, Cost>} */
  const heldPriced = new Map(side.requests.map((r) => [r.event, heldCost(table, r)]));
  const newest = [...side.requests, ...recount.requests].reduce((n, r) => (r.at > n ? r.at : n), -Infinity);
  // A run that the comparison is given and that has not ended is live; a sample has no run.
  const live = side.run !== null && side.run !== undefined && (side.run.end === null || side.run.end === undefined);
  /** @param {number} at */
  const inFlight = (at) => live && at > newest - IN_FLIGHT_MS;
  const copied = new Set(recount.setAside.copied);
  const ours = new Set(recount.requests.map((r) => r.id));
  /** @param {{ agent: string | null, session: string | null }} r */
  const whose = (r) => JSON.stringify([r.agent, r.session]);
  // The agents and sessions of Hive of which the recount read a request: a side request is one of these.
  const met = new Set(recount.requests.flatMap((r) => hiveById.get(r.id)?.slice(0, 1) ?? []).map(whose));

  // The agent of each file: the agents of Hive of its requests that Hive holds.
  /** @type {Map<string, Map<string, number>>} */
  const agentsOfFile = new Map();
  for (const request of recount.requests) {
    const first = hiveById.get(request.id)?.[0];
    if (first === undefined) continue;
    const agents = agentsOfFile.get(request.file) ?? new Map();
    agents.set(first.agent ?? "", (agents.get(first.agent ?? "") ?? 0) + 1);
    agentsOfFile.set(request.file, agents);
  }
  /** @param {string} file @returns {string | null} */
  const agentOfFile = (file) => {
    const agents = agentsOfFile.get(file);
    if (agents === undefined) return null;
    const [best] = [...agents].sort((a, b) => b[1] - a[1] || (a[0] < b[0] ? -1 : 1));
    return best[0] === "" ? null : best[0];
  };

  // The three figures, by agent and by model.
  const held = { total: nothing(), byAgent: new Map(), byModel: new Map() };
  const counted = { total: nothing(), byAgent: new Map(), byModel: new Map() };
  const transcripts = nothing();
  /** @type {Map<string, bigint>} */
  const heldClass = new Map();
  /** @type {Map<string, bigint>} */
  const countedClass = new Map();
  /**
   * @param {typeof held} figure
   * @param {Map<string, bigint>} classes
   * @param {{ tokens: import("./prices.mjs").Tokens, uses: Record<string, number> }} request
   * @param {Cost} c
   * @param {string | null} agent
   * @param {string} model
   */
  const count = (figure, classes, request, c, agent, model) => {
    add(figure.total, request, c);
    const a = agent ?? "";
    figure.byAgent.set(a, add(figure.byAgent.get(a) ?? nothing(), request, c));
    figure.byModel.set(model, add(figure.byModel.get(model) ?? nothing(), request, c));
    if (c.known) for (const [cls, part] of Object.entries(c.byClass)) classes.set(cls, (classes.get(cls) ?? 0n) + part);
  };
  for (const request of side.requests) count(held, heldClass, request, /** @type {Cost} */ (heldPriced.get(request.event)), request.agent, request.model);
  // An event that does not read as a request is a request of unknown cost, as the page counts it.
  held.total.requests += side.unread ?? 0;
  held.total.unpriced += side.unread ?? 0;

  /**
   * @param {Cause} cause
   * @param {{ id: string, model: string }} request
   * @param {string | null} agent
   * @param {bigint} moves
   * @param {bigint} worth
   * @param {string} says
   */
  const differ = (cause, request, agent, moves, worth, says) => differences.push({ cause, request: request.id, agent, model: request.model, moves, worth, says });

  // Each request of the transcripts.
  for (const request of recount.requests) {
    const mine = /** @type {Cost} */ (recount.priced.get(request.id));
    const theirs = hiveById.get(request.id);
    const first = theirs?.[0];
    const agent = first?.agent ?? agentOfFile(request.file);
    count(counted, countedClass, request, mine, agent, request.model);
    add(transcripts, request, mine);
    if (first === undefined) {
      const cause = inFlight(request.at) ? "in_flight" : agentsOfFile.has(request.file) ? "only_in_recount" : "not_in_run";
      differ(cause, request, agent, -knownOf(mine), knownOf(mine), "a request of the transcripts that Hive does not hold");
      continue;
    }
    for (const extra of /** @type {HiveRequest[]} */ (theirs).slice(1)) {
      const worth = knownOf(heldPriced.get(extra.event));
      differ("twice_in_hive", request, extra.agent, worth, worth, `a further event of the request, from ${extra.source}`);
    }
    const hc = /** @type {Cost} */ (heldPriced.get(first.event));
    const moves = knownOf(hc) - knownOf(mine);
    const conditions = Object.entries(request.conditions).map(([name, setting]) => ({ name, setting }));
    if (first.model !== request.model) differ("model_differs", request, agent, moves, abs(moves), "the model differs");
    else if (tokensText(first.tokens) !== tokensText(request.tokens)) differ("tokens_differ", request, agent, moves, abs(moves), "the tokens differ");
    else if (billingOf(table, first.conditions, first.uses, first.usesUnreported) !== billingOf(table, conditions, request.uses, request.usesUnreported)) {
      if (hc.known && !mine.known) differ("unpriced_in_recount", request, agent, moves, knownOf(hc), `the recount cannot price its billing: ${mine.why}`);
      else if (!hc.known && mine.known) differ("unpriced_in_hive", request, agent, moves, knownOf(mine), `the recount cannot price Hive's billing: ${hc.why}`);
      else differ("billing_differs", request, agent, moves, abs(moves), "what it was billed under differs");
    } else if (hc.known !== mine.known || moves !== 0n) differ("unexplained", request, agent, moves, abs(moves), "held alike and priced otherwise");
  }

  // Each request that Hive holds and the transcripts do not.
  for (const [id, theirs] of hiveById) {
    if (ours.has(id)) continue;
    theirs.forEach((request, index) => {
      const c = /** @type {Cost} */ (heldPriced.get(request.event));
      const worth = knownOf(c);
      if (index > 0) {
        differ("twice_in_hive", request, request.agent, worth, worth, `a further event of the request, from ${request.source}`);
        return;
      }
      if (request.source === TELEMETRY && !copied.has(id) && met.has(whose(request))) {
        count(counted, countedClass, request, c, request.agent, request.model);
        differ("side_request", request, request.agent, 0n, worth, "a request of the telemetry that no transcript holds, added to the recount");
        return;
      }
      const cause = copied.has(id) ? "copied_in_hive" : inFlight(request.at) ? "in_flight" : "only_in_hive";
      differ(cause, request, request.agent, worth, worth, `a request that Hive holds from ${request.source} and the transcripts do not`);
    });
  }

  // A file whose requests Hive gives to more than one agent.
  for (const [file, agents] of agentsOfFile) {
    if (agents.size < 2) continue;
    const main = agentOfFile(file);
    const others = [...agents].filter(([a]) => a !== (main ?? "")).reduce((n, [, k]) => n + k, 0);
    differences.push({ cause: "agent_differs", request: null, agent: main, model: null, moves: 0n, worth: 0n, says: `Hive gives ${others} of the requests of one file to another agent than the rest` });
  }

  // Hive's own figure, where its cost table was given.
  const priced = side.cost !== null && side.cost !== undefined;
  /** @type {{ total: Amounts, byAgent: Map<string, Amounts>, byModel: Map<string, Amounts> } | null} */
  const hive = priced ? { total: amountsOf(side.cost.total), byAgent: new Map(), byModel: new Map() } : null;
  if (hive !== null) {
    for (const row of side.cost.rows ?? []) {
      const amounts = amountsOf(row.amounts);
      const agent = row.key?.find((/** @type {any} */ k) => k.by === "agent")?.agent ?? "";
      const model = row.key?.find((/** @type {any} */ k) => k.by === "model")?.model ?? "";
      const a = hive.byAgent.get(agent) ?? nothing();
      addAmounts(a, amounts);
      hive.byAgent.set(agent, a);
      const m = hive.byModel.get(model) ?? nothing();
      addAmounts(m, amounts);
      hive.byModel.set(model, m);
    }
  }

  /**
   * The rows of one key, each with its pricing and its reconciliation.
   * @param {"agent" | "model"} by
   * @returns {Row[]}
   */
  const rowsBy = (by) => {
    const figure = by === "agent" ? "byAgent" : "byModel";
    const keys = new Set([...held[figure].keys(), ...counted[figure].keys(), ...(hive?.[figure].keys() ?? [])]);
    return [...keys].sort().map((key) => {
      const h = hive === null ? null : (hive[figure].get(key) ?? nothing());
      const he = held[figure].get(key) ?? nothing();
      const re = counted[figure].get(key) ?? nothing();
      const judged = h ?? he;
      return { key, hive: h, held: he, recount: re, within: rowWithin(judged, re) };
    });
  };
  const byAgent = rowsBy("agent");
  const byModel = rowsBy("model");
  const total = { key: "", hive: hive?.total ?? null, held: held.total, recount: counted.total, within: false };

  // Pricing: Hive's figure against the held one, row by row.
  for (const [by, rows] of /** @type {const} */ ([["agent", byAgent], ["model", byModel]])) {
    for (const row of rows) {
      if (row.hive === null) continue;
      const gap = row.hive.micros - row.held.micros;
      if (abs(gap) * 2n > BigInt(row.held.requests) || row.hive.requests !== row.held.requests || row.hive.unpriced !== row.held.unpriced) {
        differences.push({
          cause: "pricing",
          request: null,
          agent: by === "agent" ? row.key || null : null,
          model: by === "model" ? row.key : null,
          moves: 0n,
          worth: abs(gap),
          says: `Hive's ${by} row and its events priced by the recount differ: ${row.hive.requests} against ${row.held.requests} requests, ${row.hive.unpriced} against ${row.held.unpriced} of unknown cost`,
        });
      }
    }
  }

  // Reconciliation: the moves of each row by agent make its gap between held and recount.
  for (const row of byAgent) {
    const moved = differences.filter((d) => (d.agent ?? "") === row.key).reduce((s, d) => s + d.moves, 0n);
    if (moved !== row.held.micros - row.recount.micros) {
      differences.push({ cause: "unexplained", request: null, agent: row.key || null, model: null, moves: 0n, worth: abs(row.held.micros - row.recount.micros - moved), says: "the causes do not make the gap of the row" });
    }
  }

  // By class: tokens on all three sides, and the money of each class on the two that the recount prices.
  const hiveTokens = hive?.total.tokens ?? null;
  /** @param {import("./prices.mjs").Tokens | null} t @returns {Map<string, number>} */
  const tokenClasses = (t) => new Map(t === null ? [] : classesOf(t));
  const ht = tokenClasses(hiveTokens);
  const het = tokenClasses(held.total.tokens);
  const ret = tokenClasses(counted.total.tokens);
  const classKeys = [...new Set([...ht.keys(), ...het.keys(), ...ret.keys()])];
  const order = (/** @type {string} */ k) => ["input", "output", "cache_read"].indexOf(k) + 1 || 4 + Number(k.split(":")[1] ?? 0);
  /** @type {ClassRow[]} */
  const byClass = classKeys
    .sort((a, b) => order(a) - order(b))
    .map((key) => {
      const h = hiveTokens === null ? null : (ht.get(key) ?? 0);
      const he = het.get(key) ?? 0;
      const re = ret.get(key) ?? 0;
      return { key, hive: h, held: he, recount: re, heldMicros: roundOnce(heldClass.get(key) ?? 0n), recountMicros: roundOnce(countedClass.get(key) ?? 0n), within: within(BigInt(h ?? he), BigInt(re)) };
    });

  const judged = total.hive ?? total.held;
  total.within = within(judged.micros, total.recount.micros) && byClass.every((row) => row.within);

  /** @type {Record<Cause, { count: number, micros: bigint }>} */
  const byCause = /** @type {any} */ (Object.fromEntries(CAUSES.map((cause) => [cause, { count: 0, micros: 0n }])));
  for (const d of differences) {
    byCause[d.cause].count++;
    byCause[d.cause].micros += d.worth;
  }
  // Nothing was compared where no side holds a request of known cost: `within` of nothing against
  // nothing is no agreement.
  const known = (/** @type {Amounts | null} */ a) => (a === null ? 0 : a.requests - a.unpriced);
  const compared = known(total.hive) + known(total.held) + known(total.recount) > 0;
  /** @type {Verdict} */
  const verdict =
    byCause.unexplained.count > 0 ? "unexplained" : !compared ? "nothing_compared" : total.within && byAgent.every((r) => r.within) && byModel.every((r) => r.within) ? "within" : "outside";
  /** @type {Record<string, string | null>} */
  const roots = {};
  for (const view of side.agents ?? []) if (typeof view?.agent?.id === "string") roots[view.agent.id] = view.agent.parent ?? null;
  return { total, transcripts, byAgent, byModel, byClass, differences, byCause, live, priced, roots, verdict };
}
