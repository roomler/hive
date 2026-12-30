// The servers of a browser flow: the page and the API behind it.
//
// - **The mock** (until the join with B14, and after it for the flows that step through a log):
//   `hive-mock-api --log <golden log> --home <temporary home> --hold --origin <preview>`, which
//   cargo builds, and the preview of Vite on `ui/dist`, in the process of the flows, whose proxy
//   sends `/v1` to the mock with the mock's `Host`. The flow releases the log to each checkpoint
//   with `release <n>`. Both listen on the loopback, on ports that the system gives: the preview's
//   is taken from the system first, since the mock admits the origin of the preview as one of
//   development. A listener holds that port while the mock starts, so that the system gives the
//   mock another, and lets it go right before the preview binds it. Where another listener takes
//   it in that moment, the flow stops what it started and begins again on a new port, at most
//   `TRIES` times.
// - **The daemon** (from the join with B14): the test `web` of the crate `hive`
//   (`crates/hive/tests/web/`) starts the daemon in its own process on a temporary home, with the
//   events of a golden log up to a checkpoint and a clock at the time of that checkpoint, serving
//   the page from the build embedded in the binary. It runs the flows with `HIVE_SERVER=daemon`
//   and names its origin and its home in `HIVE_ORIGIN` and `HIVE_HOME`.
//
// A flow makes the code of an opening as `hive open` does, with `POST /v1/codes` and the token of
// the `api.json` of the temporary home, which is the server's of the test and no person's. It
// never reads the home of the person.
//
// What a flow starts it stops, in a `finally`: the preview closes, the mock is told `stop` and is
// ended where it does not end within the bound, and the home is removed. Where the process of the
// flows ends before that, by an error or a signal, the mock is ended as the process ends. Each call
// that a flow waits for is a step of it, and the mock of a flow that stands is ended (`./bound.ts`).

import { type ChildProcess, spawn } from "node:child_process";
import { existsSync, mkdtempSync, readFileSync, rmSync } from "node:fs";
import { createServer } from "node:net";
import { tmpdir } from "node:os";
import { join } from "node:path";
import { createInterface } from "node:readline";
import { fileURLToPath } from "node:url";

import { mockProgram } from "../record.ts";
import { bound, stepsOf } from "./bound.ts";
import { BOUND_MS } from "./driver.ts";

/** The folder `ui/`. */
const UI = fileURLToPath(new URL("../../..", import.meta.url));

/** The golden logs of the test kit. */
const LOGS = join(UI, "..", "crates", "hive-testkit", "logs");

/** A server that a flow runs against. */
export interface Server {
  /** The origin of the page: the preview, or the daemon. */
  origin: string;
  /** The temporary home, with its `api.json`. */
  home: string;
  /** Releases the log up to `after` events, where the server is the mock. The daemon of a flow
   * holds one checkpoint, and has no `release`. */
  release?(after: number): Promise<void>;
  /** Gives the mock a line of its standard input, as `append 3` for the conversations that it serves,
   * and waits until it says that it did so. */
  tell?(line: string): Promise<void>;
  /** A one-time code, made with the token of the home. */
  code(): Promise<string>;
  /** Asks the API at `target` with the token of the home, for the oracle of a flow. */
  ask(target: string): Promise<unknown>;
  stop(): Promise<void>;
}

/** Which server the flows run against: `HIVE_SERVER`, `mock` where it is not set. */
export function chosen(): "mock" | "daemon" {
  return process.env.HIVE_SERVER === "daemon" ? "daemon" : "mock";
}

/** The programs of the mock that run, which the end of the process ends. */
const running = new Set<ChildProcess>();

function endAll(): void {
  for (const child of running) child.kill();
}
process.once("exit", endAll);
for (const signal of ["SIGINT", "SIGTERM", "SIGHUP"] as const) {
  process.once(signal, () => {
    endAll();
    process.exit(130);
  });
}

/** A port of the loopback that the system gave, which a listener holds until `letGo`. */
interface Held {
  port: number;
  /** Closes the listener, once however often it is called. */
  letGo(): Promise<void>;
}

/** Takes a port of the loopback from the system and holds it, so that the system gives it to no
 * other listener until it is let go. */
async function hold(): Promise<Held> {
  const listener = createServer();
  await new Promise<void>((done, fail) => {
    listener.once("error", fail);
    listener.listen(0, "127.0.0.1", done);
  });
  let closed: Promise<void> | null = null;
  const letGo = (): Promise<void> => (closed ??= new Promise<void>((done) => listener.close(() => done())));
  const address = listener.address();
  if (address === null || typeof address === "string") {
    await letGo();
    throw new Error("the system gave no port");
  }
  return { port: address.port, letGo };
}

/** How many ports `mock` chooses before it gives up, where another listener takes each in the
 * moment between its letting go and the bind of the preview. */
export const TRIES = 3;

/** Whether `error` says that `port` was in use when the preview bound it: the sentence of Vite with
 * `strictPort`, or the code of the system. */
function taken(error: unknown, port: number): boolean {
  return error instanceof Error && (error.message === `Port ${port} is already in use` || (error as NodeJS.ErrnoException).code === "EADDRINUSE");
}

/** The sentence with which `mock` gives up, where `port` was the last that it chose. */
export function takenEveryTime(port: number): string {
  return `the preview found port ${port} in use, the last of the ${TRIES} ports that it chose, each taken by another listener before the preview bound it`;
}

/** The program of the mock, by the rule of the recorder (`mockProgram` of `../record.ts`). The recipe
 * `ui-ends` builds it from `ui/`, where the flows run, so a target folder named from there is the
 * same. */
function mockOrFail(): string {
  const program = mockProgram();
  if (!existsSync(program)) throw new Error(`no mock at ${program}: build it with cargo build -p hive-testkit --bin hive-mock-api`);
  return program;
}

/** The parts of `mock` that a test of the kit stands in for, where no mock is built and no browser
 * runs. */
export interface Parts {
  /** The program of the mock and the arguments before those that `mock` adds. */
  command(): string[];
  /** Serves the build of the page on `port` of the loopback, with `/v1` sent to `api`, and fails
   * as the preview of Vite does with `strictPort` where the port is in use. It calls `letGo`, which
   * lets the port go, right before it binds the port. */
  preview(port: number, api: string, letGo: () => Promise<void>): Promise<{ close(): Promise<void> }>;
}

/** The mock that cargo built, and the preview of Vite on `ui/dist`. The preview lets the port go
 * in its plugin hook `configurePreviewServer`, which Vite awaits after it has loaded the config and
 * made its server, right before it binds. */
const built: Parts = {
  command: () => [mockOrFail()],
  async preview(port, api, letGo) {
    if (!existsSync(join(UI, "dist", "index.html"))) throw new Error("no build of the page in ui/dist: run the build first");
    const { preview } = await import("vite");
    const server = await preview({
      root: UI,
      configFile: join(UI, "vite.config.ts"),
      logLevel: "silent",
      plugins: [{ name: "hive-let-go", enforce: "post", configurePreviewServer: () => letGo() }],
      preview: { host: "127.0.0.1", port, strictPort: true, open: false, proxy: { "/v1": { target: api, changeOrigin: true } } },
    });
    return { close: () => server.close() };
  },
};

/** The mock on a golden log of the kit, `crates/hive-testkit/logs/<log>`, with nothing released,
 * and the preview of the build before it. Where another listener takes the port of the preview
 * before the preview binds it, what was started is stopped and the mock begins again on a new
 * port, at most `TRIES` times. `more` are arguments of the mock beside those that every flow gives, as
 * `--transcripts 200`. */
export function mock(log: string, parts: Parts = built, more: readonly string[] = []): Promise<Server> {
  return bound.step(`mock(${JSON.stringify(log)})`, start(log, parts, more));
}

async function start(log: string, parts: Parts, more: readonly string[]): Promise<Server> {
  let port = 0;
  for (let attempt = 0; attempt < TRIES; attempt += 1) {
    const held = await hold();
    port = held.port;
    try {
      return await begin(log, parts, held, more);
    } catch (error) {
      await held.letGo();
      if (!taken(error, port)) throw error;
    }
  }
  throw new Error(takenEveryTime(port));
}

/** The mock and the preview on the port that `held` holds, which is let go right before the
 * preview binds it. Where this fails, what it started is stopped and the port let go. */
async function begin(log: string, parts: Parts, held: Held, more: readonly string[]): Promise<Server> {
  const { port } = held;
  const origin = `http://127.0.0.1:${port}`;
  const [program, ...before] = parts.command();
  if (program === undefined) throw new Error("the mock has no program");
  const home = mkdtempSync(join(tmpdir(), "hive-ends-home-"));
  const child = spawn(program, [...before, "--log", join(LOGS, log), "--home", home, "--hold", "--origin", origin, ...more], {
    stdio: ["pipe", "pipe", "inherit"],
  });
  running.add(child);
  const forget = bound.started(`the mock of ${JSON.stringify(log)}`, () => void child.kill("SIGKILL"));
  // A mock that ends before `stop` reaches it has closed its input, and the write of `stop` fails
  // with EPIPE. `stop` waits for the end of the mock, so the failure of that write is passed over,
  // where without a listener it would end the process of every flow.
  child.stdin?.on("error", () => undefined);
  const exited = new Promise<void>((done) => child.once("exit", () => done()));
  const lines = child.stdout === null ? null : createInterface({ input: child.stdout })[Symbol.asyncIterator]();
  const line = async (): Promise<string> => {
    if (lines === null) throw new Error("the mock has no output");
    const next = await lines.next();
    if (next.done === true) throw new Error("the mock ended its output");
    return next.value;
  };

  let close: (() => Promise<void>) | null = null;
  const stop = async (): Promise<void> => {
    try {
      await held.letGo();
      await close?.();
    } finally {
      if (child.exitCode === null && child.signalCode === null) {
        child.stdin?.end("stop\n");
        let bound: NodeJS.Timeout | undefined;
        await Promise.race([exited, new Promise<void>((done) => (bound = setTimeout(done, BOUND_MS)))]);
        clearTimeout(bound);
        if (child.exitCode === null && child.signalCode === null) {
          child.kill();
          await exited;
        }
      }
      running.delete(child);
      forget();
      rmSync(home, { recursive: true, force: true, maxRetries: 20 });
    }
  };

  try {
    const listening = /^listening on (http:\/\/127\.0\.0\.1:\d+)$/.exec(await line());
    if (listening === null) throw new Error("the mock did not say where it listens");
    const api = listening[1]!;
    await line();
    const token = (JSON.parse(readFileSync(join(home, "api.json"), "utf8")) as { token: string }).token;
    const server = await parts.preview(port, api, held.letGo);
    close = () => server.close();

    const ask = async (target: string, method = "GET", body?: unknown): Promise<unknown> => {
      const answer = await fetch(`${api}${target}`, {
        method,
        headers: { Authorization: `Bearer ${token}`, ...(body === undefined ? {} : { "Content-Type": "application/json" }) },
        ...(body === undefined ? {} : { body: JSON.stringify(body) }),
      });
      const text = await answer.text();
      if (!answer.ok) throw new Error(`the mock answered ${answer.status} to ${method} ${target}: ${text}`);
      return JSON.parse(text) as unknown;
    };
    /** Writes a line to the mock, and fails where it does not say `done`. */
    const tell = async (told: string, done: string): Promise<void> => {
      child.stdin?.write(`${told}\n`);
      const said = await line();
      if (said !== done) throw new Error(`the mock said ${JSON.stringify(said)} to ${told}`);
    };
    return stepsOf<Server>("server", {
      origin,
      home,
      release: (after) => tell(`release ${after}`, `released ${after}`),
      tell: (told) => tell(told, told),
      async code() {
        return ((await ask("/v1/codes", "POST")) as { code: string }).code;
      },
      ask: (target) => ask(target),
      stop,
    });
  } catch (error) {
    await stop();
    throw error;
  }
}

/** The daemon that the test `web` of the crate `hive` started for this run of the flows. */
export async function daemon(): Promise<Server> {
  throw new Error("the join with B14 builds this: the daemon of a flow, from HIVE_ORIGIN and HIVE_HOME");
}

/** The server of a flow on a golden log: the mock, or the daemon. */
export function server(log: string): Promise<Server> {
  return chosen() === "daemon" ? daemon() : mock(log);
}

/** The address that opens a tab of the page with a code, as `hive open` writes it: the path and
 * the query of the origin, and the code in the fragment alone. */
export function opening(tab: string, code: string, projects: string[] | null = null): string {
  const query = projects === null ? "" : `?project=${projects.map(encodeURIComponent).join(",")}`;
  return `/ui/${tab}${query}#code=${encodeURIComponent(code)}`;
}
