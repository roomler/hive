// The recount: the requests of a run's transcripts, each counted once, priced from the price table
// and summed by file, by model and by class of tokens.
//
// - The files are read in the order of their first line's time. A request that two files hold, and
//   that neither sets aside as a copy, counts once, in the file where it came first, and the other
//   is counted as a duplicate. Two files hold one request where they name it by one `requestId`, or
//   by one `message.id` where one of the two gives no `requestId`.
// - Each request is priced on its own, at its time, and rounded once. A request whose cost is
//   unknown is counted as unpriced, with its reason, and never as a cost of nothing.
// - Every sum is exact: tokens as whole numbers, money as bigints.
//
// It reads files and prices them. It starts no process, asks no server and reads no clock, so that
// it is a program of its own beside Hive.

import { cost } from "./prices.mjs";
import { readFile } from "./transcript.mjs";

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
 * @property {Record<string, number>} unknown the unpriced requests by the reason of their cost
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
 * @property {SetAside} setAside
 * @property {{ versions: string[], folders: string[], branches: string[] }} seen what the lines of
 *   every file name beside their requests, each once and sorted
 */

/**
 * What the recount set aside, each counted.
 * @typedef {object} SetAside
 * @property {string[]} copied the requests of lines that copy another session's history
 * @property {number} duplicates requests found again in a later file
 * @property {number} synthetic
 * @property {number} errors
 * @property {number} notJson
 * @property {number} partial
 * @property {number} withoutUsage
 * @property {number} withoutId
 * @property {number} withoutTime
 * @property {number} badUsage
 * @property {number} badCondition
 * @property {number} badUses
 */

/** The counts of a file that the recount sums into what it set aside. @type {(keyof Counts & keyof SetAside)[]} */
const SUMMED = ["synthetic", "errors", "notJson", "partial", "withoutUsage", "withoutId", "withoutTime", "badUsage", "badCondition", "badUses"];

/** Amounts of nothing. @returns {Amounts} */
export function nothing() {
  return {
    requests: 0,
    tokens: { input: 0, output: 0, cacheRead: 0, cacheWrite: {} },
    uses: {},
    micros: 0n,
    byClass: {},
    unpriced: 0,
    unknown: {},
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
  const sum = amounts.tokens;
  const one = request.tokens;
  amounts.requests++;
  sum.input += one.input;
  sum.output += one.output;
  sum.cacheRead += one.cacheRead;
  for (const [ms, n] of Object.entries(one.cacheWrite)) sum.cacheWrite[ms] = (sum.cacheWrite[ms] ?? 0) + n;
  for (const [unit, n] of Object.entries(request.uses)) amounts.uses[unit] = (amounts.uses[unit] ?? 0) + n;
  if (cost.known) {
    amounts.micros += cost.micros;
    for (const [cls, part] of Object.entries(cost.byClass)) amounts.byClass[cls] = (amounts.byClass[cls] ?? 0n) + part;
  } else {
    amounts.unpriced++;
    amounts.unknown[cost.why] = (amounts.unknown[cost.why] ?? 0) + 1;
  }
  return amounts;
}

/**
 * Files in the order of the time of their first line, a file with none last, and by path.
 * @param {{ file: File, read: import("./transcript.mjs").Read }} a
 * @param {{ file: File, read: import("./transcript.mjs").Read }} b
 */
function earlier(a, b) {
  const x = a.read.of.first;
  const y = b.read.of.first;
  if (x !== y) {
    if (x === null) return 1;
    if (y === null) return -1;
    return x - y;
  }
  return a.file.path < b.file.path ? -1 : a.file.path > b.file.path ? 1 : 0;
}

/**
 * The recount of a run.
 * @param {{ file: File, text: string }[]} files the run's files, as read
 * @param {Table} table
 * @returns {Recount}
 */
export function recount(files, table) {
  const read = files.map(({ file, text }) => ({ file, read: readFile(text, file.path, table.conditionNames) })).sort(earlier);
  /** @type {Set<string>} */
  const seen = new Set();
  /** The `message.id` of each request counted, with whether a `requestId` named it. @type {Map<string, boolean>} */
  const messages = new Map();
  /** @type {Set<string>} */
  const copied = new Set();
  /** @type {Request[]} */
  const requests = [];
  /** @type {Map<string, Cost>} */
  const priced = new Map();
  /** @type {Map<string, Amounts>} */
  const byModel = new Map();
  const total = nothing();
  /** @type {SetAside} */
  const setAside = { copied: [], duplicates: 0, synthetic: 0, errors: 0, notJson: 0, partial: 0, withoutUsage: 0, withoutId: 0, withoutTime: 0, badUsage: 0, badCondition: 0, badUses: 0 };
  /** @type {FileTotal[]} */
  const totals = [];
  const named = { versions: new Set(), folders: new Set(), branches: new Set() };

  for (const { file, read: one } of read) {
    for (const id of one.copied) copied.add(id);
    for (const key of /** @type {const} */ (["versions", "folders", "branches"])) for (const value of one.seen[key]) named[key].add(value);
    for (const key of SUMMED) setAside[key] += one.counts[key];
    const amounts = nothing();
    for (const request of one.requests) {
      const byRequestId = request.message === null || request.id !== request.message;
      const before = request.message === null ? undefined : messages.get(request.message);
      if (seen.has(request.id) || (before !== undefined && !(before && byRequestId))) {
        setAside.duplicates++;
        continue;
      }
      seen.add(request.id);
      if (request.message !== null && !messages.has(request.message)) messages.set(request.message, byRequestId);
      const conditions = Object.entries(request.conditions).map(([name, setting]) => ({ name, setting }));
      const priceOf = cost(table, { model: request.model, at: request.at, tokens: request.tokens, conditions, uses: request.uses, usesUnreported: request.usesUnreported });
      priced.set(request.id, priceOf);
      requests.push(request);
      add(amounts, request, priceOf);
      add(total, request, priceOf);
      const model = byModel.get(request.model) ?? nothing();
      byModel.set(request.model, add(model, request, priceOf));
    }
    totals.push({ file, amounts, counts: one.counts, first: one.of.first, last: one.of.last });
  }
  setAside.copied = [...copied].sort();
  /** @param {Set<string>} set */
  const sorted = (set) => [...set].sort();
  return {
    table: { asOf: table.asOf, files: table.files },
    files: totals,
    byModel,
    total,
    requests,
    priced,
    setAside,
    seen: { versions: sorted(named.versions), folders: sorted(named.folders), branches: sorted(named.branches) },
  };
}
