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
//   - `GET /v1/installation` for the version of the build that answers;
//   - for `measure`: `GET /v1/projects` for the projects that the caller names,
//     `GET /v1/runs?project=&empty=false` for their runs, the tree of each, and
//     `GET /v1/cost?run=&by=agent,tier,model` for what each agent used, one request after the other
//     with a pause before each; `GET /v1/events?kind=workspace.recorded` for the folders of the
//     workspaces; `GET /v1/events?run=&kind=model_request.completed` for the times of the requests
//     of each agent; `GET /v1/events?run=&kind=agent.started` for the harness's ids of the workers,
//     only where the caller gives matches; and `GET /v1/titles?session=` only where the caller asks for
//     titles, which the daemon refuses to a process of a session.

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

/** The runs of one page. */
const RUNS = 100;

/** The most sessions that one request for titles may name. */
const TITLES = 100;

/** The kind of the record of a workspace, and that of the start of an agent. */
const RECORDED = "workspace.recorded";
const STARTED = "agent.started";

/**
 * Every item of the log that a narrowing keeps, each id at its last change.
 * @param {Get} get
 * @param {Record<string, string>} narrowing
 * @returns {Promise<{ events: any[], unread: number }>} and how many items did not read
 */
async function eventsOf(get, narrowing) {
  /** @type {Map<string, any>} */
  const kept = new Map();
  let unread = 0;
  /** @type {string | null} */
  let after = null;
  for (;;) {
    /** @type {any} */
    const page = await get("/v1/events", { ...narrowing, limit: String(PAGE), ...(after === null ? {} : { after }) });
    if (!Array.isArray(page?.items)) throw new NotAnswered("/v1/events", 200, "the page holds no items");
    unread += keep(page.items, kept);
    if (typeof page.next !== "string") return { events: [...kept.values()], unread };
    // What stands behind a cursor that comes again would be missing unsaid.
    if (page.next === after) throw new NotAnswered("/v1/events", 200, "the page repeats its cursor");
    after = page.next;
  }
}

/** The last name of a folder, spelled by the rules of any system. */
const lastName = (/** @type {string} */ folder) => folder.split(/[\\/]/).filter((name) => name !== "").at(-1) ?? "";

/** A folder as two spellings of it are compared: the repository by its folder and not by its `.git`. */
const placeOf = (/** @type {string} */ folder) => folder.replaceAll("\\", "/").replace(/\/+$/, "").replace(/\/\.git$/, "").toLowerCase();

/** @param {unknown} value @returns {string | null} */
const textOf = (value) => (typeof value === "string" ? value : null);

/** A count of the API, or a refusal of the answer. */
const countOf = (/** @type {unknown} */ value, /** @type {string} */ route) => {
  if (!isCount(value)) throw new NotAnswered(route, 200, "a count that is no whole number");
  return /** @type {number} */ (value);
};

/**
 * The runs of the named projects with their agents, for `measure`. It reads alone, one request after
 * the other, with `pause` before each but the first, so that the hooks of the sessions that work
 * beside it are answered in between.
 * @param {Get} asked
 * @param {{ projects: string[], repository?: string | null, from?: string | null, titles?: boolean, ids?: boolean, pause?: () => Promise<void> }} how
 *   the projects by path or id, the folder of the repository in which a session of a run that is
 *   read has to have been, the first day on which a run that is read started, whether titles are
 *   asked for, and whether the harness's ids of the workers are
 * @returns {Promise<import("./measure.mjs").Missed & { runs: import("./measure.mjs").History[] }>}
 */
export async function historyOf(asked, how) {
  let first = true;
  let unread = 0;
  const events = async (/** @type {Record<string, string>} */ narrowing) => {
    const page = await eventsOf(get, narrowing);
    unread += page.unread;
    return page.events;
  };
  /** @type {Get} */
  const get = async (route, query) => {
    if (!first) await how.pause?.();
    first = false;
    return asked(route, query);
  };
  const projects = (await get("/v1/projects"))?.items;
  if (!Array.isArray(projects)) throw new NotAnswered("/v1/projects", 200, "the page holds no items");
  const chosen = how.projects.map((name) => projects.find((view) => view?.path === name || view?.project?.id === name)?.project?.id);
  if (chosen.some((id) => typeof id !== "string")) throw new NotAnswered("/v1/projects", 200, "no project has a name that was given");
  /** @type {Map<string, any>} */
  const views = new Map();
  /** @type {string | null} */
  let next = null;
  /** @type {string | null} */
  let before;
  do {
    if (next !== null && next === before) throw new NotAnswered("/v1/runs", 200, "the page repeats its cursor");
    before = next;
    /** @type {any} */
    const page = await get("/v1/runs", { project: [...new Set(chosen)].join(","), empty: "false", limit: String(RUNS), ...(next === null ? {} : { next }) });
    if (!Array.isArray(page?.items)) throw new NotAnswered("/v1/runs", 200, "the page holds no items");
    for (const view of page.items) views.set(view.run.id, view);
    next = textOf(page.next);
    // The runs come newest first, so the first that is too old ends the list.
  } while (next !== null && !(how.from && [...views.values()].at(-1)?.run.started_at < how.from));
  const runs = [...views.values()].filter((view) => !how.from || view.run.started_at >= how.from);
  /** @type {Map<string, string>} */
  const folders = new Map();
  /** The workspaces of the repository, and those of another. */
  const inside = new Set();
  const outside = new Set();
  for (const event of await events({ kind: RECORDED })) {
    const folder = textOf(event.data?.checkout) ?? textOf(event.data?.folder);
    if (typeof event.data?.workspace === "string" && folder !== null) folders.set(event.data.workspace, lastName(folder));
    if (how.repository && typeof event.data?.repository === "string") (placeOf(event.data.repository) === placeOf(how.repository) ? inside : outside).add(event.data.workspace);
  }
  /** @type {import("./measure.mjs").History[]} */
  const history = [];
  let elsewhere = 0;
  for (const view of runs) {
    const id = view.run.id;
    const route = `/v1/runs/${encodeURIComponent(id)}/tree`;
    const tree = (await get(route))?.item;
    if (!Array.isArray(tree?.agents) || !Array.isArray(tree?.sessions)) throw new NotAnswered(route, 200, "the tree holds no agents");
    const spaces = tree.sessions.map((/** @type {any} */ one) => one?.session?.placement?.workspace);
    const placed = !how.repository || spaces.some((/** @type {unknown} */ one) => inside.has(one));
    // A folder that was gone when Hive recorded it has no repository there, which is not another one.
    if (!placed && spaces.length > 0 && spaces.every((/** @type {unknown} */ one) => outside.has(one))) {
      elsewhere += 1;
      continue;
    }
    const cost = await get("/v1/cost", { run: id, by: "agent,tier,model" });
    if (!Array.isArray(cost?.rows)) throw new NotAnswered("/v1/cost", 200, "the table holds no rows");
    /** @type {Map<string, import("./measure.mjs").Used[]>} */
    const used = new Map();
    for (const row of cost.rows) {
      const key = Object.assign({}, ...(Array.isArray(row?.key) ? row.key : []));
      if (typeof key.agent !== "string") continue;
      const list = used.get(key.agent) ?? [];
      list.push({ tier: textOf(key.tier), model: textOf(key.model), micros: BigInt(countOf(row.amounts?.cost?.money, "/v1/cost")), unpriced: countOf(row.amounts?.cost?.unpriced, "/v1/cost"), requests: countOf(row.amounts?.requests, "/v1/cost") });
      used.set(key.agent, list);
    }
    // A worker of which Hive holds no start is no agent of the tree, and its requests count there
    // under the agent of their session. Its times are kept apart, since it worked beside that agent.
    const agents = new Set(tree.agents.map((/** @type {any} */ one) => one.agent.id));
    const ofSession = new Map(tree.sessions.map((/** @type {any} */ one) => [one?.session?.id, one?.session?.agent]));
    /** @type {Map<string, Map<string, number[]>>} */
    const times = new Map();
    for (const event of await events({ run: id, kind: COMPLETED })) {
      const when = typeof event.at === "string" ? Date.parse(event.at) : Number.NaN;
      if (typeof event.agent !== "string" || !Number.isFinite(when)) continue;
      const under = agents.has(event.agent) ? event.agent : ofSession.get(event.session);
      if (under === undefined) continue;
      const lists = times.get(under) ?? new Map();
      times.set(under, lists);
      const list = lists.get(event.agent) ?? [];
      list.push(when);
      lists.set(event.agent, list);
    }
    /** @type {Map<string, string[]>} */
    const ids = new Map();
    if (how.ids) {
      for (const event of await events({ run: id, kind: STARTED })) {
        const worker = textOf(event.data?.worker?.harness_id);
        if (typeof event.agent === "string" && worker !== null) ids.set(event.agent, [...(ids.get(event.agent) ?? []), worker]);
      }
    }
    /** @type {Map<string, string>} */
    const titles = new Map();
    if (how.titles) {
      const sessions = tree.sessions.map((/** @type {any} */ one) => one?.session?.id).filter((/** @type {unknown} */ one) => typeof one === "string");
      for (let at = 0; at < sessions.length; at += TITLES) {
        const page = await get("/v1/titles", { session: sessions.slice(at, at + TITLES).join(",") });
        for (const item of Array.isArray(page?.items) ? page.items : []) if (typeof item?.session === "string" && typeof item.title === "string") titles.set(item.session, item.title);
      }
    }
    history.push({
      name: textOf(view.run.name) ?? "",
      unplaced: !placed,
      ticket: textOf(view.run.ticket)?.replace(/^#/, "") ?? null,
      workers: tree.agents.map((/** @type {any} */ one) => {
        const its = tree.sessions.map((/** @type {any} */ s) => s?.session).filter((/** @type {any} */ s) => s?.agent === one.agent.id);
        return {
          id: one.agent.id,
          parent: textOf(one.agent.parent),
          name: textOf(one.agent.name) ?? "",
          role: textOf(one.agent.role?.role) ?? textOf(one.agent.role?.name),
          started: textOf(one.started_at),
          going: !one.agent.end,
          model: countOf(one.time?.model ?? 0, route),
          tools: countOf(one.time?.tools ?? 0, route),
          times: (times.get(one.agent.id)?.get(one.agent.id) ?? []).sort((a, b) => a - b),
          strays: [...(times.get(one.agent.id) ?? [])].filter(([id]) => id !== one.agent.id).map(([, list]) => list.sort((a, b) => a - b)),
          micros: BigInt(countOf(one.cost?.money, route)),
          unpriced: countOf(one.cost?.unpriced, route),
          requests: countOf(one.requests, route),
          ids: [...(ids.get(one.agent.id) ?? []), ...its.map((/** @type {any} */ s) => textOf(s.harness_id)).filter((/** @type {string | null} */ s) => s !== null)],
          folders: its.map((/** @type {any} */ s) => folders.get(s.placement?.workspace)).filter((/** @type {unknown} */ s) => s !== undefined),
          titles: its.map((/** @type {any} */ s) => titles.get(s.id)).filter((/** @type {unknown} */ s) => s !== undefined),
          used: used.get(one.agent.id) ?? [],
        };
      }),
    });
  }
  return { runs: history, unread, older: runs.length < views.size, elsewhere };
}

/**
 * The user's name and the computer's name, for the gate.
 * @returns {{ user: string, computer: string }}
 */
export function whoAmI() {
  return { user: os.userInfo().username, computer: os.hostname() };
}
