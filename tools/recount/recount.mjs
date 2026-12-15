// The recount: the requests of a run's transcripts, each counted once, priced from the price table
// and summed by file, by model and by class of tokens.
//
// - The files are read in the order of their first line's time. A request that two files hold, and
//   that neither sets aside as a copy, counts once, in the file where it came first, and the other
//   is counted as a duplicate.
// - Each request is priced on its own, at its time, and rounded once. A request whose cost is
//   unknown is counted as unpriced, with its reason, and never as a cost of nothing.
// - Every sum is exact: tokens as whole numbers, money as bigints.
//
// It reads files and prices them. It starts no process, asks no server and reads no clock, so that
// it is a program of its own beside Hive.

/** @typedef {import("./prices.mjs").Table} Table */
/** @typedef {import("./prices.mjs").Tokens} Tokens */
/** @typedef {import("./prices.mjs").Cost} Cost */
/** @typedef {import("./transcript.mjs").Request} Request */
/** @typedef {import("./transcript.mjs").Counts} Counts */
/** @typedef {import("./files.mjs").File} File */

/**
 * What a set of requests sums to.
 * @typedef {object} Amounts
 * @property {number} requests
 * @property {Tokens} tokens
 * @property {Record<string, number>} uses
 * @property {bigint} micros the sum of the known costs
 * @property {Record<string, bigint>} byClass millionths of a micro-dollar by class, before rounding
 * @property {number} unpriced the requests whose cost is unknown
 */

/**
 * @typedef {object} FileTotal
 * @property {File} file
 * @property {Amounts} amounts
 * @property {Counts} counts
 * @property {number | null} first
 * @property {number | null} last
 */

/**
 * @typedef {object} Recount
 * @property {{ asOf: string, files: string[] }} table
 * @property {FileTotal[]} files
 * @property {Map<string, Amounts>} byModel
 * @property {Amounts} total
 * @property {Request[]} requests each request once
 * @property {Map<string, Cost>} priced by request
 * @property {{ copied: string[], duplicates: number, synthetic: number, errors: number, notJson: number, partial: number, withoutUsage: number }} setAside
 */

/** Amounts of nothing. @returns {Amounts} */
export function nothing() {
  return {
    requests: 0,
    tokens: { input: 0, output: 0, cacheRead: 0, cacheWrite: {} },
    uses: {},
    micros: 0n,
    byClass: {},
    unpriced: 0,
  };
}

/**
 * Adds one priced request to amounts, in place.
 * @param {Amounts} amounts
 * @param {Request} request
 * @param {Cost} cost
 * @returns {Amounts}
 */
export function add(amounts, request, cost) {
  void request;
  void cost;
  throw new Error("to do: add");
}

/**
 * The recount of a run.
 * @param {{ file: File, text: string }[]} files the run's files, as read
 * @param {Table} table
 * @returns {Recount}
 */
export function recount(files, table) {
  void files;
  void table;
  throw new Error("to do: recount");
}
