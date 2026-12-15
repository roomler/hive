// The client of the API: the one place where the page asks the daemon anything.
//
// Every request goes to the origin of the page, with the credential of the page in
// `Authorization: Bearer`, and nothing else names who asks: no cookie, no token in an address. A
// list parameter is one parameter, its values separated by commas, each once, and the parameters
// stand in the order that the caller gives. An answer that is no success is a `Refused` with the
// `Problem` of its body. A request that does not reach the daemon, or whose answer does not read,
// is `Unreached`. The client keeps nothing between requests, and reads no clock.
//
// Every request names no cookie (`credentials: "omit"`), takes no answer from a cache
// (`cache: "no-store"`), follows no redirect (`redirect: "error"`) and names no page that it came
// from (`referrerPolicy: "no-referrer"`). Where the daemon refuses the credential of the page,
// `token_refused` or `token_missing`, the client tells the holder, which forgets it and closes the
// door ([`../shell/door/credential.ts`]).

import type { Credential, Operations, Problem } from "./generated.ts";
import { type Asked, type Read, ROUTES } from "./routes.ts";

/** What sends a request: `window.fetch` in the page, a fake in a test. */
export type Send = (target: string, init: RequestInit) => Promise<Response>;

/** The credential of the page, as the door keeps it ([`../shell/door/credential.ts`]). */
export interface Holder {
  /** The credential, or `null` where the page has none. */
  token(): string | null;
  /** The daemon refused `token`, which a request carried: it has ended. */
  refused?(token: string): void;
}

/** What a request of route `K` names: its path values and its query. */
export interface Ask<K extends Asked> {
  values?: Operations[K]["values"];
  query?: Operations[K]["query"];
}

/** An answer that is no success: its status and, where its body reads, its problem. */
export class Refused extends Error {
  readonly status: number;
  readonly problem: Problem | null;

  constructor(status: number, problem: Problem | null) {
    super(problem?.message ?? `the daemon answered ${status}`);
    this.status = status;
    this.problem = problem;
  }

  /** Whether the credential of the page has ended: it is refused or missing, and the page opens
   * again with a new code. */
  get ended(): boolean {
    return this.problem?.error === "token_refused" || this.problem?.error === "token_missing";
  }
}

/** A request that did not reach the daemon, or whose answer did not come whole. */
export class Unreached extends Error {}

/** The target of a request: the path with its values, and the query in the order given. */
export function target(path: string, values: Record<string, string> = {}, query: Record<string, unknown> = {}): string {
  const filled = path.replace(/\{([a-z_]+)\}/g, (_, name: string) => {
    const value = values[name];
    if (value === undefined) throw new Error(`the path ${path} needs ${name}`);
    return encodeURIComponent(value);
  });
  const pairs: string[] = [];
  for (const [name, value] of Object.entries(query)) {
    if (value === undefined || value === null) continue;
    const text = Array.isArray(value) ? [...new Set(value.map(String))].join(",") : String(value);
    pairs.push(`${encodeURIComponent(name)}=${encodeURIComponent(text).replace(/%2C/g, ",")}`);
  }
  return pairs.length === 0 ? filled : `${filled}?${pairs.join("&")}`;
}

/** The client of the API. */
export class Api {
  readonly #send: Send;
  readonly #holder: Holder;

  constructor(send: Send, holder: Holder) {
    this.#send = send;
    this.#holder = holder;
  }

  /** Asks a route with `GET` and gives its body, or throws `Refused` or `Unreached`. */
  async get<K extends Read>(id: K, ask: Ask<K> = {}, signal?: AbortSignal): Promise<Operations[K]["answer"]> {
    const route = ROUTES[id];
    const answer = await this.#ask(route.path, ask, { method: "GET", signal }, true);
    return (await body(answer)) as Operations[K]["answer"];
  }

  /** Hands in a one-time code at `POST /v1/open`, with no credential, and gives the credential. */
  async open(code: string): Promise<string> {
    const answer = await this.#ask(ROUTES["open.redeem"].path, {}, {
      method: "POST",
      headers: { "Content-Type": "application/json" },
      body: JSON.stringify({ code }),
    }, false);
    return ((await body(answer)) as Credential).token;
  }

  /** Opens the live stream after `after`, or after `lastId` where a reconnect names one, narrowed as
   * `query` says. The body is read by [`./stream.ts`]. */
  async live(query: Operations["events.live"]["query"], lastId: string | null, signal: AbortSignal): Promise<Response> {
    const headers: Record<string, string> = lastId === null ? {} : { "Last-Event-ID": lastId };
    return this.#ask(ROUTES["events.live"].path, { query }, { method: "GET", headers, signal }, true);
  }

  async #ask(path: string, ask: { values?: object; query?: object }, init: RequestInit, credential: boolean): Promise<Response> {
    const headers = new Headers(init.headers);
    const token = credential ? this.#holder.token() : null;
    if (token !== null) headers.set("Authorization", `Bearer ${token}`);
    let answer: Response;
    try {
      answer = await this.#send(
        target(path, ask.values as Record<string, string> | undefined, ask.query as Record<string, unknown> | undefined),
        { ...init, headers, credentials: "omit", cache: "no-store", redirect: "error", referrerPolicy: "no-referrer" },
      );
    } catch (cause) {
      throw new Unreached("the daemon did not answer", { cause });
    }
    if (!answer.ok) {
      let problem: Problem | null = null;
      try {
        problem = (await answer.json()) as Problem;
      } catch {
        // A body that does not read leaves the status alone.
      }
      const refused = new Refused(answer.status, problem);
      if (refused.ended && token !== null) this.#holder.refused?.(token);
      throw refused;
    }
    return answer;
  }
}

/** The JSON of a body, or `Unreached` where it does not come whole or does not read. */
async function body(answer: Response): Promise<unknown> {
  try {
    return await answer.json();
  } catch (cause) {
    throw new Unreached("the answer of the daemon did not read", { cause });
  }
}
