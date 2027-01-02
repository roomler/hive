// How a test of the canary looks for a process that its stand-ins started, and ends one that they may have left:
// by its id and its start together, and by no id alone. The system gives the id of a process that ended to
// another program, Windows at once, so an id out of a log may be a program of the person by the time a test
// looks. A stand-in says its start beside its id ([`startOf`]). A test ends a process that it started itself by
// the handle that it holds. `processes.test.mjs` holds every file under `tools/` to this.
import { spawnSync } from "node:child_process";
import { ending } from "../processes.mjs";
import { startOf } from "./stand-in/start.mjs";

/** A process as a stand-in names it. @typedef {{ id: number, start: string }} One */

/** Whether the system knows a process of an id that this user may end. No signal is sent. */
const there = (/** @type {number} */ id) => {
  try {
    process.kill(id, 0);
    return true;
  } catch {
    return false;
  }
};

/**
 * Whether a process runs: one with its id and its start. Throws where a stand-in said no start of it, and where the
 * system does not say the start of one that is there, which is no end of it.
 * @param {One} one
 * @returns {boolean}
 */
export function runs(one) {
  if (!Number.isInteger(one.id) || one.id <= 0 || typeof one.start !== "string" || one.start === "") throw new Error("a test looks for a process by its id and its start: give the stand-in STAND_IN_STARTS=1");
  if (!there(one.id)) return false;
  try {
    return startOf(one.id) === one.start;
  } catch (error) {
    if (there(one.id)) throw error;
    return false;
  }
}

/**
 * Ends a process by force where it still runs, and no other one that has its id now. One that ends by itself before the
 * signal is taken as ended, and every other error is thrown. Windows holds the process before it looks at its start.
 * @param {One} one
 */
export function endIfRunning(one) {
  if (!runs(one)) return;
  if (process.platform === "win32") {
    const { program, args } = ending({ role: "harness", ...one });
    spawnSync(program, args, { stdio: "ignore", windowsHide: true, timeout: 60_000, killSignal: "SIGKILL" });
    return;
  }
  try {
    process.kill(one.id, "SIGKILL");
  } catch (error) {
    if (/** @type {NodeJS.ErrnoException} */ (error).code !== "ESRCH") throw error;
  }
}

/**
 * Waits until every process of the list has ended, within a bound, and gives those that still run.
 * @param {One[]} ones
 * @param {number} [bound]
 * @returns {Promise<One[]>}
 */
export async function endedAll(ones, bound = 60_000) {
  const until = Date.now() + bound;
  while (ones.some(runs) && Date.now() < until) await new Promise((done) => setTimeout(done, 100));
  return ones.filter(runs);
}
