// `node tests/kit/record.ts [--check]`, from `ui/` once cargo built `hive-mock-api`: records what
// the mock server answers the routes of the Cockpit for each sample run at its checkpoints, into
// `tests/cockpit/fixtures/<log>/<after>/whole.json` and `narrowed.json`, the second narrowed to the
// project of the newest run, or to the first project of the tree where no run is. The component
// and model tests render the panels from them with no server. With `--check` it writes nothing,
// and ends with 1 where a fixture is not what the mock answers now: the lane of the browser flows
// runs it, since it has the mock.
//
// What is recorded is what the loader of the Cockpit asks ([`../../src/tabs/cockpit/load.ts`]),
// through the client of the page, with every ended run of the day opened. So a change of the loader that asks another
// route or another query finds no fixture, and the recording is made again.
//
// The checkpoints recorded are every checkpoint of `nightly-import`, `ep-8-plan` and `cache`, whose
// sessions hold a cache that goes cold, and of `export-214` and `ep-7` the first with a run, the
// one in the middle of those with a run, and the last. The program of the mock is `HIVE_MOCK_API`,
// or the one that cargo built under `debug/` of the folder of its builds, which cargo names
// itself, as the flows find it (`mockProgram`). Its home is a temporary folder of this run's own,
// removed at the end, and the token of its `api.json` is the mock's of this run and no person's:
// it is never written into a fixture.
//
// A fixture holds the revision of the API, in the answer of `GET /v1/installation`, as the
// placeholder `$revision` (`REVISION`), as the examples of the mock hold `$build` for the version
// of its build: so a raise of the revision, which every change that adds to the contract makes,
// changes no fixture, and the check holds the rest of every answer as the mock gave it. The tests
// that replay a fixture read the revision from the document of the API (`revision`).
//
// A fixture holds, in the same answer, what the installation serves, what it reserves and the
// version of its build as the placeholders `$serves`, `$reserved` and `$build` (`SERVES`,
// `RESERVED`, `BUILD`): so a resource that a change adds to what the mock serves, a resource of a
// later phase that a change builds and a raise of the version change no fixture, as a raise of the
// revision changes none. The tests that replay a fixture read the three from one source, the
// example of the mock for that route (`installed`),
// `crates/hive-testkit/src/mock_api/examples/installation.get.json`, which the check of the mock
// holds to what the mock answers, and which holds the build as `$build` itself.
//
// A field that the contract gained since the recording makes no fixture wrong: one that the mock
// answers, that the fixture lacks, and that the document of the API names at that place and does
// not require (`./gained.ts`). The check names each such field once, and the next recording takes it
// in. Every other difference is a fault.

import { type ChildProcess, spawn, spawnSync } from "node:child_process";
import { existsSync, mkdirSync, mkdtempSync, readFileSync, rmSync, writeFileSync } from "node:fs";
import { tmpdir } from "node:os";
import { isAbsolute, join, resolve } from "node:path";
import { createInterface } from "node:readline";
import { fileURLToPath } from "node:url";

import { Api, type Send } from "../../src/api/client.ts";
import { EMPTY_FROM } from "../../src/api/empty.ts";
import type { Document } from "../../src/api/generate/document.ts";
import { DOCUMENT } from "../../src/api/generate/paths.ts";
import type { Installation, ProjectId } from "../../src/api/generated.ts";
import { all } from "../../src/shell/live/marks.ts";
import { load } from "../../src/tabs/cockpit/load.ts";
import { same } from "./gained.ts";

/** The folder `ui/`. */
const UI = fileURLToPath(new URL("../..", import.meta.url));

/** The folder of the fixtures of the Cockpit. */
export const FIXTURES = join(UI, "tests", "cockpit", "fixtures");

/** The golden logs of the test kit. */
const LOGS = join(UI, "..", "crates", "hive-testkit", "logs");

/** The sample runs, and which of their checkpoints are recorded. */
export const SAMPLES: { log: string; every: boolean }[] = [
  { log: "nightly-import", every: true },
  { log: "ep-8-plan", every: true },
  { log: "cache", every: true },
  { log: "export-214", every: false },
  { log: "ep-7", every: false },
];

/** One answer of the mock at one checkpoint. */
export interface Recorded {
  log: string;
  after: number;
  /** The target as the page asks it, the path with its query: `/v1/runs?ended=false`. */
  asked: string;
  /** Whether the page was narrowed to the project of the file. */
  narrowed: boolean;
  answer: unknown;
}

/** A fixture file: the answers of one checkpoint in one narrowing, in the order asked. */
export interface File {
  log: string;
  after: number;
  /** The chosen projects, or `null` for all. */
  chosen: ProjectId[] | null;
  answers: { asked: string; answer: unknown }[];
}

/** The checkpoints of a sample run that are recorded, by `after`. */
export function checkpoints(log: string): number[] {
  const views = JSON.parse(readFileSync(join(LOGS, log, "views.json"), "utf8")) as {
    checkpoints: { after: number; views: { runs: unknown[] } }[];
  };
  const sample = SAMPLES.find((one) => one.log === log);
  if (sample === undefined) throw new Error(`${log} is no sample run`);
  if (sample.every) return views.checkpoints.map((checkpoint) => checkpoint.after);
  const run = views.checkpoints.filter((checkpoint) => checkpoint.views.runs.length > 0).map((checkpoint) => checkpoint.after);
  const middle = run[Math.floor(run.length / 2)];
  if (run.length < 3 || middle === undefined) throw new Error(`${log} has fewer than three checkpoints with a run`);
  return [run[0]!, middle, run.at(-1)!];
}

/** The fixture file of one sample run at one checkpoint, whole or narrowed. */
export function path(log: string, after: number, narrowed: boolean): string {
  return join(FIXTURES, log, String(after), narrowed ? "narrowed.json" : "whole.json");
}

/** What a fixture holds in place of the revision of the API, in the answer of `GET
 * /v1/installation`. */
export const REVISION = "$revision";

/** What a fixture holds in place of what the installation serves, in the answer of `GET
 * /v1/installation`. */
export const SERVES = "$serves";

/** What a fixture holds in place of what the installation reserves, in the same answer. */
export const RESERVED = "$reserved";

/** What a fixture holds in place of the version of the build of the installation, in the same
 * answer, as the examples of the mock hold it. */
export const BUILD = "$build";

/** The target whose answer names the revision of the API, what the installation serves and
 * reserves, and its build. */
const INSTALLATION = "/v1/installation";

/** The example of the mock for `GET /v1/installation`, which the check of the mock holds to what
 * the mock answers. */
export const EXAMPLE = join(UI, "..", "crates", "hive-testkit", "src", "mock_api", "examples", "installation.get.json");

/** What the installation serves and reserves, and the version of its build. */
export type Installed = { serves: string[]; reserved: string[]; build: string };

/** What the mock serves and reserves and the version of its build, as its example of `GET
 * /v1/installation` names them. */
export function installed(example: string = EXAMPLE): Installed {
  const body = (JSON.parse(readFileSync(example, "utf8")) as { answer?: { body?: Record<string, unknown> } }).answer?.body ?? {};
  const { serves, reserved, build } = body;
  if (!names(serves)) throw new Error(`the example ${example} names ${JSON.stringify(serves ?? null)} as what the mock serves, which is no list of names`);
  if (!names(reserved)) throw new Error(`the example ${example} names ${JSON.stringify(reserved ?? null)} as what the mock reserves, which is no list of names`);
  if (!built(build)) throw new Error(`the example ${example} names ${JSON.stringify(build ?? null)} as the build of the mock, which is no text`);
  return { serves, reserved, build };
}

/** Whether `value` is a revision of the API as the mock answers it: a whole number. */
function whole(value: unknown): boolean {
  return Number.isSafeInteger(value) && (value as number) >= 0;
}

/** Whether `value` is a list of names, as the mock answers what it serves and what it reserves. */
function names(value: unknown): value is string[] {
  return Array.isArray(value) && value.every((one) => typeof one === "string");
}

/** Whether `value` is a build as the mock answers it: text that is not empty. */
function built(value: unknown): value is string {
  return typeof value === "string" && value !== "";
}

/** The members of the installation that a fixture holds as placeholders, each with its
 * placeholder and whether a value of the answer is of the form that the placeholder stands for. */
const MEMBERS: readonly (readonly [keyof Installed, string, (value: unknown) => boolean])[] = [
  ["serves", SERVES, names],
  ["reserved", RESERVED, names],
  ["build", BUILD, built],
];

/** The revision of the API that the document of this checkout describes: the document's
 * `info.version` is `<major>.<revision>.0`. */
export function revision(document: string = DOCUMENT): number {
  const version = (JSON.parse(readFileSync(document, "utf8")) as { info?: { version?: unknown } }).info?.version;
  const parts = typeof version === "string" ? /^\d+\.(\d+)\.0$/.exec(version) : null;
  if (parts === null) throw new Error(`the document of the API names ${JSON.stringify(version ?? null)} as its version, which is no <major>.<revision>.0`);
  return Number(parts[1]);
}

/** The answer of `GET /v1/installation` with its revision of the API and each of its members of
 * `MEMBERS`, where it holds them, as `revision` and `member` give it from the value that the
 * answer holds, and any other answer as it is. */
function replaced(
  asked: string,
  answer: unknown,
  revision: (value: unknown) => unknown,
  member: (name: keyof Installed, value: unknown) => unknown,
): unknown {
  if (asked !== INSTALLATION || typeof answer !== "object" || answer === null) return answer;
  let given = answer as Record<string, unknown>;
  const api = given.api;
  if (typeof api === "object" && api !== null && "revision" in api) {
    given = { ...given, api: { ...api, revision: revision((api as { revision: unknown }).revision) } };
  }
  for (const [name] of MEMBERS) if (name in given) given = { ...given, [name]: member(name, given[name]) };
  return given;
}

/** An answer as a fixture holds it: a revision that is a whole number, a list of names served, a
 * list of names reserved and a build that is text become their placeholders, and anything else
 * stays as the mock gave it, so that the check finds it. */
export function held(asked: string, answer: unknown): unknown {
  return replaced(
    asked,
    answer,
    (value) => (whole(value) ? REVISION : value),
    (name, value) => {
      const [, placeholder, is] = MEMBERS.find(([one]) => one === name) as (typeof MEMBERS)[number];
      return is(value) ? placeholder : value;
    },
  );
}

/** An answer as a fixture is replayed: the placeholders become the revision `number` and the
 * members of `given`. */
export function filled(asked: string, answer: unknown, number: number, given: Installed): unknown {
  return replaced(
    asked,
    answer,
    (value) => (value === REVISION ? number : value),
    (name, value) => {
      const [, placeholder] = MEMBERS.find(([one]) => one === name) as (typeof MEMBERS)[number];
      if (value !== placeholder) return value;
      const member = given[name];
      return Array.isArray(member) ? [...member] : member;
    },
  );
}

/** The fixtures of one sample run at one checkpoint, whole and narrowed, each answer with the
 * revision of the document of the API, and what the mock's example serves and reserves and its
 * build, in place of the placeholders. */
export function fixtures(log: string, after: number): Recorded[] {
  const number = revision();
  const example = installed();
  return [false, true].flatMap((narrowed) => {
    const file = JSON.parse(readFileSync(path(log, after, narrowed), "utf8")) as File;
    return file.answers.map(({ asked, answer }) => ({
      log,
      after,
      asked,
      narrowed,
      answer: filled(asked, answer, number, example),
    }));
  });
}

/** The projects that the narrowed fixtures of a checkpoint chose. */
export function chosen(log: string, after: number): ProjectId[] {
  const file = JSON.parse(readFileSync(path(log, after, true), "utf8")) as File;
  if (file.chosen === null) throw new Error(`the narrowed fixture of ${log} at ${after} chose nothing`);
  return file.chosen;
}

/** A sender that answers from fixtures, as the mock answered, and with 404 where none was
 * recorded: so a page that asks what the recording did not finds nothing. It records each target
 * that it was asked into `asked`, where given. */
export function replay(recorded: Recorded[], narrowed: boolean, asked?: string[]): Send {
  return async (target) => {
    asked?.push(target);
    const found = recorded.find((one) => one.narrowed === narrowed && one.asked === target);
    if (found === undefined) {
      return new Response(JSON.stringify({ error: "not_found", message: `no fixture answers ${target}` }), { status: 404 });
    }
    return new Response(JSON.stringify(found.answer), { status: 200, headers: { "Content-Type": "application/json" } });
  };
}

/** The answers as a daemon of this revision of the API gives them: its installation names it, and
 * before the parameter `empty` the lists of the runs answer without it alone. */
export function ofRevision(recorded: Recorded[], revision: number): Recorded[] {
  return recorded.map((one) => {
    if (one.asked === INSTALLATION) {
      const installation = one.answer as Installation;
      return { ...one, answer: { ...installation, api: { ...installation.api, revision } } };
    }
    return revision < EMPTY_FROM ? { ...one, asked: one.asked.replace("&empty=false", "") } : one;
  });
}

/** The mock on one golden log, holding it until a release. */
class Mock {
  readonly #child: ChildProcess;
  readonly #lines: AsyncIterator<string>;
  readonly #home: string;
  origin = "";
  token = "";

  private constructor(child: ChildProcess, home: string) {
    this.#child = child;
    this.#home = home;
    if (child.stdout === null) throw new Error("the mock has no output");
    this.#lines = createInterface({ input: child.stdout })[Symbol.asyncIterator]();
  }

  static async start(program: string, log: string): Promise<Mock> {
    const home = mkdtempSync(join(tmpdir(), "hive-record-"));
    const child = spawn(program, ["--log", join(LOGS, log), "--home", home, "--hold"], { stdio: ["pipe", "pipe", "inherit"] });
    const mock = new Mock(child, home);
    try {
      const listening = await mock.#line();
      const address = /^listening on (http:\/\/127\.0\.0\.1:\d+)$/.exec(listening);
      if (address === null) throw new Error(`the mock said ${JSON.stringify(listening)}`);
      mock.origin = address[1]!;
      await mock.#line();
      mock.token = (JSON.parse(readFileSync(join(home, "api.json"), "utf8")) as { token: string }).token;
      return mock;
    } catch (error) {
      await mock.stop();
      throw error;
    }
  }

  async #line(): Promise<string> {
    const next = await this.#lines.next();
    if (next.done === true) throw new Error("the mock ended its output");
    return next.value;
  }

  /** Releases the log up to `after` events. */
  async release(after: number): Promise<void> {
    this.#child.stdin?.write(`release ${after}\n`);
    const said = await this.#line();
    if (said !== `released ${after}`) throw new Error(`the mock said ${JSON.stringify(said)} to release ${after}`);
  }

  /** A sender to the mock with the token of its home, which keeps what it was asked and answered. */
  sender(into: { asked: string; answer: unknown }[]): Send {
    return async (target, init) => {
      const headers = new Headers(init.headers);
      if (headers.has("Authorization")) throw new Error("the page's client sent a credential of its own");
      headers.set("Authorization", `Bearer ${this.token}`);
      const answer = await fetch(`${this.origin}${target}`, { method: init.method, headers, body: init.body, signal: init.signal });
      const text = await answer.text();
      if (!answer.ok) throw new Error(`the mock answered ${answer.status} to ${target}: ${text}`);
      into.push({ asked: target, answer: JSON.parse(text) as unknown });
      return new Response(text, { status: answer.status, headers: answer.headers });
    };
  }

  async stop(): Promise<void> {
    const ended = new Promise((done) => this.#child.once("exit", done));
    if (this.#child.exitCode === null) {
      this.#child.stdin?.end("stop\n");
      await ended;
    }
    rmSync(this.#home, { recursive: true, force: true });
  }
}

/** The answers of one checkpoint in one narrowing, as the Cockpit asks them. */
async function record(mock: Mock, log: string, after: number, narrowed: boolean): Promise<File> {
  const answers: { asked: string; answer: unknown }[] = [];
  const api = new Api(mock.sender(answers), { token: () => null });
  const look = new Api(mock.sender([]), { token: () => null });
  const installation = await look.get("installation.get");
  const live = await look.get("runs.list", { query: { ended: false } });
  const ended = await look.get("runs.list", { query: { ended: true } });
  const projects = await look.get("projects.list");
  const newest = [...live.items, ...ended.items].sort((a, b) => (a.run.started_at < b.run.started_at ? 1 : -1))[0];
  const project = newest?.run.project ?? projects.items[0]?.project.id;
  if (project === undefined) throw new Error(`${log} at ${after} has no project`);
  const chosen = narrowed ? [project] : null;
  const opened = new Set(ended.items.map((view) => view.run.id));
  await load(api, { chosen, zone: installation.zone, inbox: installation.serves.includes("inbox"), opened }, all(), null, () => 0);
  return { log, after, chosen, answers };
}

/** What a program that ran gave: its code of exit, or `null` where it did not run, and what it
 * wrote. */
export interface Ran {
  status: number | null;
  stdout: string;
  stderr: string;
}

/** Runs a program by its name, in the folder of this process, with `env` as its environment. */
export type Run = (program: string, args: string[], env: Record<string, string | undefined>) => Ran;

/** Runs a program and waits for its end, as the recorder and the servers ask cargo once. */
const run: Run = (program, args, env) => {
  const ran = spawnSync(program, args, { encoding: "utf8", env });
  return {
    status: ran.error === undefined ? ran.status : null,
    stdout: ran.stdout ?? "",
    stderr: ran.error?.message ?? ran.stderr ?? "",
  };
};

/** What cargo is asked for the folder of its builds, in the folder of this process, as the build of
 * the mock was asked from `ui/`: so every setting of that folder, `CARGO_TARGET_DIR`,
 * `CARGO_BUILD_TARGET_DIR` or `build.target-dir` of a file of its configuration, is cargo's to
 * read, and none is read here. */
export const METADATA = ["metadata", "--format-version", "1", "--no-deps", "--manifest-path", join(UI, "..", "Cargo.toml")];

/** The program of the mock: `HIVE_MOCK_API` where it names one, or the one that cargo built under
 * `debug/` of the folder of its builds, `target_directory` of `cargo metadata` (`METADATA`).
 * The recorder and the servers of the flows find it by this one rule. */
export function mockProgram(env: Record<string, string | undefined> = process.env, ran: Run = run): string {
  const given = env.HIVE_MOCK_API;
  if (given !== undefined && given !== "") return given;
  const answer = ran("cargo", METADATA, env);
  if (answer.status !== 0) {
    throw new Error(`cargo metadata did not name the folder of the builds (${answer.status ?? "not run"}): ${answer.stderr.trim()}`);
  }
  let target: unknown;
  try {
    target = (JSON.parse(answer.stdout) as { target_directory?: unknown }).target_directory;
  } catch {
    throw new Error("cargo metadata wrote no JSON");
  }
  if (typeof target !== "string" || !isAbsolute(target)) {
    throw new Error(`cargo metadata named ${JSON.stringify(target ?? null)} as the folder of the builds, which is no folder in full`);
  }
  return join(target, "debug", process.platform === "win32" ? "hive-mock-api.exe" : "hive-mock-api");
}

/** The text of a fixture of what the mock answered, each answer as a fixture holds it (`held`). */
export function text(file: File): string {
  const answers = file.answers.map(({ asked, answer }) => ({ asked, answer: held(asked, answer) }));
  return `${JSON.stringify({ ...file, answers }, null, 1)}\n`;
}

/** Whether the fixture at `file` is what the mock answered, `answered`, but for the fields that the
 * contract gained since, by `document`: the check of `--check`. Of a fixture that is, the names of
 * those fields go into `gained`. */
export function holds(file: string, answered: File, gained: Set<string> = new Set(), document?: Document): boolean {
  return existsSync(file) && same(readFileSync(file, "utf8"), answered, text, gained, document);
}

async function main(check: boolean): Promise<number> {
  const program = mockProgram();
  if (!existsSync(program)) throw new Error(`no mock at ${program}: build it with cargo build -p hive-testkit --bin hive-mock-api`);
  const differ: string[] = [];
  const gained = new Set<string>();
  for (const { log } of SAMPLES) {
    const mock = await Mock.start(program, log);
    try {
      for (const after of checkpoints(log)) {
        await mock.release(after);
        for (const narrowed of [false, true]) {
          const answered = await record(mock, log, after, narrowed);
          const file = path(log, after, narrowed);
          if (check) {
            if (!holds(file, answered, gained)) differ.push(file);
          } else {
            mkdirSync(join(file, ".."), { recursive: true });
            writeFileSync(file, text(answered));
          }
        }
      }
    } finally {
      await mock.stop();
    }
  }
  for (const name of gained) console.log(`${name} is new since the recording, and may be left out: the next recording takes it in`);
  for (const file of differ) console.error(`${file} is not what the mock answers now`);
  return differ.length === 0 ? 0 : 1;
}

if (process.argv[1] !== undefined && fileURLToPath(import.meta.url) === resolve(process.argv[1])) {
  process.exitCode = await main(process.argv.includes("--check"));
}
