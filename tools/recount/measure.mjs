// The measurement for the re-basing of the plan: the agent-hours and the cost that the blocks built
// so far took, read from Hive, by block and by tier.
//
// - A session belongs to the block whose number its first prompt names first, as `B26` or
//   `b26-recount`. The first prompt is read from Hive's tree (the brief of a worker, as B13
//   imports it) and from nothing else. A session that names none is the coordinator's.
// - The coordinator's agent-hours and cost are spread over the blocks in the share of their own.
// - A session whose first prompt starts `B26 fix` belongs to B26 with the block it fixes kept
//   beside it, so that the fixes of the acceptance are counted against its budget for findings.
// - An agent-hour is an hour of model and tool time of one agent, `time.model` and `time.tools` of
//   the agent's view. Waiting is not an agent-hour, as `docs/plan.md` counts it.
// - The tier of an agent is the tier that its run gave it. An agent of no tier counts under
//   `untiered`, and the proposal leaves the rate of a tier that it did not see as it stands.
//
// What it writes holds numbers and the numbers of blocks, and no name: it goes into the plan.

/** @typedef {import("./hive.mjs").Side} Side */

/** The number of a block in the first prompt of a session. */
export const BLOCK = /\b[Bb](\d{2})\b/;

/** The start of the brief of a fix of the acceptance. */
export const FIX = /^\s*B26 fix\b/;

/**
 * @typedef {object} Spent
 * @property {number} agentHours
 * @property {bigint} micros
 * @property {Record<string, number>} hoursByTier
 * @property {number} sessions
 */

/**
 * @typedef {object} Measured
 * @property {Record<string, Spent>} blocks by `Bnn`
 * @property {Record<string, Spent>} fixes the fixes of the acceptance, by the block they fixed
 * @property {Spent} coordinator before it is spread
 * @property {{ runs: number, from: string, to: string, inUse: string[] }} over the first and the last day,
 *   as `YYYY-MM-DD`, and each day on which a run of the person had a request: the days in use
 */

/**
 * The block that a first prompt names, or null.
 * @param {string} prompt
 * @returns {{ block: string, fix: boolean } | null}
 */
export function blockOf(prompt) {
  const fix = FIX.test(prompt);
  const found = prompt.match(BLOCK);
  if (!found) return null;
  return { block: `B${found[1]}`, fix };
}

/**
 * What the blocks took over the given runs.
 * @param {Side[]} runs
 * @returns {Measured}
 */
export function measure(runs) {
  void runs;
  throw new Error("to do: measure");
}

/**
 * What the plan is asked to change: the hours of a unit and the rates of the tiers that the
 * measurement replaces, beside those of `plan/rates.mjs`, and the blocks whose actual hours stand.
 * It proposes; the change of the plan is B01's.
 * @param {Measured} measured
 * @param {{ unitHours: number, rates: Record<string, number>, units: Record<string, number> }} planned
 * @returns {{ unitHours: number, rates: Record<string, number>, blocks: Record<string, { units: number, agentHours: number, dollars: number }> }}
 */
export function proposal(measured, planned) {
  void measured;
  void planned;
  throw new Error("to do: proposal");
}
