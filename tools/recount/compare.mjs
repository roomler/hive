// The comparison of Hive's totals with the recount: by agent, by model and by class of tokens,
// within 2 %, and every difference explained.
//
// Three figures stand side by side for every row:
//
// - `hive`: what Hive shows, from `GET /v1/cost`;
// - `held`: the requests that Hive holds, priced by the recount;
// - `recount`: the requests of the transcripts, priced by the recount, plus the side requests.
//
// `hive` against `held` is the pricing: Hive's projection against the recount's table and
// arithmetic, over the same tokens. `held` against `recount` is the reading: what each side took
// from the harness. Each request is matched by the harness's id of it, and each that the two sides
// do not hold alike gets one cause.
//
// Side requests are the requests that the harness writes to its telemetry and to no transcript, as
// the title of a session and a compaction. Hive holds them from telemetry. The recount cannot read
// them, so it prices the tokens that Hive holds for them and adds them, and says how much they were.
//
// The rules of the verdict:
// - the run's money, and its tokens of each class, differ by less than 2 % between `hive` and
//   `recount`;
// - each row by agent and by model does the same, or differs by less than one cent;
// - no difference is `unexplained`.
// `within` where all three hold, `outside` where a total or a row does not, `unexplained` where a
// difference has no cause. A difference with a cause still counts against the 2 %.
//
// A file of the transcripts stands for the agent of Hive that its matched requests name. A file
// whose requests Hive gives to two agents is a difference of its own, so the rows by agent hold
// Hive's attribution and do not take it on trust.

/** @typedef {import("./recount.mjs").Recount} Recount */
/** @typedef {import("./recount.mjs").Amounts} Amounts */
/** @typedef {import("./hive.mjs").Side} Side */
/** @typedef {import("./prices.mjs").Table} Table */

/** The share within which two totals agree: two in a hundred. */
export const WITHIN = { numerator: 2n, denominator: 100n };

/** A difference that a row may have whatever its share: one cent, in micro-dollars. */
export const CENT = 10_000n;

/** How long before the newest request of a live run a request may be on one side alone. */
export const IN_FLIGHT_MS = 300_000;

/**
 * Why the two sides do not hold a request alike, each with the one test that gives it:
 *
 * - `side_request`: Hive alone, from telemetry, and no line of the transcripts names it;
 * - `in_flight`: one side alone, while the run is live, within `IN_FLIGHT_MS` of the newest request;
 * - `copied_in_hive`: Hive holds a request that the recount set aside as a copy of a fork;
 * - `only_in_hive`: Hive alone, from any other source;
 * - `only_in_recount`: the recount alone, in a file of which Hive holds other requests;
 * - `not_in_run`: the recount alone, in a file of which Hive holds no request in this run;
 * - `tokens_differ`, `model_differs`, `conditions_differ`: both hold it, and that part differs;
 * - `agent_differs`: Hive gives the requests of one file to more than one agent;
 * - `unpriced_in_hive`, `unpriced_in_recount`: one side knows its cost and the other does not;
 * - `pricing`: what remains of a row between `hive` and `held` beyond half a micro-dollar a request;
 * - `unexplained`: what remains of a row between `hive` and `recount` when every cause above is
 *   taken off, beyond half a micro-dollar a request.
 *
 * `side_request` and `in_flight` follow from how the harness writes and are no finding. Every other
 * cause is a finding, filed against the block that owns the path. `unexplained` fails the verdict.
 * @typedef {"side_request" | "in_flight" | "copied_in_hive" | "only_in_hive" | "only_in_recount" | "not_in_run" | "tokens_differ" | "model_differs" | "conditions_differ" | "agent_differs" | "unpriced_in_hive" | "unpriced_in_recount" | "pricing" | "unexplained"} Cause
 */

/** Every cause, in the order of the table. */
export const CAUSES = [
  "side_request",
  "in_flight",
  "copied_in_hive",
  "only_in_hive",
  "only_in_recount",
  "not_in_run",
  "tokens_differ",
  "model_differs",
  "conditions_differ",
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
 * @property {bigint} micros what it moves, priced by the recount
 * @property {string} says what differs, in words, with no name
 */

/**
 * @typedef {object} Row
 * @property {string} key an agent's id, a model, or a class
 * @property {Amounts} hive
 * @property {Amounts} held
 * @property {Amounts} recount
 * @property {Amounts} side the side requests within `recount`
 * @property {boolean} within
 */

/**
 * @typedef {object} Comparison
 * @property {Row} total
 * @property {Row[]} byAgent
 * @property {Row[]} byModel
 * @property {Row[]} byClass
 * @property {Difference[]} differences
 * @property {Record<Cause, { count: number, micros: bigint }>} byCause
 * @property {boolean} live the run had not ended when it was compared
 * @property {"within" | "outside" | "unexplained"} verdict
 */

/**
 * Whether two whole numbers differ by less than two in a hundred of the second. Nothing agrees
 * only with nothing.
 * @param {bigint} a
 * @param {bigint} b
 * @returns {boolean}
 */
export function within(a, b) {
  const d = a > b ? a - b : b - a;
  if (b === 0n) return a === 0n;
  return d * WITHIN.denominator < WITHIN.numerator * (b < 0n ? -b : b);
}

/**
 * The comparison of one run.
 * @param {Recount} recount
 * @param {Side} side
 * @param {Table} table the table that the recount priced with, for the requests of Hive alone
 * @returns {Comparison}
 */
export function compare(recount, side, table) {
  void recount;
  void side;
  void table;
  throw new Error("to do: compare");
}
