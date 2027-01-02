// The canary of the harness and the live smoke, as the workflow `canary.yml` runs them (block B24).
//
//   node tools/canary/main.mjs plan                the newest release, and the systems of the night
//   node tools/canary/main.mjs install <root>      the bench, the release and Hive's setup in it
//   node tools/canary/main.mjs session <root>      one session under the guard: needs the key
//   node tools/canary/main.mjs scrub <root>        the fixture of the night, by the adapter's test
//   node tools/canary/main.mjs shapes <root>       the diff against the adapter's fixtures, to out/
//   node tools/canary/main.mjs provider <folder>   Hive's totals of earlier days against the provider's
//   node tools/canary/main.mjs report <folder>     the verdict, the tickets and the raise
//   node tools/canary/main.mjs launched <root>     a session that Hive launches and steers, in a job of its own
//   node tools/canary/main.mjs launched-report <folder>   the tickets of those steps
//
// Each command is a step of its own in the workflow, so that the key of the API account is in the
// environment of `session` alone, and no build, no scrub and no report runs where it is.
//
// Three modules ask a service beyond this machine. This one asks the registry of npm (`plan`).
// `report.mjs` keeps the tickets on the forge through `gh`. `smoke.mjs` lists the earlier runs of
// the canary and downloads their artifacts through `gh`, and asks the forge for the run's token and
// the provider for its own token and its reports through a fetch that this module gives it, bounded
// by `ASK_LIMIT_MS`. Each call of `gh` carries the bound of the scripts of CI (`FORGE_LIMIT_MS`),
// at which it is ended by SIGKILL. Hive's daemon and the relay of telemetry are on `127.0.0.1`.
// Only this module reads the real clock and waits on a timer, with `clock.mjs`, which holds the
// real clock for it and for the program of the recorder; beside it, the one call of `gh` of
// `report.mjs` and of `smoke.mjs` waits on the bound of that call. The other modules take the time,
// the day and the fetch as values, which a test gives, as it gives a stand-in for `gh`
// (`main.test.mjs` holds the rule).
//
// The canary runs on a schedule and by hand, and never on a change: no pull request, no queue and
// no push starts it (`workflow.test.mjs`).
//
// What a command hands to the next lies in the bench: `bench.json` at its root, which `install`
// writes, and the recording, which `session` moves to the folder `searched` once it has searched
// it for the key and found none, and which `scrub` reads there alone. Only the folder `out/` of
// the bench leaves the job (`canary.yml`), and `OUT` of `report.mjs` names the one way into it.
//
// No word that Hive's commands or its daemon print reaches the log of the job, where the forge
// masks the plain key alone, or `out/` unsearched: what they print goes to the files that `SAID`
// of `report.mjs` names, at the root of the bench and outside `out/` ([`saidIn`]). The step of
// the session stops the daemon and waits for its end, then reads each file once, and writes into
// `out/` only the bytes that a search for the key read and found clean ([`searchedSaid`]), as it
// writes every file of `out/` ([`keptOut`]). A step that is cut leaves nothing of them in `out/`.
// The log holds a count of their lines, and of Hive's check the census as the canary parsed it,
// in counts.
//
// A search reads a file only once its writer has been seen to end, since a read of a file that is
// still written may cut a key in two, and its first part is no key that the search finds. Hive's
// commands end before the step goes on, and the step waits for the end of the daemon and of the
// pseudo-terminal of the harness, which ends the harness and its hooks at the end of its input, and
// ends each by force where it does not end when asked. A pseudo-terminal that ends only so, or by a
// signal that the canary did not send, or with a code of `hive-pty` that says that what it started
// may still run, is not seen to end the harness and its hooks, and a process that does not end even
// when ended by force is let go, so that the step ends: nothing of what they may still write is
// searched, nothing of it reaches `out/` or the folder `searched`, the step says so in its own
// words, and it fails. Every command that the canary starts with a bound, of Hive's, of the install
// or `gh`, is ended at that bound by SIGKILL, which no command can ignore.
//
// A re-run of a night, an attempt of the run after its first, starts no session and says so: the
// cap of one dollar is the night's, and a run by hand is the way to a session of its own, with a cap
// of its own (D8).

import { spawn, spawnSync } from "node:child_process";
import fs from "node:fs";
import os from "node:os";
import path from "node:path";
import { fileURLToPath } from "node:url";
import { isMain } from "../ci/main.mjs";
import { CLOCK } from "./clock.mjs";
import { benchAt, benchIn, defaultProfile, environment, data, keyOf, FOLDERS, DROPPED, READ_FILE, COUNTED_FILE } from "./bench.mjs";
import { homeFiles, isFinding, launched, linesOf, notRun, steerOf, unready, STEER_OFF, WRITTEN } from "./launched.mjs";
import { ending, knownOf, listing, naming, running as runningOf, startInStat, starts, startsIn, RECORDS } from "./processes.mjs";
import { commands, setupStaysOnTheBench, scrub, costOf, checkOf } from "./hive.mjs";
import { callsOf, clearedOfKey, holdsKey, recordingFile, sessionOf, SURFACES, telemetryRelay, transcriptOf, wrapped } from "./record.mjs";
import { PACKAGE, TESTED_FILE, newest, testedOf, standing, platformPackage, binaryIn } from "./release.mjs";
import { launchedStep, reportStep, shapesStep, LAUNCHED_FILE, SAID } from "./report.mjs";
import { byForce, capOfEach, flags, letGo, prompts, refusalWords, run, screenWords, statusLineCost, NIGHT_CAP, SESSION_CAP } from "./session.mjs";
import { providerStep } from "./smoke.mjs";

/** The crons of the workflow: every night on Linux, and on Sunday on the three systems. */
export const SCHEDULES = { "41 3 * * 1-6": ["linux"], "41 3 * * 0": ["linux", "windows", "macos"] };

/** The runner of each system, as `canary.yml` names it in the matrix of the sessions. */
export const RUNNERS = { linux: "ubuntu-24.04", windows: "windows-2025", macos: "macos-26" };

/** The systems that a run by hand may choose, by the word of the input `systems`. */
export const CHOSEN = { linux: ["linux"], all: ["linux", "windows", "macos"] };

/** The registry of npm, which `plan` asks for the newest release. */
export const REGISTRY = "https://registry.npmjs.org/";

/** The longest that a question to a service beyond this machine may take, as in tools/ci. */
export const ASK_LIMIT_MS = 60_000;

/** The longest that the install of the release may take. */
export const INSTALL_LIMIT_MS = 600_000;

/** The longest that a command of Hive's may take, and that the daemon may take to serve. */
export const HIVE_LIMIT_MS = 120_000;

/**
 * How long the step waits for Hive's daemon to end: once it is asked to, by the end of its input,
 * and then once it is ended by force.
 */
export const DAEMON_END = { asked: HIVE_LIMIT_MS, forced: 10_000 };

/**
 * What a test gives the step of the session in place of how it ends a process by force, to stand
 * for a process that does not end even so, and of the bounds of the ends of the daemon and of the
 * session, and `ask` for that of a question of the launched steps to the daemon; a run of the workflow gives none of them.
 * @typedef {{ force?: (child: import("node:child_process").ChildProcess) => void, daemon?: typeof DAEMON_END,
 *   session?: Partial<typeof import("./session.mjs").BOUNDS>, ask?: number }} Ends
 */

/** The longest that one answer of Hive's cost may take, which the guard asks for every second. */
export const COST_LIMIT_MS = 5_000;

/**
 * How long Hive's cost must stay the same after the import of the transcripts before the session
 * step takes it, how often the step looks, and the longest that it waits.
 */
export const SETTLE = { quiet: 5_000, every: 1_000, most: 120_000 };

/**
 * The longest that the step waits for Hive's cost of a session, in milliseconds. Where the provider refused
 * each request, the harness reports no cost, and there is none to wait for.
 * @param {import("./session.mjs").Ending} ending
 * @param {number | null} statusLine the cost by the status line
 * @returns {number}
 */
export const costWait = (ending, statusLine) => (ending.ended === "refused" && !statusLine ? SETTLE.quiet : SETTLE.most);

/** The longest that the scrub of a recording may take, a build of the adapter's tests included. */
export const SCRUB_LIMIT_MS = 2_400_000;

/** The recorder that wraps the commands of setup. */
export const RECORDER = path.join(path.dirname(fileURLToPath(import.meta.url)), "record.mjs");

/** The usage of the program. */
export const USAGE = "usage: node tools/canary/main.mjs plan | install <root> | session <root> | scrub <root> | shapes <root> | provider <folder> | report <folder> | launched <root> | launched-report <folder>\n";

/** The root of the checkout that this module lies in. */
const CHECKOUT = path.resolve(path.dirname(fileURLToPath(import.meta.url)), "..", "..");

/**
 * The plan of a run: the systems of its sessions and the cap of each, from the event that started
 * it and the cron that the event names, or for a run by hand, the systems that the person chose.
 * A run by hand holds a cap of a night of its own.
 * @param {{ event: string, schedule: string, systems: string }} start
 * @returns {{ systems: string[], cap: number }}
 */
export function plan(start) {
  /** @type {string[] | undefined} */
  let systems;
  if (start.event === "schedule") {
    systems = SCHEDULES[/** @type {keyof typeof SCHEDULES} */ (start.schedule)];
    if (!systems) throw new Error(`the canary has no schedule ${JSON.stringify(start.schedule)}: its crons are those of SCHEDULES`);
  } else if (start.event === "workflow_dispatch") {
    systems = CHOSEN[/** @type {keyof typeof CHOSEN} */ (start.systems)];
    if (!systems) throw new Error(`a run by hand chooses the systems ${Object.keys(CHOSEN).join(" or ")}, and not ${JSON.stringify(start.systems)}`);
  } else {
    throw new Error(`the canary starts on its schedules and by hand, and not on the event ${JSON.stringify(start.event)}`);
  }
  return { systems: [...systems], cap: capOfEach(NIGHT_CAP, systems.length) };
}

/**
 * The outputs of the job `plan`, as lines of `$GITHUB_OUTPUT`: the release, where it stands, the
 * matrix of the sessions and the cap of each.
 * @param {import("./release.mjs").Release} release
 * @param {import("./release.mjs").Standing} where
 * @param {{ systems: string[], cap: number }} planned
 * @returns {string}
 */
export function outputs(release, where, planned) {
  const matrix = planned.systems.map((system) => ({ system, runner: RUNNERS[/** @type {keyof typeof RUNNERS} */ (system)] }));
  return `release=${release.version}\nstanding=${where}\nmatrix=${JSON.stringify(matrix)}\ncap=${planned.cap}\n`;
}

/**
 * The system of the canary that a platform of Node is.
 * @param {string} platform `process.platform`
 * @returns {"linux" | "macos" | "windows"}
 */
export function systemOf(platform) {
  const system = /** @type {const} */ ({ linux: "linux", darwin: "macos", win32: "windows" })[/** @type {"linux"} */ (platform)];
  if (!system) throw new Error(`the canary runs on no ${platform}`);
  return system;
}

/**
 * The script of npm beside a program of Node, in the layout of the distributions of Node: beside
 * the program on Windows, and under `lib` of the folder above it elsewhere. npm is started through
 * Node with it, without a shell, since `npm.cmd` of Windows starts only in one.
 * @param {string} node `process.execPath`
 * @param {string} platform `process.platform`
 * @returns {string}
 */
export function npmScript(node, platform) {
  const at = platform === "win32" ? path.win32 : path.posix;
  const folder = at.dirname(node);
  return platform === "win32" ? at.join(folder, "node_modules", "npm", "bin", "npm-cli.js") : at.join(folder, "..", "lib", "node_modules", "npm", "bin", "npm-cli.js");
}

/**
 * The command that installs a release into the bench: the platform package alone, at the exact
 * version, into the folder `harness`, with no script of any package, no lock file and nothing
 * saved. The main package, whose script installs the program, is never fetched.
 * @param {{ node: string, platform: string, arch: string, harness: string, release: string }} at
 * @returns {import("./hive.mjs").Command}
 */
export function npmInstall(at) {
  if (!/^\d+\.\d+\.\d+$/.test(at.release)) throw new Error(`the release to install is no version of three numbers: ${JSON.stringify(at.release)}`);
  const name = platformPackage(at.platform, at.arch);
  return { program: at.node, args: [npmScript(at.node, at.platform), "install", "--prefix", at.harness, "--ignore-scripts", "--no-save", "--no-package-lock", "--no-audit", "--no-fund", `${name}@${at.release}`] };
}

/**
 * The paths of the files under a folder, from it, with `/` between their parts. It follows no
 * link.
 * @param {string} folder
 * @returns {string[]}
 */
export function filesUnder(folder) {
  /** @type {string[]} */
  const found = [];
  const walk = (/** @type {string} */ at, /** @type {string} */ from) => {
    for (const entry of fs.readdirSync(at, { withFileTypes: true })) {
      const relative = from === "" ? entry.name : `${from}/${entry.name}`;
      if (entry.isDirectory()) walk(path.join(at, entry.name), relative);
      else if (entry.isFile()) found.push(relative);
    }
  };
  walk(folder, "");
  return found.sort();
}

/**
 * What `install` hands to the later commands, in `bench.json` at the root of the bench.
 * the programs as commands: a program and its first words, none for a program of the build.
 * @typedef {{ release: string, system: "linux" | "macos" | "windows", harness: import("./hive.mjs").Command,
 *   hive: import("./hive.mjs").Command, pty: import("./hive.mjs").Command }} Installed
 */

/**
 * The folders of a bench that `install` made, read back at its root.
 * @param {string} root
 * @returns {{ bench: import("./bench.mjs").Bench, installed: Installed }}
 */
export function benchOf(root) {
  const bench = benchIn(root);
  const installed = /** @type {Installed} */ (JSON.parse(fs.readFileSync(path.join(bench.root, "bench.json"), "utf8")));
  return { bench, installed };
}

/** A program of the build of the checkout, with the ending of the system. */
const built = (/** @type {string} */ name) => ({ program: path.join(CHECKOUT, "target", "release", process.platform === "win32" ? `${name}.exe` : name), args: /** @type {string[]} */ ([]) });

/**
 * A command of Hive's as the program that runs Hive starts it: its words after the program's own.
 * @param {import("./hive.mjs").Command} hive
 * @param {import("./hive.mjs").Command} command
 * @returns {import("./hive.mjs").Command}
 */
export const underHive = (hive, command) => ({ program: hive.program, args: [...hive.args, ...command.args] });

/** The real clock ([`clock.mjs`]), which this module gives the others. */
export { CLOCK };

/**
 * What a promise gives within a bound, or undefined once the bound has passed. The timer of the
 * bound ends with the promise, so that a wait that ended keeps no process alive.
 * @template T
 * @param {Promise<T>} promise
 * @param {number} ms
 * @returns {Promise<T | undefined>}
 */
export function within(promise, ms) {
  return new Promise((done, fail) => {
    const timer = setTimeout(() => done(undefined), ms);
    promise.then(
      (value) => {
        clearTimeout(timer);
        done(value);
      },
      (error) => {
        clearTimeout(timer);
        fail(error);
      },
    );
  });
}

/**
 * Runs a command without a shell, within a bound, and says how it ended and what it printed on its
 * standard output. What it prints on its standard error goes to the log of the job, or where
 * `said` names a file, as for a command of Hive's, to that file alone. A command that outlives its
 * bound is ended by SIGKILL, which it cannot ignore, as SIGTERM can be, so that the step goes on at
 * the bound on every system; the step fails then.
 * @param {import("./hive.mjs").Command} command
 * @param {{ env: Record<string, string>, cwd?: string, limit: number, input?: string, said?: string }} how
 * @returns {{ code: number, out: string, err: string }} `err` is what it printed on its standard error where `said` names a file
 */
export function runOnce(command, how) {
  const ran = spawnSync(command.program, command.args, { env: how.env, cwd: how.cwd, timeout: how.limit, killSignal: "SIGKILL", encoding: "utf8", input: how.input, stdio: ["pipe", "pipe", how.said === undefined ? "inherit" : "pipe"], windowsHide: true, maxBuffer: 1 << 26 });
  if (how.said !== undefined) fs.appendFileSync(how.said, ran.stderr ?? "");
  if (ran.error) throw new Error(`${path.basename(command.program)} ${command.args[0] ?? ""} did not run: ${ran.error.message}`);
  return { code: ran.status ?? 1, out: ran.stdout ?? "", err: ran.stderr ?? "" };
}

/**
 * The files into which Hive's processes on a bench print ([`SAID`]): at the root of the bench,
 * outside `out/`, so that nothing of them leaves the job but what [`searchedSaid`] writes there.
 * @param {import("./bench.mjs").Bench} bench
 * @returns {{ commands: string, daemon: string }}
 */
export const saidIn = (bench) => ({ commands: path.join(bench.root, SAID.commands), daemon: path.join(bench.root, SAID.daemon) });

/**
 * The lines of a text, a last line without its end among them.
 * @param {string} text
 * @returns {number}
 */
export const lineCount = (text) => (text === "" ? 0 : text.split("\n").length - (text.endsWith("\n") ? 1 : 0));

/**
 * Says in the log of the job how many lines each file of what Hive printed holds, and no word of
 * them.
 * @param {[string, string][]} files the name that the log gives each, and its path
 */
function countSaid(files) {
  for (const [name, file] of files) {
    if (fs.existsSync(file)) process.stdout.write(`${name} holds ${lineCount(textOf(file))} lines of what Hive printed\n`);
  }
}

/**
 * The one way into `out/` of a bench for the step of the session, which alone holds the key:
 * writes the bytes into `out/` under the name only where a search for the key reads them and finds
 * none. Whatever stood under the name is taken out first, so that a search that finds the key, or
 * a write or a removal that fails and throws, leaves nothing there. Says whether it wrote them.
 * @param {import("./bench.mjs").Bench} bench
 * @param {string} name
 * @param {Buffer} bytes
 * @param {string} key
 * @returns {boolean}
 */
export function keptOut(bench, name, bytes, key) {
  const into = path.join(bench.out, name);
  fs.rmSync(into, { force: true });
  if (holdsKey(bytes.toString("latin1"), key)) return false;
  fs.writeFileSync(into, bytes);
  return true;
}

/**
 * Reads each file of what Hive's processes printed ([`saidIn`]) once, and writes into `out/` the
 * bytes that it read where they hold no key ([`keptOut`]): a file that holds the key puts nothing
 * into `out/`, and one that cannot be read, or whose copy cannot be written, throws, with nothing
 * of it in `out/`, and the step fails. The step of the session calls it once Hive's daemon has
 * ended, so that nothing that it prints after the read is missed. A file of `loose`, which a
 * process that the step did not see end may still write, is not read, and puts nothing into
 * `out/`. Says which held the key.
 * @param {import("./bench.mjs").Bench} bench
 * @param {string} key
 * @param {Set<string>} [loose] the files whose writer the step has not seen end
 * @returns {string[]} the names of the files that held the key
 */
export function searchedSaid(bench, key, loose = new Set()) {
  /** @type {string[]} */
  const held = [];
  for (const [name, file] of [[SAID.commands, saidIn(bench).commands], [SAID.daemon, saidIn(bench).daemon]]) {
    // A copy that an earlier step left is no copy of this search.
    fs.rmSync(path.join(bench.out, name), { force: true });
    // A read of a file that is still written may cut a key in two, and the search finds no part.
    if (loose.has(file) || !fs.existsSync(file)) continue;
    if (!keptOut(bench, name, fs.readFileSync(file), key)) held.push(name);
  }
  return held;
}

/**
 * How a process ended: its code, or the signal that ended it.
 * @typedef {{ code: number | null, signal: string | null }} Exit
 */

/**
 * Hive's daemon on the bench, started as `hive daemon --until-stdin-ends` with the environment of
 * the bench, once it serves: its `api.json` lies whole in the bench's home of Hive. All that it
 * prints, on either stream, goes to the file `said` alone. `stop` closes its input and waits for
 * its end within `end.asked`; past that it ends the daemon by force (`force`, [`byForce`] where a
 * test gives none) and waits for its end within `end.forced`. So the daemon prints nothing after a
 * `stop` that returns, and a read of `said` after it misses nothing. A daemon that does not end even
 * when ended by force is let go, so that the step ends ([`letGo`]), and may still write `said`:
 * `stop` adds `said` to `loose`, which the step reads none of, and throws. A daemon that does not
 * serve is ended the same way.
 * @param {import("./hive.mjs").Command} hive
 * @param {Record<string, string>} env
 * @param {string} home
 * @param {string} said
 * @param {{ end?: typeof DAEMON_END, force?: (child: import("node:child_process").ChildProcess) => void, loose?: Set<string> }} [how]
 * @returns {Promise<{ port: number, token: string, stop: () => Promise<Exit> }>}
 */
export async function daemonOn(hive, env, home, said, how = {}) {
  const end = how.end ?? DAEMON_END;
  const daemon = underHive(hive, commands({ hive: hive.program, profile: "", port: 0, workspace: "", transcripts: "" }).daemon);
  const file = path.join(home, "api.json");
  // The file of an earlier daemon of the bench names a token that is no longer served.
  fs.rmSync(file, { force: true });
  const into = fs.openSync(said, "a");
  /** @type {import("node:child_process").ChildProcess} */
  let child;
  try {
    child = spawn(daemon.program, daemon.args, { env, stdio: ["pipe", into, into], windowsHide: true });
  } finally {
    // The daemon holds the file of its own.
    fs.closeSync(into);
  }
  /** @type {number | null | undefined} */
  let ended;
  /** @type {Promise<Exit>} */
  const exited = new Promise((done) =>
    child.on("exit", (code, signal) => {
      ended = code;
      done({ code, signal });
    }),
  );
  child.on("error", () => (ended = ended === undefined ? null : ended));
  /** Ends the daemon by force, and waits for its end, or lets it go. */
  const forced = async () => {
    (how.force ?? byForce)(child);
    const gone = await within(exited, end.forced);
    if (gone === undefined) {
      letGo(child);
      how.loose?.add(said);
      throw new Error(`Hive's daemon did not end within ${end.forced / 1000} s of being ended by force, and is let go`);
    }
    return gone;
  };
  const until = CLOCK.now() + HIVE_LIMIT_MS;
  for (;;) {
    try {
      const api = JSON.parse(fs.readFileSync(file, "utf8"));
      if (typeof api.port === "number" && typeof api.token === "string") {
        const stop = async () => {
          child.stdin.end();
          return (await within(exited, end.asked)) ?? (await forced());
        };
        return { port: api.port, token: api.token, stop };
      }
    } catch {
      // The daemon moves a whole file into place, so a file that does not read is not there yet.
    }
    if (ended !== undefined) throw new Error(`Hive's daemon ended with ${ended} before it served`);
    if (CLOCK.now() > until) {
      await forced();
      throw new Error(`Hive's daemon did not serve within ${HIVE_LIMIT_MS / 1000} s`);
    }
    await CLOCK.after(250);
  }
}

/**
 * `plan`: the newest release from the registry, where it stands against the tested file, and the
 * systems and the cap of the night, as outputs of the job.
 * @param {Record<string, string | undefined>} env
 * @param {{ fetch: typeof fetch, root: string }} io
 * @returns {Promise<number>}
 */
async function planNight(env, io) {
  const planned = plan({ event: env.EVENT ?? "", schedule: env.SCHEDULE ?? "", systems: env.SYSTEMS ?? "" });
  const asked = await io.fetch(`${REGISTRY}${PACKAGE.replace(/\//g, "%2f")}`, { headers: { accept: "application/vnd.npm.install-v1+json; q=1.0, application/json; q=0.8" }, signal: AbortSignal.timeout(ASK_LIMIT_MS) });
  if (!asked.ok) throw new Error(`the registry answered ${asked.status}`);
  const release = newest(await asked.json());
  const tested = path.join(io.root, TESTED_FILE);
  if (!fs.existsSync(tested)) throw new Error(`the tested file ${TESTED_FILE} is not in the checkout`);
  const where = standing(release, testedOf(fs.readFileSync(tested, "utf8")));
  const lines = outputs(release, where, planned);
  if (env.GITHUB_OUTPUT) fs.appendFileSync(env.GITHUB_OUTPUT, lines);
  process.stdout.write(`the newest release is ${release.version} (${where}); the sessions: ${planned.systems.join(", ")}; the cap of each: ${planned.cap} micro-dollars\n`);
  return 0;
}

/**
 * `install`: the bench, the release of the harness in it, and Hive's setup in its profile, with
 * Hive's daemon running for the setup and stopped after it.
 * @param {string} root
 * @param {Record<string, string | undefined>} env
 * @returns {Promise<number>}
 */
async function install(root, env) {
  const temporary = env.RUNNER_TEMP || os.tmpdir();
  const bench = benchAt(root, temporary, { exists: (p) => fs.existsSync(p), real: (p) => fs.realpathSync.native(p) });
  for (const folder of [bench.root, ...FOLDERS.map((name) => /** @type {Record<string, string>} */ (bench)[name])]) fs.mkdirSync(folder, { recursive: true });
  for (const file of data()) {
    const at = path.join(bench.workspace, ...file.path.split("/"));
    fs.mkdirSync(path.dirname(at), { recursive: true });
    fs.writeFileSync(at, file.text);
  }
  const release = env.RELEASE ?? "";
  const plain = environment(env, bench, { harness: false });
  const npm = npmInstall({ node: process.execPath, platform: process.platform, arch: process.arch, harness: bench.harness, release });
  const installed = runOnce(npm, { env: plain, cwd: bench.harness, limit: INSTALL_LIMIT_MS });
  process.stdout.write(installed.out);
  if (installed.code !== 0) throw new Error(`npm did not install ${platformPackage(process.platform, process.arch)}@${release}: it ended with ${installed.code}`);
  const folder = path.join(bench.harness, "node_modules", ...platformPackage(process.platform, process.arch).split("/"));
  const harness = { program: path.join(folder, ...binaryIn(filesUnder(folder), process.platform).split("/")), args: [] };
  const hive = built("hive");
  const setup = underHive(hive, commands({ hive: hive.program, profile: bench.profile, port: 0, workspace: bench.workspace, transcripts: "" }).setup);
  if (!setupStaysOnTheBench(setup.args, bench.profile)) throw new Error("setup names a profile outside the bench");
  const said = saidIn(bench);
  try {
    const daemon = await daemonOn(hive, plain, bench.hive, said.daemon);
    try {
      const done = runOnce(setup, { env: plain, cwd: bench.workspace, limit: HIVE_LIMIT_MS, said: said.commands });
      fs.appendFileSync(said.commands, done.out);
      if (done.code !== 0) throw new Error(`hive setup claude ended with ${done.code}`);
    } finally {
      await daemon.stop();
    }
  } finally {
    // The step of the session searches them before any of it reaches out/.
    countSaid([[`the bench's ${SAID.commands}`, said.commands], [`the bench's ${SAID.daemon}`, said.daemon]]);
  }
  /** @type {Installed} */
  const handed = { release, system: systemOf(process.platform), harness, hive, pty: built("hive-pty") };
  fs.writeFileSync(path.join(bench.root, "bench.json"), `${JSON.stringify(handed, null, 2)}\n`);
  process.stdout.write(`the bench is ready: ${path.basename(harness.program)} ${release} for ${handed.system}\n`);
  return 0;
}

/** The text of a file, or nothing where it is not there. */
const textOf = (/** @type {string} */ file) => {
  try {
    return fs.readFileSync(file, "utf8");
  } catch {
    return "";
  }
};

/**
 * Writes a file of `out/`, the one folder of the bench that leaves the job, in a step that holds
 * no key: what it writes is the canary's own, or made of what the step of the session searched.
 * @param {import("./bench.mjs").Bench} bench
 * @param {string} name
 * @param {unknown} value
 */
function put(bench, name, value) {
  fs.writeFileSync(path.join(bench.out, name), jsonOf(value));
}

/** A value as the text of a file of `out/`. */
const jsonOf = (/** @type {unknown} */ value) => `${JSON.stringify(value, null, 2)}\n`;

/**
 * What a session leaves in `out/session.json` of its bench, for the steps after it and the job
 * `report`: the release, the system, the day of its start in UTC and the day on which it ended,
 * which differ for a session that ran over midnight and which the smoke then leaves out, how it
 * ended, the cost that the
 * status line reported last, in micro-dollars, Hive's check of its transcripts, null where the
 * check did not run, the cost that Hive filed, null where Hive gave none, and how Hive's commands
 * under the recorder ended, its hooks and its status line ([`callsOf`]). Beside it,
 * `out/cost.json` holds Hive's totals of the project, which the smoke sums by day.
 * @typedef {{ release: string, system: string, day: string, endDay: string, ending: import("./session.mjs").Ending,
 *   statusLine: number | null, check: { passed: boolean, unknown: { shape: string, count: number }[] } | null,
 *   cost: { money: number, unpriced: boolean, elsewhere: number, requests: number } | null,
 *   calls: ReturnType<typeof callsOf> | null }} SessionOut
 */

/**
 * The cost table of the bench's Hive by project from a day, bounded. A failure names what failed
 * in the canary's own words, and quotes no word of Hive's answer, since the step of the session
 * prints it.
 * @param {{ port: number, token: string }} daemon
 * @param {string} day
 * @returns {Promise<unknown>}
 */
export async function costTable(daemon, day) {
  const asked = commands({ hive: "", profile: "", port: daemon.port, workspace: "", transcripts: "" }).cost(day);
  const answer = await fetch(`http://127.0.0.1:${daemon.port}${asked}`, { headers: { authorization: `Bearer ${daemon.token}`, accept: "application/json" }, signal: AbortSignal.timeout(COST_LIMIT_MS) });
  if (!answer.ok) throw new Error(`Hive answered GET /v1/cost with ${answer.status}`);
  try {
    return await answer.json();
  } catch {
    throw new Error("Hive answered GET /v1/cost with no JSON");
  }
}

/**
 * Hive's cost once it has stayed the same for `SETTLE.quiet` with a request in it, or the last
 * that Hive gave within `most`, or null where it gave none.
 * @param {{ port: number, token: string }} daemon
 * @param {string} day
 * @param {number} most milliseconds
 * @returns {Promise<ReturnType<typeof costOf> | null>}
 */
async function settled(daemon, day, most) {
  const until = CLOCK.now() + most;
  /** @type {ReturnType<typeof costOf> | null} */
  let last = null;
  let since = CLOCK.now();
  for (;;) {
    try {
      const cost = costOf(await costTable(daemon, day));
      if (JSON.stringify(cost) !== JSON.stringify(last)) [last, since] = [cost, CLOCK.now()];
    } catch (error) {
      process.stdout.write(`Hive's cost was not read: ${error instanceof Error ? error.message : "no reason given"}\n`);
    }
    if ((last !== null && last.requests > 0 && CLOCK.now() - since >= SETTLE.quiet) || CLOCK.now() >= until) return last;
    await CLOCK.after(SETTLE.every);
  }
}

/** A letter, a mark on one, a digit, or a half of a pair of a letter beyond the first plane. */
const IN_WORD = /^[\p{L}\p{M}\p{N}\p{Cs}]$/u;

/**
 * Whether a word may end between two letters of a program. It does where either is no letter and no digit.
 * The program of the harness also stores its texts one behind another with nothing between them, so a
 * capital behind a small letter starts a text there too. Where another letter does, that is not seen, and
 * the text counts as cut.
 */
const parted = (/** @type {string} */ before, /** @type {string} */ after) => !IN_WORD.test(before) || !IN_WORD.test(after) || (/^\p{Ll}$/u.test(before) && /^\p{Lu}$/u.test(after));

/**
 * The letters of a program beside a place in it, "" where there is none: the one that ends at `from`, and
 * the one that starts at `until`. A byte that is no letter of UTF-8 is read as one of Latin-1.
 * @param {Buffer} bytes
 * @param {number} from
 * @param {number} until
 * @param {"utf8" | "utf16le"} form
 * @returns {[string, string]}
 */
const beside = (bytes, from, until, form) => {
  if (form === "utf16le") return [from >= 2 ? bytes.toString(form, from - 2, from) : "", bytes.toString(form, until, until + 2)];
  let start = Math.max(0, from - 1);
  while (start > 0 && from - start < 4 && (bytes[start] & 0xc0) === 0x80) start -= 1;
  const letter = (/** @type {string | undefined} */ read, /** @type {number | undefined} */ byte) => (read === "\ufffd" && byte !== undefined ? String.fromCharCode(byte) : (read ?? ""));
  return [letter([...bytes.toString(form, start, from)].at(-1), bytes[from - 1]), letter([...bytes.toString(form, until, until + 4)][0], bytes[until])];
};

/**
 * Whether a program holds a text word for word, as the registry gives it to everyone: what a session may name of a
 * screen is asked here (`Seen` of `session.mjs`). The files are those of the command of the harness, its
 * program and what else of it is a file, and are read once, when the first text is asked for. A
 * file that does not read holds nothing. The text stands there in whole words ([`parted`]): what only ends or
 * starts a longer word of the program may be a piece of a name on the screen, and is not the program's.
 * @param {import("./hive.mjs").Command} command
 * @returns {(words: string) => boolean}
 */
export function wordsOf(command) {
  /** @type {Buffer[] | null} */
  let held = null;
  return (words) => {
    held ??= [command.program, ...command.args].flatMap((file) => {
      try {
        return [fs.readFileSync(file)];
      } catch {
        return [];
      }
    });
    // A program holds a text as bytes or, where a letter of it asks for more, as pairs of bytes.
    const [first, last] = [[...words][0], [...words].at(-1)];
    if (first === undefined || last === undefined) return false;
    return held.some((bytes) =>
      /** @type {const} */ (["utf8", "utf16le"]).some((form) => {
        const asked = Buffer.from(words, form);
        for (let at = bytes.indexOf(asked); at >= 0; at = bytes.indexOf(asked, at + 1)) {
          const [before, after] = beside(bytes, at, at + asked.length, form);
          if (parted(before, first) && parted(last, after)) return true;
        }
        return false;
      }),
    );
  };
}

/**
 * A line of the log that the forge shows on the page of the run as well, as an error or a warning.
 * @param {"error" | "warning"} level
 * @param {string} text
 * @returns {string}
 */
export const annotation = (level, text) => `::${level} title=The canary::${text.replace(/%/g, "%25").replace(/\r/g, "%0D").replace(/\n/g, "%0A")}\n`;

/**
 * Why a session that ended measured nothing, in the canary's own words, or null where it measured
 * something: it did not run its script, the provider refused a request of it, or it ran its script, or reached its cap, and Hive counted no request, or gave no figure.
 * The step of the session fails for each of them, so that no night without a measurement is a green
 * job. The steps after it and the job `report` run all the same, and keep the one ticket of the
 * finding. A session that Hive measured up to its cap is no such night: its ticket is that of the cap. One that
 * found the key fails by itself.
 * Hive counts a request that the harness reported, and where it has none it files the harness's own
 * figure of the money, so money alone is no measurement either.
 * @param {Pick<SessionOut, "ending" | "cost">} out
 * @returns {string | null}
 */
export function nothingMeasured({ ending, cost }) {
  if (ending.ended === "bound" || ending.ended === "still" || ending.ended === "harness") {
    const awaited = ending.awaited === null ? "" : `, waiting for the point ${ending.awaited} of the hooks`;
    return `the session did not run its script: it ended by ${ending.ended} at the step ${ending.step}${awaited}${ending.screen ? `. The screen showed ${screenWords(ending.screen)}` : ""}`;
  }
  if (ending.ended === "refused") return `${refusalWords(ending.refusal)} The session ended there, at the step ${ending.step}`;
  if (ending.ended !== "script" && ending.ended !== "cap") return null;
  const did = ending.ended === "cap" ? "the guard ended the session at its cap" : "the session ran its script";
  if (cost === null) return `${did}, and Hive gave no figure for it`;
  if (cost.requests > 0) return null;
  return `${did}, and Hive counted no request of it${cost.money > 0 ? ", though the harness reported a cost" : ""}`;
}

/**
 * The attempt of the run, from the variable that the forge sets, 1 where it names none.
 * @param {Record<string, string | undefined>} env
 * @returns {number}
 */
export function attemptOf(env) {
  const attempt = Number(env.GITHUB_RUN_ATTEMPT ?? "1");
  return Number.isInteger(attempt) && attempt >= 1 ? attempt : 1;
}

/**
 * Searches the recording of a bench for the key, once the session has ended: a recording that holds
 * the key is removed, and one that holds none is moved to the folder `searched`, which alone the
 * scrub reads. The recording is first moved out of the way of the recorder, so that a hook of the
 * harness that ends late writes into no folder that is searched or read. A search that throws, or a
 * move or a removal that fails, leaves no folder `searched`, so that nothing of a recording that
 * was not searched to its end reaches the scrub.
 * @param {import("./bench.mjs").Bench} bench
 * @param {string} key
 * @returns {{ removed: boolean, holding: string[] }}
 */
export function searched(bench, key) {
  if (!fs.existsSync(bench.recording)) return { removed: false, holding: [] };
  const searching = path.join(bench.root, "searching");
  fs.rmSync(searching, { recursive: true, force: true });
  fs.renameSync(bench.recording, searching);
  const cleared = clearedOfKey(searching, key);
  if (!cleared.removed) fs.renameSync(searching, bench.searched);
  return cleared;
}

/**
 * `session`: one session of the harness under the guard, recorded, with Hive's daemon running
 * beside it. It holds the key, which goes to the harness alone, and before it ends, once the
 * daemon has ended, it searches the recording for the key, removes a recording that holds it, and
 * moves one that holds none to `searched` ([`searched`]); and it searches what Hive printed, and
 * writes into `out/` only what holds no key ([`searchedSaid`]), whatever else failed. It writes
 * `out/session.json` and `out/cost.json` the same way ([`keptOut`]): a `session.json` that would
 * hold the key is written without what Hive's check and its commands named. A key found anywhere
 * ends the session as `key`, and the step fails once it has written `out/session.json`. Where the
 * daemon did not end even when ended by force, or the pseudo-terminal of the harness ended only so,
 * by a signal that the canary did not send, with a code of `hive-pty` that says that what it started
 * may still run, or not at all, the step searches none of what may still be written, the daemon's file or the
 * recording, and lets go what did not end: nothing of it reaches `out/` or `searched`, the step
 * says so, and it fails with no `out/session.json`. On a re-run of a night it starts nothing, and
 * says so in `out/session.json`. The step fails as well where the session measured nothing
 * ([`nothingMeasured`]), once it has written what it found.
 * @param {string} root
 * @param {Record<string, string | undefined>} env
 * @param {Record<string, string>} given what a test gives every process of the bench
 * @param {Ends} ends what a test gives in place of the ends by force and their bounds
 * @returns {Promise<number>}
 */
async function session(root, env, given, ends) {
  const { bench, installed } = benchOf(root);
  const day = new Date(CLOCK.now()).toISOString().slice(0, 10);
  const attempt = attemptOf(env);
  if (attempt > 1) {
    /** @type {SessionOut} */
    const none = { release: installed.release, system: installed.system, day, endDay: day, ending: { ended: "re-run", step: null, awaited: null, code: null }, statusLine: null, check: null, cost: null, calls: null };
    put(bench, "session.json", none);
    process.stdout.write(`this is attempt ${attempt} of the run, a re-run of a night, and it starts no session: the night's cap is spent once, and a run by hand holds a cap of its own\n`);
    return 0;
  }
  const key = keyOf(env);
  const cap = Number(env.CAP);
  if (!Number.isInteger(cap) || cap <= 0 || cap > SESSION_CAP) throw new Error(`CAP names no cap of a session of at most ${SESSION_CAP} micro-dollars`);
  // A folder that an earlier session left is no recording of this one, and the findings that it
  // left in out/ are none of this one's.
  fs.rmSync(bench.searched, { recursive: true, force: true });
  for (const name of ["session.json", "cost.json"]) fs.rmSync(path.join(bench.out, name), { force: true });
  /** @type {Awaited<ReturnType<typeof recorded>> | null} */
  let found = null;
  /** @type {number | null} */
  let statusLine = null;
  let keyed = false;
  /**
   * The files and folders that a process which the step did not see end may still write.
   * @type {Set<string>}
   */
  const loose = new Set();
  try {
    // The daemon and the harness have ended when this returns; where it throws, what they may
    // still write is named in loose, so that the search reads nothing that they write after it.
    found = await recorded(bench, installed, env, key, cap, day, { given, ends, loose });
  } finally {
    try {
      if (loose.has(bench.recording)) {
        process.stdout.write("the recording is not searched: the harness and its hooks, which write it, were not seen to end, since their pseudo-terminal was ended by force or by a signal, ended with a code that says so, or did not end at all, so nothing of it is moved to searched, and the scrub reads none of it\n");
      } else {
        statusLine = statusLineCost(textOf(path.join(bench.recording, "status-line.jsonl")));
        const cleared = searched(bench, key);
        if (cleared.removed) {
          keyed = true;
          process.stdout.write(`the recording held the key in ${cleared.holding.join(", ")}, and is removed\n`);
        }
      }
    } finally {
      // What Hive printed reaches out/ only through this search, whatever else failed.
      const held = searchedSaid(bench, key, loose);
      if (held.length > 0) {
        keyed = true;
        process.stdout.write(`${held.join(" and ")} of the bench held the key, and nothing of ${held.length === 1 ? "it" : "them"} is in out/\n`);
      }
      if (loose.has(saidIn(bench).daemon)) process.stdout.write(`${SAID.daemon} of the bench is not searched: Hive's daemon, which writes it, did not end even when ended by force, so nothing of it is in out/\n`);
      countSaid([SAID.commands, SAID.daemon].map((name) => [`out/${name}`, path.join(bench.out, name)]));
    }
  }
  const { check, cost } = found;
  // The day on which the session's last request may have been made: after Hive's cost settled.
  const endDay = new Date(CLOCK.now()).toISOString().slice(0, 10);
  /** @type {SessionOut} */
  const out = { release: installed.release, system: installed.system, day, endDay, ending: keyed ? { ...found.ending, ended: "key" } : found.ending, statusLine, check, cost: cost && { money: cost.money, unpriced: cost.unpriced, elsewhere: cost.elsewhere, requests: cost.requests }, calls: callsOf(textOf(bench.calls)) };
  if (!keptOut(bench, "session.json", Buffer.from(jsonOf(out)), key)) {
    // Hive's check and its commands under the recorder are what of it Hive or the harness named.
    keyed = true;
    out.ending = { ...out.ending, ended: "key" };
    [out.check, out.calls] = [null, null];
    if (!keptOut(bench, "session.json", Buffer.from(jsonOf(out)), key)) throw new Error("out/session.json held the key without what Hive's check and its commands named, and is not written");
    process.stdout.write("out/session.json held the key in what Hive's check or its commands named, and is written without them\n");
  }
  if (cost && !keptOut(bench, "cost.json", Buffer.from(jsonOf({ money: cost.totals.money, input: cost.totals.input, output: cost.totals.output, cacheRead: cost.totals.cacheRead, cacheWrite: cost.totals.cacheWrite, requests: cost.requests })), key)) {
    throw new Error("out/cost.json held the key, and is not written");
  }
  process.stdout.write(`the session ended: ${out.ending.ended}${out.ending.step ? ` at ${out.ending.step}` : ""}\n`);
  if (keyed) process.stdout.write("the step fails: the key was found where the session step searched for it, and nothing that held it is in out/\n");
  const nothing = nothingMeasured(out);
  if (nothing !== null) process.stdout.write(annotation("error", nothing));
  if (out.ending.ended === "cap") process.stdout.write(annotation("warning", "the guard ended the session at its cap, before its script ended"));
  return keyed || nothing !== null ? 1 : 0;
}

/**
 * The session of the step `session`, with Hive's daemon beside it, the relay of telemetry, and the
 * copy of the transcript into the recording; after it, Hive's import and check of the transcripts
 * of the profile, and the cost that Hive filed once it settles.
 * @param {import("./bench.mjs").Bench} bench
 * @param {Installed} installed
 * @param {Record<string, string | undefined>} env
 * @param {string} key
 * @param {number} cap
 * @param {string} day
 * @param {{ given: Record<string, string>, ends: Ends, loose: Set<string> }} how what a test gives
 *   every process of the bench, and in place of the ends by force; and the files and folders that a
 *   process which the step did not see end may still write, which the daemon and the session add to
 * @returns {Promise<{ ending: import("./session.mjs").Ending, check: ReturnType<typeof checkOf> | null, cost: ReturnType<typeof costOf> | null }>}
 */
async function recorded(bench, installed, env, key, cap, day, how) {
  const { given, ends, loose } = how;
  const plain = { ...environment(env, bench, { harness: false }), ...given };
  const status = path.join(bench.recording, "status-line.jsonl");
  const said = saidIn(bench);
  const daemon = await daemonOn(installed.hive, plain, bench.hive, said.daemon, { end: ends.daemon, force: ends.force, loose });
  /** @type {import("./session.mjs").Ending} */
  let ending;
  try {
    const setup = JSON.parse(fs.readFileSync(path.join(bench.profile, "settings.json"), "utf8"));
    const endpoint = setup?.env?.OTEL_EXPORTER_OTLP_LOGS_ENDPOINT;
    const relay = typeof endpoint === "string" ? await telemetryRelay({ file: path.join(bench.recording, "telemetry.jsonl"), forward: endpoint }) : null;
    try {
      const files = { settings: path.join(bench.harness, "settings.json"), mcp: path.join(bench.harness, "mcp.json") };
      fs.writeFileSync(files.settings, `${JSON.stringify(wrapped(setup, { node: process.execPath, recorder: RECORDER, recording: bench.recording, calls: bench.calls, relay: relay?.port ?? 0 }), null, 2)}\n`);
      fs.writeFileSync(files.mcp, '{ "mcpServers": {} }\n');
      fs.writeFileSync(path.join(bench.recording, "recording.json"), recordingFile(installed.release, installed.system, relay ? SURFACES : SURFACES.filter((surface) => surface !== "telemetry")));
      // Hive's figure is all that it filed, under any project, since the cap holds what the
      // session spent wherever Hive filed it. It is asked for beside the session, one question at
      // a time, so that a slow answer holds up no screen, and the guard reads the last answer;
      // a question that fails leaves it as it was, since a cost only rises.
      /** @type {number | null} */
      let filed = null;
      /** @type {Promise<void> | null} */
      let asking = null;
      const read = async () => {
        asking ??= costTable(daemon, day)
          .then((table) => {
            const cost = costOf(table);
            filed = cost.money + cost.elsewhere;
          })
          .catch(() => {})
          .finally(() => (asking = null));
        return { statusLine: statusLineCost(textOf(status)), hive: filed };
      };
      ending = await run({ pty: installed.pty, harness: installed.harness.program, args: [...installed.harness.args, ...flags(files)], cwd: bench.workspace, env: { ...environment(env, bench, { harness: true, key }), ...given }, recording: bench.recording, cap, read, prompts: prompts({ file: READ_FILE, second: COUNTED_FILE }), clock: CLOCK, bounds: ends.session, own: wordsOf(installed.harness), force: ends.force, loose });
    } finally {
      await relay?.close();
    }
    const id = sessionOf(textOf(path.join(bench.recording, "hooks.jsonl")));
    if (id !== null) {
      try {
        fs.copyFileSync(path.join(bench.profile, ...transcriptOf(filesUnder(bench.profile), id).split("/")), path.join(bench.recording, "transcript.jsonl"));
      } catch (error) {
        process.stdout.write(`the transcript of the session was not copied: ${error instanceof Error ? error.message : "no reason given"}\n`);
      }
    }
    const transcripts = path.join(bench.profile, "projects");
    const hive = commands({ hive: installed.hive.program, profile: bench.profile, port: daemon.port, workspace: bench.workspace, transcripts });
    /** @type {ReturnType<typeof checkOf> | null} */
    let check = null;
    if (fs.existsSync(transcripts)) {
      const imported = runOnce(underHive(installed.hive, hive.transcripts), { env: plain, cwd: bench.workspace, limit: HIVE_LIMIT_MS, said: said.commands });
      fs.appendFileSync(said.commands, imported.out);
      if (imported.code !== 0) process.stdout.write(`hive import transcripts ended with ${imported.code}\n`);
      const checked = runOnce(underHive(installed.hive, hive.check), { env: plain, cwd: bench.workspace, limit: HIVE_LIMIT_MS, said: said.commands });
      check = checkOf(checked.out, checked.code);
      // The census as the canary parsed it, in counts: no word that the check printed.
      process.stdout.write(`Hive's check of the transcripts ${check.passed ? "passed" : "did not pass"}: ${check.unknown.length} shapes that it does not know, over ${check.unknown.reduce((sum, one) => sum + one.count, 0)} lines\n`);
    }
    return { ending, check, cost: await settled(daemon, day, costWait(ending, statusLineCost(textOf(status)))) };
  } finally {
    await daemon.stop();
  }
}

/**
 * `scrub`: the fixture of the night, which the adapter's own test makes from the recording and
 * checks, into `out/fixture` where the test passed. It reads the folder `searched` alone, the
 * recording that the step of the session searched for the key and found clean: where that step did
 * not end its search, there is nothing to scrub. The test is a build of ours and no process of the
 * bench, so it runs with the home of the runner, and without the variables of the harness, of
 * telemetry and of Hive but the two that name its folders.
 * @param {string} root
 * @param {Record<string, string | undefined>} env
 * @returns {Promise<number>}
 */
async function scrubbed(root, env) {
  const { bench } = benchOf(root);
  if (!fs.existsSync(path.join(bench.searched, "recording.json"))) {
    put(bench, "scrub.json", { passed: false, why: "no searched recording" });
    process.stdout.write("there is no recording that the step of the session searched for the key and found clean, so nothing is scrubbed\n");
    return 0;
  }
  const { command, env: named } = scrub({ cargo: "cargo", recording: bench.searched, fixture: bench.fixture });
  /** @type {Record<string, string>} */
  const kept = {};
  for (const [name, value] of Object.entries(env)) if (value !== undefined && !DROPPED.test(name)) kept[name] = value;
  const done = runOnce(command, { env: { ...kept, ...named }, cwd: CHECKOUT, limit: SCRUB_LIMIT_MS });
  process.stdout.write(done.out);
  const passed = done.code === 0 && fs.existsSync(bench.fixture);
  if (passed) fs.cpSync(bench.fixture, path.join(bench.out, "fixture"), { recursive: true });
  put(bench, "scrub.json", passed ? { passed } : { passed, why: `the adapter's test ended with ${done.code}` });
  return 0;
}

/**
 * What a test gives the launched steps in place of the programs, Hive and the install of the release, and
 * of how the bench looks for the folders above it.
 * @typedef {{ hive: import("./hive.mjs").Command, look: import("./bench.mjs").Look, install: (bench: import("./bench.mjs").Bench, release: string) => void }} Programs
 */

/** Installs a release into the bench, with its program under the name by which Hive finds it, in `harness/bin`. */
function harnessInto(/** @type {import("./bench.mjs").Bench} */ bench, /** @type {string} */ release, /** @type {Record<string, string>} */ env) {
  const installed = runOnce(npmInstall({ node: process.execPath, platform: process.platform, arch: process.arch, harness: bench.harness, release }), { env, cwd: bench.harness, limit: INSTALL_LIMIT_MS });
  process.stdout.write(installed.out);
  if (installed.code !== 0) throw new Error(`npm ended with ${installed.code}`);
  const folder = path.join(bench.harness, "node_modules", ...platformPackage(process.platform, process.arch).split("/"));
  const program = path.join(folder, ...binaryIn(filesUnder(folder), process.platform).split("/"));
  fs.mkdirSync(path.join(bench.harness, "bin"));
  fs.linkSync(program, path.join(bench.harness, "bin", path.basename(program).toLowerCase()));
}

/**
 * `launched`: the launched steps (`launched.mjs`) on a bench and under a daemon of their own, and what they
 * found in `out/launched.json`, in the canary's own words. It ends with 0 whatever they found, with a warning
 * of the run for a finding, and what Hive printed stays on the runner: the log holds a count of its lines.
 * Hive is asked first whether steer is on, and where it is off nothing is installed.
 * @param {string} root
 * @param {Record<string, string | undefined>} env
 * @param {{ root: string, given?: Record<string, string>, ends?: Ends, programs?: Programs, bounds?: Partial<typeof import("./launched.mjs").BOUNDS> }} io
 * @returns {Promise<number>}
 */
async function launchedNight(root, env, io) {
  const day = new Date(CLOCK.now()).toISOString().slice(0, 10);
  const release = testedOf(fs.readFileSync(path.join(io.root, TESTED_FILE), "utf8")).at(-1)?.version ?? "";
  const made = benchAt(root, env.RUNNER_TEMP || os.tmpdir(), io.programs?.look ?? { exists: (p) => fs.existsSync(p), real: (p) => fs.realpathSync.native(p) });
  // Hive launches in the default profile of the home that it runs in, and that home is the bench's own.
  const bench = { ...made, profile: defaultProfile(made) };
  for (const folder of [bench.root, bench.workspace, bench.home, bench.profile, path.join(bench.profile, "projects"), bench.hive, bench.harness, bench.out]) fs.mkdirSync(folder, { recursive: true });
  const attempt = attemptOf(env);
  const found = attempt > 1 ? notRun(`this is attempt ${attempt} of the run, a re-run of a night, so the launched steps did not run`) : await launchedOn(bench, release, day, env, io);
  put(bench, LAUNCHED_FILE, { release, system: systemOf(process.platform), day, ...found });
  const said = saidIn(bench);
  countSaid([[`the bench's ${SAID.commands}`, said.commands], [`the bench's ${SAID.daemon}`, said.daemon]]);
  for (const line of linesOf(found)) process.stdout.write(`${line}\n`);
  if (isFinding(found)) process.stdout.write(annotation("warning", `a launched step on Claude Code ${release} did not go as it has to: ${linesOf(found).filter((line) => !line.endsWith("as it has to be")).join("; ")}`));
  return 0;
}

/**
 * What looks at the processes that Hive names, and ends one of them, always by its id and its start together.
 * @param {(command: import("./hive.mjs").Command, given?: Record<string, string>) => { out: string }} asked runs a command of the system
 */
export function named(asked) {
  const running = (/** @type {import("./processes.mjs").Known[]} */ known) => {
    const ids = [process.pid, ...known.map(({ id }) => id)];
    const now = process.platform === "linux" ? new Map(ids.map((id) => [id, startInStat(read(`/proc/${id}/stat`) ?? "")])) : startsIn(process.platform, asked(starts(process.platform, ids), { LC_ALL: "C", TZ: "UTC" }).out);
    return runningOf(process.platform, known, now, process.pid);
  };
  const end = (/** @type {import("./processes.mjs").Known} */ one) => {
    if (process.platform === "win32") return void asked(ending(one));
    try {
      if (running([one]).length > 0) process.kill(one.id, "SIGKILL");
    } catch {
      // It ended by itself, or does not end: the next look at the processes says which.
    }
  };
  return { running, end };
}

/**
 * The launched steps on a bench that is made: the daemon, the question whether steer is on, the release and
 * Hive's setup, and the steps. What fails before a launch is a finding, and never throws.
 * @param {import("./bench.mjs").Bench} bench
 * @param {string} release
 * @param {string} day
 * @param {Record<string, string | undefined>} env
 * @param {Parameters<typeof launchedNight>[2]} io
 * @returns {Promise<import("./launched.mjs").Launched>}
 */
async function launchedOn(bench, release, day, env, io) {
  const said = saidIn(bench);
  const workspace = fs.realpathSync.native(bench.workspace);
  const hive = io.programs?.hive ?? built("hive");
  const plain = { ...environment(env, bench, { harness: false }), DISABLE_AUTOUPDATER: "1", ...io.given };
  const name = Object.keys(plain).find((one) => one.toUpperCase() === "PATH") ?? "PATH";
  plain[name] = [path.join(bench.harness, "bin"), plain[name]].filter(Boolean).join(path.delimiter);
  const ask = async (/** @type {{ port: number, token: string }} */ daemon, /** @type {string} */ at) => {
    const answer = await fetch(`http://127.0.0.1:${daemon.port}${at}`, { headers: { authorization: `Bearer ${daemon.token}`, accept: "application/json" }, signal: AbortSignal.timeout(io.ends?.ask ?? COST_LIMIT_MS) });
    return { status: answer.status, body: answer.ok ? await answer.json() : null };
  };
  const hived = (/** @type {string[]} */ words) => {
    const ran = runOnce(underHive(hive, { program: hive.program, args: words }), { env: plain, cwd: bench.workspace, limit: HIVE_LIMIT_MS, said: said.commands });
    fs.appendFileSync(said.commands, ran.out);
    return ran;
  };
  const asked = (/** @type {import("./hive.mjs").Command} */ command, given = {}) => runOnce(command, { env: { ...plain, ...given }, limit: HIVE_LIMIT_MS, said: said.commands });
  const listed = () => {
    const ran = asked(listing(process.platform));
    if (ran.code !== 0) throw new Error("the processes of the system were not listed");
    return naming(ran.out, [bench.root, fs.realpathSync.native(bench.root)], process.pid);
  };
  /** @type {Awaited<ReturnType<typeof daemonOn>> | null} */
  let daemon = null;
  let doing = "Hive's daemon did not start or answer";
  /** @type {import("./launched.mjs").Launched} */
  let found;
  try {
    for (const file of homeFiles(workspace, bench.profile)) {
      const at = path.join(bench.hive, ...file.path.split("/"));
      fs.mkdirSync(path.dirname(at), { recursive: true });
      fs.writeFileSync(at, file.text);
    }
    daemon = await daemonOn(hive, plain, bench.hive, said.daemon, { end: io.ends?.daemon, force: io.ends?.force });
    const steer = steerOf((await ask(daemon, "/daemon/steer")).body);
    if (steer.stands !== "on") {
      found = steer.stands === "off" ? notRun(STEER_OFF) : unready(steer.why);
    } else {
      // A daemon looks for the harness with the path that it started with, so the next one starts once it is there.
      await daemon.stop();
      daemon = null;
      doing = `Claude Code ${release} was not installed`;
      (io.programs?.install ?? ((at, version) => harnessInto(at, version, plain)))(bench, release);
      doing = "Hive's daemon did not start or answer";
      const serves = (daemon = await daemonOn(hive, plain, bench.hive, said.daemon, { end: io.ends?.daemon, force: io.ends?.force }));
      doing = "hive setup claude did not end with 0";
      const setup = ["setup", "claude", "--config-dir", bench.profile];
      if (hived(setup).code !== 0) throw new Error(doing);
      doing = "hive import transcripts did not end with 0";
      if (hived(["import", "transcripts", path.join(bench.profile, "projects"), "--no-wait"]).code !== 0) throw new Error(doing);
      found = await launched({
        ask: (at) => ask(serves, at),
        run: hived,
        recorded: () => recordedIn(bench.hive),
        ...named(asked),
        naming: listed,
        was: true,
        transcript: (id) => transcriptLines(bench.profile, id),
        written: () => {
          const at = path.join(bench.workspace, ...WRITTEN.file.split("/"));
          return fs.existsSync(at) ? fs.readFileSync(at, "utf8") : null;
        },
        workspace,
        day,
        clock: CLOCK,
        bounds: io.bounds,
      });
    }
  } catch {
    found = unready(doing);
  }
  try {
    await daemon?.stop();
  } catch {
    // The daemon is let go, and the runner ends with the job: what the steps found stands.
    process.stdout.write("Hive's daemon did not end, and is let go\n");
  }
  return found;
}

/** The text of a file, or null where it does not read. */
function read(/** @type {string} */ file) {
  try {
    return fs.readFileSync(file, "utf8");
  } catch {
    return null;
  }
}

/** The processes that Hive's records of the sessions of a home name now (`processes.mjs`): the numbers alone leave the two files. */
function recordedIn(/** @type {string} */ home) {
  const folder = path.join(home, RECORDS.folder);
  const sessions = fs.existsSync(folder) ? fs.readdirSync(folder) : [];
  return sessions.flatMap((one) => knownOf(read(path.join(folder, one, RECORDS.keeper)), read(path.join(folder, one, RECORDS.tree))));
}

/** The lines of the harness's own file of a session in a profile, without one that is half written, or none where there is no one file. */
function transcriptLines(/** @type {string} */ profile, /** @type {string} */ id) {
  /** @type {string} */
  let text;
  try {
    text = fs.readFileSync(path.join(profile, ...transcriptOf(filesUnder(profile), id).split("/")), "utf8");
  } catch {
    return [];
  }
  return text.split("\n").flatMap((line) => {
    try {
      return [JSON.parse(line)];
    } catch {
      return [];
    }
  });
}

/**
 * Runs one command of the canary.
 * @param {string[]} argv
 * @param {Record<string, string | undefined>} env
 * @param {{ fetch: typeof fetch, root: string, given?: Record<string, string>, ends?: Ends, programs?: Programs, bounds?: Partial<typeof import("./launched.mjs").BOUNDS> }} [io] what
 *   a test gives in place of the network and the checkout, the variables that it gives every process
 *   of a bench beside those of `environment`, for its stand-ins, and what it gives in place of the
 *   ends by force ([`Ends`]); a run of the workflow gives none
 * @returns {Promise<number>}
 */
export async function main(argv, env, io = { fetch: globalThis.fetch, root: CHECKOUT }) {
  const [command, ...words] = argv;
  const one = () => {
    if (words.length !== 1) throw new Error(`${command} takes one folder`);
    return words[0];
  };
  try {
    switch (command) {
      case "plan":
        if (words.length !== 0) throw new Error("plan takes no word");
        return await planNight(env, io);
      case "install":
        return await install(one(), env);
      case "session":
        return await session(one(), env, io.given ?? {}, io.ends ?? {});
      case "scrub":
        return await scrubbed(one(), env);
      case "shapes": {
        const { bench, installed } = benchOf(one());
        return shapesStep({ bench, installed, standing: env.STANDING ?? "", root: io.root });
      }
      case "provider":
        return await providerStep(one(), env, { today: new Date(CLOCK.now()).toISOString().slice(0, 10), fetch: (url, init) => io.fetch(url, { ...init, signal: AbortSignal.timeout(ASK_LIMIT_MS) }) });
      case "report":
        return await reportStep(one(), env, { root: io.root, night: new Date(CLOCK.now()).toISOString().slice(0, 10) });
      case "launched":
        return await launchedNight(one(), env, io);
      case "launched-report":
        return await launchedStep(one(), env, { root: io.root, night: new Date(CLOCK.now()).toISOString().slice(0, 10) });
      default:
        process.stderr.write(USAGE);
        return 2;
    }
  } catch (error) {
    process.stderr.write(`canary ${command}: ${error instanceof Error ? error.message : String(error)}\n`);
    return 1;
  }
}

if (isMain(import.meta.url)) process.exitCode = await main(process.argv.slice(2), process.env);
