// One transcript of Claude Code, read for its requests and for nothing else.
//
// The recount reads the format as the harness writes it, from the recorded fixtures of the adapter
// and from the person's own files, and shares no code with the importer of `hive-claude`. Its rules:
//
// - A file is JSON lines. A line ending in CR LF reads as one ending in LF. A last line without its
//   end is a line still being written, and waits: it is counted as `partial` and not read.
// - A line of `type` `assistant` with `message.usage` and `message.model` is a line of a request. Its
//   request is its `requestId`, or `message.id` where a line has no `requestId`. One request is
//   written over several lines, one for each block of its content, and is one request.
// - The usage of a request is that of its last line. A request whose lines state different usage is
//   counted as `linesDiffer`, so that a comparison can say why it differs where it does.
// - The model `<synthetic>`, or any model in angle brackets, is a line that the harness made and no
//   model answered: set aside and counted. So is a line with `isApiErrorMessage`.
// - A line whose `requestSessionId` is there and differs from its `sessionId` is a copy of the
//   history of another session, as a fork writes it: set aside and counted, by its request.
// - Tokens: `input_tokens`, `output_tokens`, `cache_read_input_tokens`, and the cache writes of
//   `cache_creation` by lifetime, `ephemeral_5m_input_tokens` and `ephemeral_1h_input_tokens`. Where
//   `cache_creation` is missing, `cache_creation_input_tokens` are writes of five minutes. Where both
//   are there and do not agree, the split by lifetime is taken and `splitDiffers` is set.
// - Uses: each count of `server_tool_use`, by its name, such as `web_search_requests`.
// - Conditions: each field of the usage whose name the price table knows, with its text.
// - `iterations`, where a line has them, are summed by class and held against the usage. A request
//   where the two differ is counted as `iterationsDiffer`, and the usage is taken.
// - Every other `type`, and an assistant line without usage, is counted by its type and not read.
//   Nothing is dropped without a count.
// - The time of a request is the `timestamp` of its first line.
//
// Nothing of the text of a prompt, an answer or a tool is read or kept.

/** @typedef {import("./prices.mjs").Tokens} Tokens */

/**
 * @typedef {object} Request
 * @property {string} id the harness's id of the request
 * @property {string} model
 * @property {number} at milliseconds since 1970, of its first line
 * @property {Tokens} tokens
 * @property {Record<string, string>} conditions
 * @property {Record<string, number>} uses
 * @property {string} file the file it was first read in
 * @property {string} session the `sessionId` of its lines
 * @property {string | null} worker the `agentId` of its lines, in a worker's file
 * @property {number} lines
 * @property {boolean} linesDiffer
 * @property {boolean} iterationsDiffer
 * @property {boolean} splitDiffers
 */

/**
 * @typedef {object} Counts
 * @property {number} lines every line with its end that is not blank
 * @property {Record<string, number>} byType every `type`, read or not; a line with no `type` under ""
 * @property {number} blank
 * @property {number} notJson lines that are no JSON object
 * @property {number} withoutUsage assistant lines with no usage or no model
 * @property {number} synthetic
 * @property {number} errors
 * @property {number} copied lines that copy another session's history
 * @property {number} withoutId assistant lines with neither `requestId` nor `message.id`
 * @property {number} withoutTime assistant lines with no time that reads
 * @property {number} badUsage assistant lines whose usage holds a count that is no whole number
 * @property {number} requestLines lines read into a request
 * @property {number} partial a last line without its end, which waits
 */

/**
 * @typedef {object} Read
 * @property {Request[]} requests in the order of their first line
 * @property {string[]} copied the requests of lines that copy another session's history
 * @property {Counts} counts
 * @property {{ session: string | null, worker: string | null, first: number | null, last: number | null }} of
 */

/** The milliseconds of each unit of a lifetime. */
const UNIT = { s: 1_000, m: 60_000, h: 3_600_000 };

/** A field of `cache_creation` that gives the writes of one lifetime. */
const LIFETIME_FIELD = /^ephemeral_(\d+)([smh])_input_tokens$/;

/** The writes of a total that states no lifetime: five minutes. */
export const FIVE_MINUTES = String(5 * UNIT.m);

/** @param {unknown} value @returns {value is Record<string, any>} */
const isObject = (value) => typeof value === "object" && value !== null && !Array.isArray(value);

/** @param {unknown} value */
const named = (value) => (typeof value === "string" && value !== "" ? value : null);

/** A count that the usage states, 0 where it states none, and null where it is no count. */
const countOf = (/** @type {unknown} */ value) => (value === undefined || value === null ? 0 : Number.isSafeInteger(value) && /** @type {number} */ (value) >= 0 ? /** @type {number} */ (value) : null);

/**
 * The writes of a usage or of one of its iterations, by lifetime, and whether its total and its
 * split disagree. Null where a count is no count.
 * @param {Record<string, any>} usage
 * @returns {{ byLifetime: Record<string, number>, sum: number, differs: boolean } | null}
 */
function writesOf(usage) {
  const total = countOf(usage.cache_creation_input_tokens);
  if (total === null) return null;
  /** @type {Record<string, number>} */
  const byLifetime = {};
  if (!isObject(usage.cache_creation)) {
    if (total > 0) byLifetime[FIVE_MINUTES] = total;
    return { byLifetime, sum: total, differs: false };
  }
  let sum = 0;
  for (const [field, value] of Object.entries(usage.cache_creation)) {
    const lifetime = LIFETIME_FIELD.exec(field);
    if (lifetime === null) continue;
    const n = countOf(value);
    if (n === null) return null;
    if (n === 0) continue;
    const ms = String(Number(lifetime[1]) * UNIT[/** @type {"s" | "m" | "h"} */ (lifetime[2])]);
    byLifetime[ms] = (byLifetime[ms] ?? 0) + n;
    sum += n;
  }
  const differs = usage.cache_creation_input_tokens !== undefined && usage.cache_creation_input_tokens !== null && total !== sum;
  return { byLifetime, sum, differs };
}

/**
 * What one line states of its request. Null where a count is no count.
 * @param {Record<string, any>} usage
 * @param {Set<string>} conditionNames
 */
function usageOf(usage, conditionNames) {
  const input = countOf(usage.input_tokens);
  const output = countOf(usage.output_tokens);
  const cacheRead = countOf(usage.cache_read_input_tokens);
  const writes = writesOf(usage);
  if (input === null || output === null || cacheRead === null || writes === null) return null;
  /** @type {Tokens} */
  const tokens = { input, output, cacheRead, cacheWrite: writes.byLifetime };

  /** @type {Record<string, number>} */
  const uses = {};
  if (isObject(usage.server_tool_use)) {
    for (const [unit, value] of Object.entries(usage.server_tool_use)) {
      const n = countOf(value);
      if (n === null) return null;
      if (n > 0) uses[unit] = n;
    }
  }

  /** @type {Record<string, string>} */
  const conditions = {};
  for (const name of [...conditionNames].sort()) if (typeof usage[name] === "string") conditions[name] = usage[name];

  let iterationsDiffer = false;
  if (Array.isArray(usage.iterations) && usage.iterations.length > 0) {
    const sum = { input: 0, output: 0, cacheRead: 0, writes: 0 };
    for (const iteration of usage.iterations) {
      const parts = isObject(iteration) ? [countOf(iteration.input_tokens), countOf(iteration.output_tokens), countOf(iteration.cache_read_input_tokens)] : [null];
      const its = isObject(iteration) ? writesOf(iteration) : null;
      if (parts.includes(null) || its === null) {
        iterationsDiffer = true;
        break;
      }
      sum.input += /** @type {number} */ (parts[0]);
      sum.output += /** @type {number} */ (parts[1]);
      sum.cacheRead += /** @type {number} */ (parts[2]);
      sum.writes += its.sum;
    }
    if (sum.input !== input || sum.output !== output || sum.cacheRead !== cacheRead || sum.writes !== writes.sum) iterationsDiffer = true;
  }
  return { tokens, uses, conditions, splitDiffers: writes.differs, iterationsDiffer };
}

/**
 * The requests of one file.
 * @param {string} text the whole file as it stands
 * @param {string} file its path, kept only to name it on the node
 * @param {Set<string>} conditionNames the names that the price table knows as conditions
 * @returns {Read}
 */
export function readFile(text, file, conditionNames) {
  /** @type {Counts} */
  const counts = {
    lines: 0,
    byType: {},
    blank: 0,
    notJson: 0,
    withoutUsage: 0,
    synthetic: 0,
    errors: 0,
    copied: 0,
    withoutId: 0,
    withoutTime: 0,
    badUsage: 0,
    requestLines: 0,
    partial: 0,
  };
  /** @type {Read["of"]} */
  const of = { session: null, worker: null, first: null, last: null };
  /** @type {Map<string, { request: Request, said: string }>} */
  const byId = new Map();
  /** @type {Set<string>} */
  const copied = new Set();

  const pieces = text.split("\n");
  // What follows the last line end is a line that is still being written.
  if (pieces.pop() !== "") counts.partial = 1;

  for (const piece of pieces) {
    const line = piece.endsWith("\r") ? piece.slice(0, -1) : piece;
    if (line.trim() === "") {
      counts.blank++;
      continue;
    }
    counts.lines++;
    /** @type {unknown} */
    let parsed;
    try {
      parsed = JSON.parse(line);
    } catch {
      counts.notJson++;
      continue;
    }
    if (!isObject(parsed)) {
      counts.notJson++;
      continue;
    }
    const entry = parsed;
    const type = typeof entry.type === "string" ? entry.type : "";
    counts.byType[type] = (counts.byType[type] ?? 0) + 1;
    const time = typeof entry.timestamp === "string" ? Date.parse(entry.timestamp) : Number.NaN;
    if (Number.isFinite(time)) {
      if (of.first === null) of.first = time;
      if (of.last === null || time > of.last) of.last = time;
    }
    if (of.session === null && named(entry.sessionId) !== null) of.session = entry.sessionId;
    if (of.worker === null && named(entry.agentId) !== null) of.worker = entry.agentId;
    if (type !== "assistant") continue;

    const message = entry.message;
    if (!isObject(message) || !isObject(message.usage) || typeof message.model !== "string") {
      counts.withoutUsage++;
      continue;
    }
    if (entry.isApiErrorMessage === true) {
      counts.errors++;
      continue;
    }
    if (/^<.*>$/.test(message.model)) {
      counts.synthetic++;
      continue;
    }
    const id = named(entry.requestId) ?? named(message.id);
    if (id === null) {
      counts.withoutId++;
      continue;
    }
    if (typeof entry.requestSessionId === "string" && entry.requestSessionId !== entry.sessionId) {
      counts.copied++;
      copied.add(id);
      continue;
    }
    if (!Number.isFinite(time)) {
      counts.withoutTime++;
      continue;
    }
    const usage = usageOf(message.usage, conditionNames);
    if (usage === null) {
      counts.badUsage++;
      continue;
    }
    counts.requestLines++;
    const said = JSON.stringify([message.model, usage.tokens.input, usage.tokens.output, usage.tokens.cacheRead, Object.entries(usage.tokens.cacheWrite).sort(), Object.entries(usage.uses).sort(), usage.conditions]);
    const before = byId.get(id);
    if (before === undefined) {
      byId.set(id, {
        said,
        request: {
          id,
          model: message.model,
          at: time,
          tokens: usage.tokens,
          conditions: usage.conditions,
          uses: usage.uses,
          file,
          session: named(entry.sessionId) ?? "",
          worker: named(entry.agentId),
          lines: 1,
          linesDiffer: false,
          iterationsDiffer: usage.iterationsDiffer,
          splitDiffers: usage.splitDiffers,
        },
      });
      continue;
    }
    // The usage of a request is that of its last line, which is written when the answer is whole.
    const request = before.request;
    request.lines++;
    if (said !== before.said) request.linesDiffer = true;
    request.model = message.model;
    request.tokens = usage.tokens;
    request.conditions = usage.conditions;
    request.uses = usage.uses;
    request.iterationsDiffer = usage.iterationsDiffer;
    request.splitDiffers = usage.splitDiffers;
  }

  return { requests: [...byId.values()].map((kept) => kept.request), copied: [...copied], counts, of };
}
