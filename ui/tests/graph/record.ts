// `node tests/graph/record.ts [--check]`, from `ui/` once cargo built `hive-mock-api`: records what
// the mock answers the graph for each sample run at its checkpoints, into
// `tests/graph/fixtures/<log>/<after>.json`. The tests that draw a run without a server read them:
// the pictures of `picture.test.ts`. With `--check` it writes nothing, and ends with 1 where a
// fixture is not what the mock answers now; the flow "the recorded answers of the graph are what
// the mock answers now" of `ends/graph.ends.ts` holds the same in the lane of the browser flows,
// which has the mock. A field that the contract gained since the recording is named and makes no
// fixture wrong (`../kit/gained.ts`), and the next recording takes it in.
//
// What is recorded is what the loader of the graph asks (`../../src/tabs/graph/load.ts`), through
// the client of the page: the list of runs, and the run of the log with the card of its agent of
// the most generations open. So a change of the loader that asks another route or another query
// finds no fixture, and the recording is made again. No kind of card of another block is built
// yet, so the load asks none.
//
// The mock is the one that the flows start (`../kit/ends/servers.ts`), without the preview of the
// page: its home is a temporary folder of this run's own, removed at the end, and its token is the
// mock's of this run and no person's, never written into a fixture.

import { existsSync, mkdirSync, readFileSync, writeFileSync } from "node:fs";
import { join, resolve } from "node:path";
import { fileURLToPath } from "node:url";

import { Api, type Send } from "../../src/api/client.ts";
import { sifts } from "../../src/api/empty.ts";
import type { AgentId, RunId } from "../../src/api/generated.ts";
import { all } from "../../src/shell/live/marks.ts";
import { loadRun, loadRuns } from "../../src/tabs/graph/load.ts";
import { mock, type Server } from "../kit/ends/servers.ts";
import { same } from "../kit/gained.ts";
import { mockProgram } from "../kit/record.ts";

/** The folder `ui/`. */
const UI = fileURLToPath(new URL("../..", import.meta.url));

/** The folder of the fixtures of the graph. */
export const FIXTURES = join(UI, "tests", "graph", "fixtures");

/** The golden logs of the test kit. */
export const LOGS = join(UI, "..", "crates", "hive-testkit", "logs");

/** The sample runs of the graph: `ep-7`, the run of twelve hours, and `forty`, the run of forty
 * cards. */
export const SAMPLES = ["ep-7", "forty"] as const;

/** A fixture file: what the graph asked at one checkpoint, in the order asked. */
export interface File {
  log: string;
  after: number;
  run: RunId;
  /** The card open while the run loaded: its agent of the most generations. */
  open: AgentId;
  answers: { asked: string; answer: unknown }[];
}

/** The checkpoints of a golden log, by `after`, with their time and the runs that they hold. */
export function timed(log: string): { after: number; at: string; runs: number }[] {
  const views = JSON.parse(readFileSync(join(LOGS, log, "views.json"), "utf8")) as {
    checkpoints: { after: number; at: string; views: { runs: unknown[] } }[];
  };
  return views.checkpoints.map(({ after, at, views }) => ({ after, at, runs: views.runs.length }));
}

/** The checkpoints that are recorded: the first that holds a run, the one in the middle of those,
 * and the last. */
export function checkpoints(log: string): number[] {
  const run = timed(log).filter((checkpoint) => checkpoint.runs > 0).map((checkpoint) => checkpoint.after);
  const middle = run[Math.floor(run.length / 2)];
  if (run.length < 3 || middle === undefined) throw new Error(`${log} has fewer than three checkpoints with a run`);
  return [run[0]!, middle, run.at(-1)!];
}

/** The fixture file of one sample run at one checkpoint. */
export function path(log: string, after: number): string {
  return join(FIXTURES, log, `${after}.json`);
}

/** The fixture of one sample run at one checkpoint. */
export function fixture(log: string, after: number): File {
  return JSON.parse(readFileSync(path(log, after), "utf8")) as File;
}

/** A sender that answers from a fixture, as the mock answered, and with 404 where none was
 * recorded: so a page that asks what the recording did not finds nothing. */
export function replay(file: File): Send {
  return async (target) => {
    const found = file.answers.find((one) => one.asked === target);
    if (found === undefined) {
      return new Response(JSON.stringify({ error: "not_found", message: `no fixture answers ${target}` }), { status: 404 });
    }
    return new Response(JSON.stringify(found.answer), { status: 200, headers: { "Content-Type": "application/json" } });
  };
}

/** A sender to a server, which keeps what it was asked and answered. */
function sender(running: Server, into: { asked: string; answer: unknown }[]): Send {
  return async (target) => {
    const answer = await running.ask(target);
    into.push({ asked: target, answer });
    return new Response(JSON.stringify(answer), { status: 200, headers: { "Content-Type": "application/json" } });
  };
}

/** What the graph asks of a server at its checkpoint: the list of runs, then the run, with the
 * card of its agent of the most generations open, the first in the order of the tree where several
 * have as many. */
export async function record(running: Server, log: string, after: number): Promise<File> {
  const answers: { asked: string; answer: unknown }[] = [];
  const api = new Api(sender(running, answers), { token: () => null });
  const look = new Api(sender(running, []), { token: () => null });
  const installation = await look.get("installation.get");
  const runs = await loadRuns(api, null, 1, undefined, !sifts(installation));
  const view = [...runs.live.items, ...runs.ended.items][0];
  if (view === undefined) throw new Error(`${log} at ${after} holds no run`);
  const run = view.run.id;
  const tree = await look.get("runs.tree", { values: { run } });
  const open = tree.item.agents.reduce<(typeof tree.item.agents)[number] | undefined>(
    (most, agent) => (most === undefined || agent.generations > most.generations ? agent : most),
    undefined,
  );
  if (open === undefined) throw new Error(`${log} at ${after} holds no agent`);
  await loadRun(api, run, open.agent.id, [], null, null, all(), () => 0);
  return { log, after, run, open: open.agent.id, answers };
}

/** The text of a fixture. */
export function text(file: File): string {
  return `${JSON.stringify(file, null, 1)}\n`;
}

/** The fixtures that differ from what the mock answers now, by their files, but for the fields that the
 * contract gained since, whose names go into `gained`; with `write`, each fixture is
 * written instead. */
export async function differing(write: boolean, start: (log: string) => Promise<Server> = bare, gained: Set<string> = new Set()): Promise<string[]> {
  const differ: string[] = [];
  for (const log of SAMPLES) {
    const running = await start(log);
    try {
      for (const after of checkpoints(log)) {
        await running.release!(after);
        const file = path(log, after);
        const made = await record(running, log, after);
        if (write) {
          mkdirSync(join(file, ".."), { recursive: true });
          writeFileSync(file, text(made));
        } else if (!existsSync(file) || !same(readFileSync(file, "utf8"), made, text, gained)) differ.push(file);
      }
    } finally {
      await running.stop();
    }
  }
  return differ;
}

/** The mock on a golden log without the preview of the page, which the recorder does not ask. */
function bare(log: string): Promise<Server> {
  return mock(log, {
    command: () => {
      const program = mockProgram();
      if (!existsSync(program)) throw new Error(`no mock at ${program}: build it with cargo build -p hive-testkit --bin hive-mock-api`);
      return [program];
    },
    async preview(_port, _api, letGo) {
      await letGo();
      return { close: async () => undefined };
    },
  });
}

if (process.argv[1] !== undefined && fileURLToPath(import.meta.url) === resolve(process.argv[1])) {
  const check = process.argv.includes("--check");
  const gained = new Set<string>();
  const differ = await differing(!check, bare, gained);
  for (const name of gained) console.log(`${name} is new since the recording, and may be left out: the next recording takes it in`);
  for (const file of differ) console.error(`${file} is not what the mock answers now`);
  process.exitCode = differ.length === 0 ? 0 : 1;
}
