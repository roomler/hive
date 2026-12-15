// Hive's side of the comparison, read through its API on loopback, as any client of the API reads
// it. This module is the one module of the recount that talks to Hive, and it reads only.
//
// - The door is the file `api.json` in the home: `HIVE_HOME`, or `.hive` in the user's home folder.
//   It is taken only where it is a plain file and no link. On the systems with file modes it is the
//   user's own and nobody else may write it. On Windows the home lies inside the user's profile.
//   Otherwise the comparison says that there is no daemon of the user's own, and ends.
// - Every request goes to `127.0.0.1` at the port of the file, with the token as Bearer, and with a
//   bound of 30 s on its answer. No other host is ever asked.
// - The routes, all frozen in `crates/hive-api/openapi.json`:
//   - `GET /v1/runs?name=` and `GET /v1/runs/{run}` to name the run;
//   - `GET /v1/runs/{run}/tree` for its agents and its sessions;
//   - `GET /v1/cost?run=&by=agent,model` for Hive's totals, as the cockpit shows them;
//   - `GET /v1/events?run=&kind=model_request.completed`, page by page, for each request that Hive
//     holds, with its source, its agent, its model, its tokens and its billing.

/** @typedef {import("./prices.mjs").Tokens} Tokens */
/** @typedef {import("./prices.mjs").Condition} Condition */

/** The bound on one answer of the API, in milliseconds. */
export const BOUND_MS = 30_000;

/** The most events of one page. */
export const PAGE = 500;

/** @typedef {{ port: number, token: string }} Door */

/**
 * A request as Hive holds it, from one event `model_request.completed`.
 * @typedef {object} HiveRequest
 * @property {string} id the harness's id of the request, `data.harness_id`
 * @property {string} source the source of the event: `transcript_import`, `telemetry` and the rest
 * @property {string | null} agent
 * @property {string | null} session
 * @property {number} at
 * @property {string} model
 * @property {Tokens} tokens
 * @property {Condition[]} conditions
 * @property {Record<string, number>} uses
 */

/**
 * @typedef {object} Side
 * @property {any} run the run's view
 * @property {any} tree the run's tree: agents and sessions
 * @property {any} cost the cost table by agent and model
 * @property {HiveRequest[]} requests
 * @property {number} unread events of the kind that did not read as a request
 */

/**
 * The home of Hive on this node.
 * @param {Record<string, string | undefined>} env
 * @param {string} userHome
 * @returns {string}
 */
export function homeOf(env, userHome) {
  void env;
  void userHome;
  throw new Error("to do: homeOf");
}

/**
 * The door of the daemon of this user's home, or null where there is none of the user's own.
 * @param {string} home
 * @returns {Door | null}
 */
export function doorOf(home) {
  void home;
  throw new Error("to do: doorOf");
}

/**
 * A reader of the API behind a door.
 * @param {Door} door
 * @returns {(path: string, query?: Record<string, string>) => Promise<any>}
 */
export function client(door) {
  void door;
  throw new Error("to do: client");
}

/**
 * A request from an event, or null for an event that does not read as one.
 * @param {any} event
 * @returns {HiveRequest | null}
 */
export function requestOf(event) {
  void event;
  throw new Error("to do: requestOf");
}

/**
 * Hive's side of one run, named by its id or its newest name.
 * @param {(path: string, query?: Record<string, string>) => Promise<any>} get
 * @param {string} run
 * @returns {Promise<Side>}
 */
export async function sideOf(get, run) {
  void get;
  void run;
  throw new Error("to do: sideOf");
}
