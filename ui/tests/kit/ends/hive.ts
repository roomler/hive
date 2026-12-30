// The program `hive` of a flow: its daemon on a temporary home, and its command `hive open`.
//
// - **The program** is `HIVE_PROGRAM`, or the one that cargo built beside the mock (`mockProgram` of
//   `../record.ts`), with the page of `ui/dist` in it. A flow runs a copy of it in a temporary
//   folder.
// - **No browser of the person starts.** `hive open` starts the browser of the system by the
//   program that the system has for it. A stand-in that opens nothing takes the place of that
//   program: on Windows a copy of Node named `explorer.exe` beside the program, where Windows looks
//   first, which runs one small script and ends, and elsewhere a script of that name in the first
//   folder of the path. It writes down what it was given, and `open` fails where nothing was
//   written: a command that starts the browser another way would so start the person's own. The flow
//   then gives the page file to the engine of the kit.
// - **The home is the test's own**, and so are the daemon, its token and its codes. The daemon runs
//   until its standard input ends, so it ends with the flows, however they end. Its start and each call
//   of it is a step of the flow, and it is ended with its commands where the flow stands (`./bound.ts`).

import { type ChildProcess, spawn } from "node:child_process";
import { chmodSync, copyFileSync, existsSync, mkdirSync, mkdtempSync, readFileSync, rmSync, writeFileSync } from "node:fs";
import { tmpdir } from "node:os";
import { basename, delimiter, dirname, join } from "node:path";

import { mockProgram } from "../record.ts";
import { bound, stepsOf } from "./bound.ts";
import { BOUND_MS } from "./driver.ts";

/** The programs that open a file on Linux and macOS. */
const OPENERS = ["xdg-open", "open"];
/** What `hive open` asks on Linux for the browser of the person. The stand-in names none. */
const ASKED = "xdg-settings";

/** How long a look at the home waits for the next one, in milliseconds. */
const LOOK_MS = 25;

/** What `hive open` said, once it ended. */
export interface Ended {
  status: number | null;
  output: string;
  errors: string;
}

/** A `hive open` that gave a file to the program that opens one. */
export interface Opened {
  /** The file, in full, as the stand-in was given it. */
  file: string;
  /** The end of the command, which waits some ten seconds for the page to open. */
  ended: Promise<Ended>;
}

/** The daemon of a flow, and the command beside it. */
export interface Hive {
  /** The origin of the page. */
  origin: string;
  /** Runs `hive open`, which opens no browser, until the stand-in was given a file, and fails where
   * it was given none. */
  open(): Promise<Opened>;
  stop(): Promise<void>;
}

/** The program `hive`: `HIVE_PROGRAM` where it names one, or the one that cargo built. */
function hiveProgram(): string {
  const given = process.env.HIVE_PROGRAM;
  const program =
    given !== undefined && given !== ""
      ? given
      : join(dirname(mockProgram({ ...process.env, HIVE_MOCK_API: "" })), process.platform === "win32" ? "hive.exe" : "hive");
  if (!existsSync(program)) throw new Error(`no hive at ${program}: build the page, and then build it with cargo build -p hive --bin hive`);
  return program;
}

/** Looks every `LOOK_MS` until `there`, or `over`, and gives whether it is there within the bound of
 * the kit. */
async function within(there: () => boolean, over: () => boolean = () => false): Promise<boolean> {
  for (let left = BOUND_MS / LOOK_MS; left > 0 && !over() && !there(); left -= 1) {
    await new Promise<void>((done) => setTimeout(done, LOOK_MS));
  }
  return there();
}

/** Puts the stand-ins for the programs that open a file into `bin`, each of which writes what it is
 * given into `given`, a line for each word, and gives what the environment of `hive open` needs for
 * them. */
function standIns(bin: string, given: string): NodeJS.ProcessEnv {
  if (process.platform === "win32") {
    const script = join(bin, "given.cjs");
    writeFileSync(
      script,
      `const { renameSync, writeFileSync } = require("node:fs");
const given = ${JSON.stringify(given)};
writeFileSync(given + ".new", process.argv.slice(1).join("\\n"));
renameSync(given + ".new", given);
process.exit(0);
`,
    );
    copyFileSync(process.execPath, join(bin, "explorer.exe"));
    return { NODE_OPTIONS: `--require "${script.replaceAll("\\", "/")}"` };
  }
  const script = (name: string, text: string): void => {
    writeFileSync(join(bin, name), `#!/bin/sh\n${text}\n`);
    chmodSync(join(bin, name), 0o755);
  };
  for (const name of OPENERS) script(name, `printf '%s\\n' "$@" > '${given}.new' && mv '${given}.new' '${given}'`);
  script(ASKED, "exit 0");
  return { PATH: `${bin}${delimiter}${process.env.PATH ?? ""}` };
}

/** Starts the daemon on a temporary home, and waits within the bound of the kit until it serves. */
export function hive(): Promise<Hive> {
  return bound.step("hive()", begin());
}

async function begin(): Promise<Hive> {
  const built = hiveProgram();
  const folder = mkdtempSync(join(tmpdir(), "hive-ends-daemon-"));
  try {
    return await started(built, folder);
  } catch (error) {
    rmSync(folder, { recursive: true, force: true, maxRetries: 20 });
    throw error;
  }
}

/** The daemon of the program `built`, with everything of it in `folder`, which `stop` takes away. */
async function started(built: string, folder: string): Promise<Hive> {
  const home = join(folder, "home");
  const bin = join(folder, "bin");
  mkdirSync(home);
  mkdirSync(bin);
  const program = join(bin, basename(built));
  copyFileSync(built, program);
  const given = join(folder, "given");
  const env: NodeJS.ProcessEnv = { ...process.env, HIVE_HOME: home };
  const opening: NodeJS.ProcessEnv = { ...env, ...standIns(bin, given) };

  const daemon = spawn(program, ["daemon", "--until-stdin-ends"], { cwd: folder, env, stdio: ["pipe", "ignore", "pipe"], windowsHide: true });
  let said = "";
  daemon.stderr.setEncoding("utf8").on("data", (text: string) => (said += text));
  // A daemon that ended has closed its input, and the end of it is all that the flow writes.
  daemon.stdin.on("error", () => undefined);
  let running = true;
  const ended = new Promise<void>((done) => {
    const over = (): void => {
      running = false;
      done();
    };
    daemon.once("exit", over);
    daemon.once("error", over);
  });
  const commands: ChildProcess[] = [];
  const forget = bound.started("the daemon of hive open", () => {
    for (const child of [...commands, daemon]) child.kill("SIGKILL");
  });
  const stop = async (): Promise<void> => {
    for (const command of commands) command.kill();
    daemon.stdin.end();
    const late = setTimeout(() => daemon.kill(), BOUND_MS);
    await ended;
    clearTimeout(late);
    forget();
    rmSync(folder, { recursive: true, force: true, maxRetries: 20 });
  };

  // The daemon moves a whole `api.json` into its home when it serves.
  const file = join(home, "api.json");
  const serves = await within(
    () => existsSync(file),
    () => !running,
  );
  if (!running || !serves) {
    await stop();
    throw new Error(`the daemon does not serve within ${BOUND_MS} ms: ${said}`);
  }
  const { port } = JSON.parse(readFileSync(file, "utf8")) as { port: number };
  return stepsOf<Hive>("hive", {
    origin: `http://127.0.0.1:${port}`,
    async open() {
      rmSync(given, { force: true });
      const command = spawn(program, ["open"], { cwd: folder, env: opening, stdio: ["ignore", "pipe", "pipe"], windowsHide: true });
      commands.push(command);
      const said: Ended = { status: null, output: "", errors: "" };
      command.stdout.setEncoding("utf8").on("data", (text: string) => (said.output += text));
      command.stderr.setEncoding("utf8").on("data", (text: string) => (said.errors += text));
      const ended = new Promise<Ended>((done) => {
        command.once("error", (error) => done({ ...said, errors: String(error) }));
        command.once("close", (status) => done({ ...said, status }));
      });
      // Windows does not say when the program that opens a file is done, so what it was given may come
      // after the command ended.
      if (!(await within(() => existsSync(given)))) {
        command.kill();
        const { status, output, errors } = await ended;
        throw new Error(`hive open ended with ${status} and did not start the stand-in for the program that opens a file, so it may have started the browser of the person: ${output}${errors}`);
      }
      const words = readFileSync(given, "utf8").trimEnd().split("\n");
      if (words.length !== 1) throw new Error(`hive open gave the program that opens a file ${words.length} words: ${words.join(" ")}`);
      return { file: words[0]!, ended };
    },
    stop,
  });
}
