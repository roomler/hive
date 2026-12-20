// Hive's side of the comparison, read through its API on loopback, as any client of the API reads
// it. This module is the one module of the recount that talks to Hive, and it reads only.
//
// - The door is the file `api.json` in the home: `HIVE_HOME`, or `.hive` in the user's home folder.
//   It is taken only where it is a plain file and no link, and on the systems with file modes only
//   where it is the user's own and nobody else may write it. Otherwise the comparison says that
//   there is no daemon of the user's own, and ends.
// - Every request goes to `127.0.0.1` at the port of the file, with the token as Bearer, a fresh
//   `Hive-Nonce`, and a bound of 30 s on a socket that stays silent. An answer is taken only where
//   its `Hive-Proof` is the HMAC-SHA256 of the nonce under the proof key of the file, so that a
//   program that took the port after the daemon ended is not read. No other host is ever asked.
// - The routes, all in `crates/hive-api/openapi.json`:
//   - `GET /v1/runs?name=` to name a run by its name, and `GET /v1/runs/{run}/tree` for the run, its
//     agents and their sessions;
//   - `GET /v1/cost?run=&by=agent,model` for Hive's totals, as the cockpit shows them;
//   - `GET /v1/events?run=&kind=model_request.completed`, page by page after the cursor of the
//     page before, for each request that Hive holds, with its source, its agent, its model, its
//     tokens and its billing. An item is kept by the id of its event: a later item of one id takes
//     the place of the earlier, a `left` drops it, and an `unread` or `other` item is counted;
//   - `GET /v1/installation` for the version of the build that answers.

import crypto from "node:crypto";
import fs from "node:fs";
import http from "node:http";
import os from "node:os";
import path from "node:path";

/** @typedef {import("./prices.mjs").Tokens} Tokens */
/** @typedef {import("./prices.mjs").Condition} Condition */

/** The bound on a socket that says nothing, in milliseconds. */
export const BOUND_MS = 30_000;

/** The most events of one page, the most that the route gives. */
export const PAGE = 1000;

/** The name of the door in the home. */
export const API_FILE = "api.json";

/** The kind of a completed request. */
export const COMPLETED = "model_request.completed";

/** @typedef {{ port: number, token: string, proof: string }} Door */

/** @typedef {(route: string, query?: Record<string, string>) => Promise<any>} Get */

/**
 * A request as Hive holds it, from one event `model_request.completed`.
 * @typedef {object} HiveRequest
 * @property {string} event the id of its event
 * @property {string} id the harness's id of the request, `data.harness_id`
 * @property {string} source the source of the event: `transcript_import`, `telemetry` and the rest
 * @property {string | null} agent
 * @property {string | null} session
 * @property {number} at milliseconds since 1970
 * @property {string} model
 * @property {Tokens} tokens
 * @property {Condition[]} conditions
 * @property {Record<string, number>} uses
 * @property {boolean} usesUnreported
 */

/**
 * @typedef {object} Side
 * @property {any} run the run, `Run` of the API
 * @property {any[]} agents `AgentView` of each agent of the run
 * @property {any[]} sessions `SessionView` of each session of the run
 * @property {any} cost the cost table by agent and model, `CostTable`
 * @property {HiveRequest[]} requests
 * @property {number} unread events of the kind that this build does not read, or that do not read as a request
 * @property {string} build the version of Hive's build
 * @property {string | null} projectPath the folder of the run's project, `RunView.project_path`, for the gate
 * @property {string | null} node the node of the home, `Installation.node`, for the gate
 * @property {string | null} person the person of the home, `Installation.person`, for the gate
 */

/**
 * The codes of a refusal that the API document names, `ErrorCode` of revision 1.10.0, which the
 * body of a refusal carries as `error`. Any other is said as `unknown`, so that no text of an
 * answer reaches the terminal.
 */
export const CODES = new Set(["host_refused", "origin_refused", "token_missing", "token_refused", "code_refused", "token_needed", "not_found", "method_not_allowed", "bad_parameter", "cursor_malformed", "bad_body", "body_too_large", "cursor_unknown", "command_conflict", "command_refused", "not_built", "busy", "internal", "other"]);

/**
 * The code of the body of a refusal, as the terminal may say it.
 * @param {string} text
 * @returns {string}
 */
export function codeOf(text) {
  try {
    const code = JSON.parse(text)?.error;
    return typeof code === "string" && CODES.has(code) ? code : "unknown";
  } catch {
    return "unknown";
  }
}

/** An answer of the API that is no success, or that is not the daemon's. */
export class NotAnswered extends Error {
  /**
   * @param {string} route
   * @param {number | null} status
   * @param {string} why
   */
  constructor(route, status, why) {
    super(`${route}: ${why}`);
    this.route = route;
    this.status = status;
    this.why = why;
  }
}

/**
 * The home of Hive on this node.
 * @param {Record<string, string | undefined>} env
 * @param {string} userHome
 * @param {path.PlatformPath} [paths]
 * @returns {string}
 */
export function homeOf(env, userHome, paths = path) {
  const home = env.HIVE_HOME;
  return typeof home === "string" && home !== "" ? home : paths.join(userHome, ".hive");
}

/**
 * The door of the daemon of this user's home, or null where there is none of the user's own.
 * @param {string} home
 * @param {{ uid: number | null }} [user] the user's id on a system with file modes, null on Windows
 * @returns {Door | null}
 */
export function doorOf(home, user = { uid: typeof process.getuid === "function" ? process.getuid() : null }) {
  const file = path.join(home, API_FILE);
  let stat;
  try {
    stat = fs.lstatSync(file);
  } catch {
    return null;
  }
  if (!stat.isFile()) return null;
  if (user.uid !== null && (stat.uid !== user.uid || (stat.mode & 0o022) !== 0)) return null;
  let api;
  try {
    api = JSON.parse(fs.readFileSync(file, "utf8"));
  } catch {
    return null;
  }
  const port = api?.port;
  if (!Number.isInteger(port) || port < 1 || port > 65_535) return null;
  if (typeof api.token !== "string" || api.token === "") return null;
  if (typeof api.proof !== "string" || !/^[0-9a-f]{64}$/.test(api.proof)) return null;
  return { port, token: api.token, proof: api.proof };
}

/**
 * The proof of a nonce under a proof key, both as hexadecimal digits.
 * @param {string} key
 * @param {string} nonce
 * @returns {string}
 */
export function proofOf(key, nonce) {
  return crypto.createHmac("sha256", Buffer.from(key, "hex")).update(Buffer.from(nonce, "hex")).digest("hex");
}

/**
 * A reader of the API behind a door.
 * @param {Door} door
 * @param {{ bound?: number, nonce?: () => string }} [how]
 * @returns {Get}
 */
export function client(door, how = {}) {
  const bound = how.bound ?? BOUND_MS;
  const fresh = how.nonce ?? (() => crypto.randomBytes(16).toString("hex"));
  return (route, query = {}) =>
    new Promise((resolve, reject) => {
      const search = new URLSearchParams(query).toString();
      const nonce = fresh();
      const request = http.request(
        {
          host: "127.0.0.1",
          port: door.port,
          method: "GET",
          path: search === "" ? route : `${route}?${search}`,
          headers: { host: `127.0.0.1:${door.port}`, authorization: `Bearer ${door.token}`, "hive-nonce": nonce, accept: "application/json" },
        },
        (answer) => {
          /** @type {Buffer[]} */
          const parts = [];
          answer.on("data", (part) => parts.push(part));
          answer.on("error", (error) => reject(new NotAnswered(route, null, error.message)));
          answer.on("end", () => {
            const proof = answer.headers["hive-proof"];
            const want = proofOf(door.proof, nonce);
            if (typeof proof !== "string" || proof.length !== want.length || !crypto.timingSafeEqual(Buffer.from(proof), Buffer.from(want))) {
              reject(new NotAnswered(route, answer.statusCode ?? null, "the answer carries no proof of the daemon of this home"));
              return;
            }
            const text = Buffer.concat(parts).toString("utf8");
            if (answer.statusCode !== 200) {
              reject(new NotAnswered(route, answer.statusCode ?? null, `answered ${answer.statusCode} ${codeOf(text)}`));
              return;
            }
            try {
              resolve(JSON.parse(text));
            } catch {
              reject(new NotAnswered(route, 200, "the answer is no JSON"));
            }
          });
        },
      );
      request.setTimeout(bound, () => request.destroy(new Error(`no answer within ${bound / 1000} s`)));
      request.on("error", (error) => reject(new NotAnswered(route, null, error.message)));
      request.end();
    });
}

/** @param {unknown} value */
const isCount = (value) => Number.isSafeInteger(value) && /** @type {number} */ (value) >= 0;

/** @param {unknown} value @returns {value is Record<string, any>} */
const isObject = (value) => typeof value === "object" && value !== null && !Array.isArray(value);

/**
 * The tokens of the API, `TokenCounts`, as the recount sums them, or null where they do not read.
 * @param {unknown} counts
 * @returns {Tokens | null}
 */
export function tokensOf(counts) {
  if (!isObject(counts) || !isCount(counts.input) || !isCount(counts.output) || !isCount(counts.cache_read) || !Array.isArray(counts.cache_write)) return null;
  /** @type {Record<string, number>} */
  const cacheWrite = {};
  for (const write of counts.cache_write) {
    if (!isObject(write) || !isCount(write.lifetime) || !isCount(write.tokens)) return null;
    if (write.tokens > 0) cacheWrite[String(write.lifetime)] = (cacheWrite[String(write.lifetime)] ?? 0) + write.tokens;
  }
  return { input: counts.input, output: counts.output, cacheRead: counts.cache_read, cacheWrite };
}

/**
 * A request from an event, or null for an event that does not read as one.
 * @param {any} event
 * @returns {HiveRequest | null}
 */
export function requestOf(event) {
  if (!isObject(event) || event.kind !== COMPLETED || !isObject(event.data)) return null;
  const { harness_id: id, model, tokens: counts, billing } = event.data;
  const at = typeof event.at === "string" ? Date.parse(event.at) : Number.NaN;
  if (typeof id !== "string" || id === "" || typeof model !== "string" || !Number.isFinite(at) || typeof event.id !== "string") return null;
  const tokens = tokensOf(counts);
  if (tokens === null || !isObject(billing) || !Array.isArray(billing.conditions) || !Array.isArray(billing.uses)) return null;
  /** @type {Condition[]} */
  const conditions = [];
  for (const c of billing.conditions) {
    if (!isObject(c) || typeof c.name !== "string" || typeof c.setting !== "string") return null;
    conditions.push({ name: c.name, setting: c.setting });
  }
  /** @type {Record<string, number>} */
  const uses = {};
  for (const use of billing.uses) {
    if (!isObject(use) || typeof use.unit !== "string" || !isCount(use.count)) return null;
    uses[use.unit] = (uses[use.unit] ?? 0) + use.count;
  }
  return {
    event: event.id,
    id,
    source: typeof event.source === "string" ? event.source : "",
    agent: typeof event.agent === "string" ? event.agent : null,
    session: typeof event.session === "string" ? event.session : null,
    at,
    model,
    tokens,
    conditions: conditions.sort((a, b) => (a.name < b.name ? -1 : a.name > b.name ? 1 : 0)),
    uses,
    usesUnreported: billing.uses_unreported === true,
  };
}

/**
 * The requests of a list of items of the log, `EventItem` of the API, in their order, each id kept
 * at its last change.
 * @param {any[]} items
 * @param {Map<string, any>} kept the events by id, changed in place
 * @returns {number} the items that are no event that this build reads
 */
export function keep(items, kept) {
  let unread = 0;
  for (const item of items) {
    if (item?.state === "read" && isObject(item.event) && typeof item.event.id === "string") kept.set(item.event.id, item.event);
    else if (item?.state === "left" && typeof item.id === "string") kept.delete(item.id);
    else unread++;
  }
  return unread;
}

/** A run's id, as the API writes one. */
const UUID = /^[0-9a-f]{8}-[0-9a-f]{4}-[0-9a-f]{4}-[0-9a-f]{4}-[0-9a-f]{12}$/;

/**
 * Hive's side of one run, named by its id or by its name.
 * @param {Get} get
 * @param {string} run
 * @returns {Promise<Side>}
 */
export async function sideOf(get, run) {
  let id = run;
  if (!UUID.test(run)) {
    const page = await get("/v1/runs", { name: run });
    const items = Array.isArray(page?.items) ? page.items : [];
    if (items.length !== 1) throw new NotAnswered("/v1/runs", 200, `${items.length} runs hold the name that was given`);
    id = items[0].run.id;
  }
  const tree = (await get(`/v1/runs/${encodeURIComponent(id)}/tree`)).item;
  const cost = await get("/v1/cost", { run: id, by: "agent,model" });
  const installation = await get("/v1/installation");
  /** @type {Map<string, any>} */
  const kept = new Map();
  let unread = 0;
  /** @type {string | null} */
  let after = null;
  for (;;) {
    /** @type {Record<string, string>} */
    const query = { run: id, kind: COMPLETED, limit: String(PAGE) };
    if (after !== null) query.after = after;
    const page = await get("/v1/events", query);
    if (!Array.isArray(page?.items)) throw new NotAnswered("/v1/events", 200, "the page holds no items");
    unread += keep(page.items, kept);
    if (typeof page?.next !== "string" || page.next === after) break;
    after = page.next;
  }
  /** @type {HiveRequest[]} */
  const requests = [];
  for (const event of kept.values()) {
    const request = requestOf(event);
    if (request === null) unread++;
    else requests.push(request);
  }
  return {
    run: tree.run.run,
    agents: tree.agents,
    sessions: tree.sessions,
    cost,
    requests,
    unread,
    build: typeof installation?.build === "string" ? installation.build : "",
    projectPath: typeof tree.run.project_path === "string" ? tree.run.project_path : null,
    node: typeof installation?.node === "string" ? installation.node : null,
    person: typeof installation?.person === "string" ? installation.person : null,
  };
}

/**
 * The user's name and the computer's name, for the gate.
 * @returns {{ user: string, computer: string }}
 */
export function whoAmI() {
  return { user: os.userInfo().username, computer: os.hostname() };
}
