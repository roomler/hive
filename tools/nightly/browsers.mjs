// Usage: node tools/nightly/browsers.mjs run --system <name> --night <date>
//
// The lane browsers of the night: the flows of the web UI in the three engines, Chromium, Firefox
// and WebKit, on Linux x86_64. Each change runs them in Chromium alone, on Linux and Windows, and
// in the merge queue on macOS (docs/testing.md); the night adds the two other engines, so that a
// panel that shows another figure in Firefox or WebKit than the API gives fails within a day.
//
// For each engine in turn it runs `just ui-ends <engine>`, which checks and builds the web UI,
// builds the mock of the API, holds the recorded answers of the Cockpit to it and runs every flow
// in that engine. The workflow installs the engines before, with `just ui-browsers <engine>`, into
// the folder that PLAYWRIGHT_BROWSERS_PATH names outside the checkout, and the libraries of the
// system that Firefox and WebKit need. An engine that fails does not stop the next one.
//
// It writes the result of the lane, in the form of lane.mjs, to nightly-out/browsers-<system>.json,
// with one failure for each engine whose flows failed, and ends with 1 where one failed. What each
// flow printed, and which test failed, is in the log of the run, which the ticket links. No flow
// reaches past the loopback, and none calls a model.
import { spawnSync } from "node:child_process";
import fs from "node:fs";
import path from "node:path";
import { isMain } from "../ci/main.mjs";
import { imageOf, OUT } from "./lane.mjs";
import { flagsOf } from "./plan.mjs";

/** The engines of the lane, in the order in which it runs them. */
export const ENGINES = ["chromium", "firefox", "webkit"];

/**
 * The command that runs the flows in an engine.
 * @param {string} engine
 */
export const commandOf = (engine) => ["just", "ui-ends", engine];

/**
 * The result of the lane on a system, from the code that the flows of each engine ended with.
 * @param {{ system: string, night: string, image?: string | null }} of
 * @param {{ engine: string, code: number | null }[]} runs
 */
export function resultOf({ system, night, image = null }, runs) {
  const failures = runs
    .filter((run) => run.code !== 0)
    .map((run) => `${system}: ${run.engine}: ${commandOf(run.engine).join(" ")} ended with ${run.code === null ? "a signal" : `code ${run.code}`}`);
  return { lane: "browsers", of: "browsers", system, night, image, passed: failures.length === 0, failures, flaky: [], reports: [] };
}

/**
 * Runs the flows in every engine and writes the result of the lane.
 * @param {{ system: string, night: string, image?: string | null, root: string }} how
 * @param {(argv: string[]) => number | null} [spawn] what runs a command, which a test replaces
 * @returns {boolean} whether the flows passed in every engine
 */
export function runLane(how, spawn = (argv) => spawnSync(argv[0], argv.slice(1), { cwd: how.root, stdio: "inherit" }).status) {
  if (!/^[a-z0-9_]+(-[a-z0-9_]+)+$/.test(how.system)) throw new Error(`a system is named as the matrix names it, as linux-x86_64, not ${JSON.stringify(how.system)}`);
  const runs = ENGINES.map((engine) => ({ engine, code: spawn(commandOf(engine)) }));
  const result = resultOf(how, runs);
  const out = path.join(how.root, OUT);
  fs.mkdirSync(out, { recursive: true });
  fs.writeFileSync(path.join(out, `browsers-${how.system}.json`), `${JSON.stringify(result, null, 2)}\n`);
  for (const failure of result.failures) process.stdout.write(`${failure}\n`);
  return result.passed;
}

if (isMain(import.meta.url)) {
  const [command, ...rest] = process.argv.slice(2);
  if (command !== "run") throw new Error("the command is run: node tools/nightly/browsers.mjs run --system <name> --night <date>");
  const flags = flagsOf(rest, ["system", "night"]);
  const passed = runLane({ system: flags.system ?? "", night: flags.night ?? "", image: imageOf(process.env), root: process.cwd() });
  process.exitCode = passed ? 0 : 1;
}
