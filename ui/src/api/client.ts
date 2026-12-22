// The client of the API: the one place where the page asks the daemon anything.
//
// Every request goes to the origin of the page, with the credential of the page in
// `Authorization: Bearer`, and nothing else names who asks: no cookie, no token in an address. A
// list parameter is one parameter, its values separated by commas, each once, and the parameters
// stand in the order that the caller gives. An answer that is no success is a `Refused` with the
// `Problem` of its body. A request that does not reach the daemon, or whose answer does not read,
// is `Unreached`. The client keeps nothing between requests, and reads the clock for the id of a
// command alone.
//
// Every action of the page is a command of the API (`command`), sent for one press of the person
// ([`./press.ts`]): a `POST` with the header `Hive-Command`, an id that the client makes once for
// the command ([`./command.ts`]). Where the connection broke before the whole of an answer came, the
// daemon may have taken the command, so the client sends it once more under the same id: the daemon
// keeps the answer of each id, and the command is done once. It does so only while the page waits for
// the command: one that the page gave up (`Press.giveUp`) is sent no second time, since the person may
// have asked for something else by then.
//
// Every request names no cookie (`credentials: "omit"`), takes no answer from a cache
// (`cache: "no-store"`), follows no redirect (`redirect: "error"`) and names no page that it came
// from (`referrerPolicy: "no-referrer"`). Where the daemon refuses the credential of the page,
// `token_refused` or `token_missing`, the client tells the holder, which forgets it and closes the
// door ([`../shell/door/credential.ts`]).

import { browserId, COMMAND } from "./command.ts";
import type { Accepted, Credential, Operations, Problem } from "./generated.ts";
import type { Press } from "./press.ts";
import { type Asked, type Command, type Read, ROUTES, type Streamed } from "./routes.ts";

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

/** The body of a command of route `K`: one argument, or none where the route takes no body. */
export type BodyOf<K extends Command> = [Operations[K]["body"]] extends [never] ? [] : [body: Operations[K]["body"]];

/** An answer that is no success: its status and, where its body reads, its problem. */
export class Refused extends Error {
  readonly status: number;
  readonly problem: Problem | null;
  /** Whether it is the answer to a command that was sent before and got no answer then. The daemon
   * may have taken the first one, so the refusal does not say that nothing was done. */
  readonly again: boolean;

  constructor(status: number, problem: Problem | null, again = false) {
    super(problem?.message ?? `the daemon answered ${status}`);
    this.status = status;
    this.problem = problem;
    this.again = again;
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
  readonly #newId: () => string;

  /** `newId` makes the id of a command: a test gives ids of its own. */
  constructor(send: Send, holder: Holder, newId: () => string = browserId) {
    this.#send = send;
    this.#holder = holder;
    this.#newId = newId;
  }

  /** Asks a route with `GET` and gives its body, or throws `Refused` or `Unreached`. */
  async get<K extends Read>(id: K, ask: Ask<K> = {}, signal?: AbortSignal): Promise<Operations[K]["answer"]> {
    const route = ROUTES[id];
    const answer = await this.#ask(route.path, ask, { method: "GET", signal }, true);
    return (await body(answer)) as Operations[K]["answer"];
  }

  /** Sends a command for `press`, a press of the person of this turn that sent none before ([`./press.ts`]), and
   * gives what the daemon took, or throws `Refused`, as for
   * `409 command_conflict` and `422 command_refused`, or `Unreached`, where neither of two sends
   * under one id brought an answer: the daemon may have taken the command all the same, as it may
   * where the second one was `Refused` (`again`). A command that the page gave up before its first send
   * broke is `Unreached` after that one alone. */
  async command<K extends Command>(press: Press, id: K, values: Operations[K]["values"], ...[sent]: BodyOf<K>): Promise<Accepted> {
    press.use();
    const headers: Record<string, string> = { [COMMAND]: this.#newId() };
    const init: RequestInit = { method: "POST", headers };
    if (sent !== undefined) {
      headers["Content-Type"] = "application/json";
      init.body = JSON.stringify(sent);
    }
    const once = async (): Promise<Accepted> => {
      const answer = await this.#ask(ROUTES[id].path, { values }, init, true);
      return (await body(answer)) as Accepted;
    };
    try {
      return await once();
    } catch (error) {
      if (!(error instanceof Unreached) || press.givenUp) throw error;
      return once().catch((second: unknown) => {
        throw second instanceof Refused ? new Refused(second.status, second.problem, true) : second;
      });
    }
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
    return this.stream("events.live", { query }, lastId, signal);
  }

  /** Opens the stream of a route, which goes on after `lastId` where a reconnect names one. */
  async stream<K extends Streamed>(id: K, ask: Ask<K>, lastId: string | null, signal: AbortSignal): Promise<Response> {
    const headers: Record<string, string> = lastId === null ? {} : { "Last-Event-ID": lastId };
    return this.#ask(ROUTES[id].path, ask, { method: "GET", headers, signal }, true);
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
