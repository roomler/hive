// Hive on the bench: the commands that the canary runs, what it reads of Hive's answers, and the
// scrub of a recording by the adapter's own test (block B24, steps 1, 3 and 5).
//
// Every command runs with the environment of the bench (`bench.mjs`, [`environment`]), so
// Hive's home and the harness's profile are the bench's, and setup always names the profile with
// `--config-dir`: without it setup would take `CLAUDE_CONFIG_DIR`, or else the person's own.
//
// The scrub is the test `a_canary_recording_becomes_its_fixture` of the adapter
// (`crates/hive-claude/tests/fixtures.rs`, block B12's), which scrubs the recording with the
// adapter's rules, writes the fixture into a folder that does not exist yet, and runs the check of
// the test kit on it. The canary reads the fixture and nothing of the recording.

import { PROJECT as BENCH_PROJECT } from "./bench.mjs";

/** The project under which Hive files the cost of the canary: the name of the bench's project. */
export const PROJECT = "hive";

/** The variables that name the recording and the fixture to the adapter's test. */
export const SCRUB_VARIABLES = { recording: "HIVE_CANARY_RECORDING", fixture: "HIVE_CANARY_FIXTURE" };

/**
 * A command line: a program and its arguments, run without a shell.
 * @typedef {{ program: string, args: string[] }} Command
 */

/**
 * The commands of a night, in their order, for a bench.
 * @param {{ hive: string, profile: string, port: number, workspace: string, transcripts: string }} at
 * @returns {{ setup: Command, daemon: Command, transcripts: Command, check: Command, cost: (from: string) => string }}
 */
export function commands(at) {
  return {
    setup: { program: at.hive, args: ["setup", "claude", "--config-dir", at.profile] },
    daemon: { program: at.hive, args: ["daemon", "--until-stdin-ends"] },
    transcripts: { program: at.hive, args: ["import", "transcripts", at.transcripts, "--no-wait"] },
    check: { program: at.hive, args: ["import", "check", at.transcripts] },
    cost: (from) => `/v1/cost?by=project&from=${encodeURIComponent(from)}`,
  };
}

/**
 * Whether the arguments of setup name the profile of the bench, and nothing outside it. A setup
 * without `--config-dir` is refused before it starts.
 * @param {string[]} args
 * @param {string} profile
 * @returns {boolean}
 */
export function setupStaysOnTheBench(args, profile) {
  const at = args.indexOf("--config-dir");
  return at >= 0 && args[at + 1] === profile && args.filter((arg) => arg === "--config-dir").length === 1;
}

/**
 * The command that scrubs a recording into a fixture by the adapter's test, and its environment.
 * @param {{ cargo: string, recording: string, fixture: string }} at
 * @returns {{ command: Command, env: Record<string, string> }}
 */
export function scrub(at) {
  return {
    command: { program: at.cargo, args: ["test", "--locked", "--release", "-p", "hive-claude", "--test", "fixtures", "--", "--exact", "a_canary_recording_becomes_its_fixture"] },
    env: { [SCRUB_VARIABLES.recording]: at.recording, [SCRUB_VARIABLES.fixture]: at.fixture },
  };
}

/**
 * Hive's totals of the bench: the money in micro-dollars, the requests and the tokens by class,
 * the writes to the cache summed over their lifetimes.
 * @typedef {{ money: number, requests: number, input: number, output: number, cacheRead: number, cacheWrite: number }} Totals
 */

/** Whether a value is a count of the API: a whole number from 0. */
const isCount = (/** @type {unknown} */ value) => Number.isSafeInteger(value) && /** @type {number} */ (value) >= 0;

/**
 * The totals of one entry `amounts` of a cost table (`CostAmounts`).
 * @param {unknown} amounts
 * @param {string} where
 * @returns {Totals & { unpriced: number }}
 */
function totalsOf(amounts, where) {
  const a = /** @type {any} */ (amounts);
  const writes = a?.tokens?.cache_write;
  const counts = [a?.cost?.money, a?.cost?.unpriced, a?.requests, a?.tokens?.input, a?.tokens?.output, a?.tokens?.cache_read];
  if (!counts.every(isCount) || !Array.isArray(writes) || !writes.every((write) => isCount(write?.tokens))) throw new Error(`the answer of GET /v1/cost holds no amounts of a cost table in ${where}`);
  return {
    money: a.cost.money,
    unpriced: a.cost.unpriced,
    requests: a.requests,
    input: a.tokens.input,
    output: a.tokens.output,
    cacheRead: a.tokens.cache_read,
    cacheWrite: writes.reduce((sum, write) => sum + write.tokens, 0),
  };
}

/**
 * The cost that Hive filed, from the answer of `GET /v1/cost?by=project` (`CostTable`): the money
 * of the row of the bench's project in micro-dollars, whether any request of the table was not
 * priced, the money filed under any other project, which the canary's bench must leave at nothing,
 * and the totals of the project's row, which the smoke sums by day. A table without the project's
 * row filed nothing under it.
 * @param {unknown} table
 * @param {string} [project] the id of the bench's project
 * @returns {{ money: number, unpriced: boolean, elsewhere: number, requests: number, totals: Totals }}
 */
export function costOf(table, project = BENCH_PROJECT.id) {
  const t = /** @type {any} */ (table);
  if (!Array.isArray(t?.rows) || !Array.isArray(t?.by) || t.by.join(",") !== "project") throw new Error("the answer of GET /v1/cost is no cost table by project");
  const total = totalsOf(t.total, "its total");
  const rows = t.rows.filter((/** @type {any} */ row) => Array.isArray(row?.key) && row.key.length === 1 && row.key[0]?.by === "project" && row.key[0].project === project);
  if (rows.length > 1) throw new Error("the answer of GET /v1/cost holds the project of the bench in two rows");
  const { unpriced, ...totals } = rows.length === 1 ? totalsOf(rows[0].amounts, "the row of the project") : { money: 0, unpriced: 0, requests: 0, input: 0, output: 0, cacheRead: 0, cacheWrite: 0 };
  void unpriced;
  return { money: totals.money, unpriced: total.unpriced > 0, elsewhere: total.money - totals.money, requests: totals.requests, totals };
}

/** A line of the census of `hive import check`: what it does with a shape, the shape, its version and how many. */
const CENSUS = /^(read|passed|unknown) +(\S.*?) +(\S+) +(\d+)$/;

/** The line of the census that counts the lines that are no line at all. */
const NO_LINE = /^no line +(\d+)$/;

/**
 * The one form of a shape that the canary writes into a ticket, in a span of code, where no
 * mention, link or markup acts: a word of letters, digits and `_.:-`, and a second after `/`,
 * each of at most 64. `hive import check` prints its shapes in it.
 */
export const SHAPE_FORM = /^[A-Za-z0-9_.:-]{1,64}(\/[A-Za-z0-9_.:-]{1,64})?$/;

/** The canary's own label of the lines that are no line at all. */
export const NO_LINE_SHAPE = "no line";

/** The canary's own label of a shape that the check printed in another form than [`SHAPE_FORM`]. */
export const OTHER_FORM = "a shape of another form";

/**
 * What `hive import check` said of the transcripts of a session: the shapes that it does not know,
 * each with its count over every version, the lines that are no line at all under the label
 * `no line`, and whether it passed, which its code says. A shape of another form than
 * [`SHAPE_FORM`] is kept as [`OTHER_FORM`] alone, with the counts of all such, so that no text of a
 * transcript that the check printed reaches `out/` or a ticket. A line of another form is passed
 * over.
 * @param {string} printed
 * @param {number | null} code
 * @returns {{ passed: boolean, unknown: { shape: string, count: number }[] }}
 */
export function checkOf(printed, code) {
  /** @type {Map<string, number>} */
  const unknown = new Map();
  for (const line of printed.split("\n").map((one) => one.replace(/\r$/, "").trimEnd())) {
    const census = CENSUS.exec(line);
    const none = NO_LINE.exec(line);
    if (census?.[1] === "unknown") {
      const shape = SHAPE_FORM.test(census[2]) ? census[2] : OTHER_FORM;
      unknown.set(shape, (unknown.get(shape) ?? 0) + Number(census[4]));
    } else if (none) unknown.set(NO_LINE_SHAPE, (unknown.get(NO_LINE_SHAPE) ?? 0) + Number(none[1]));
  }
  return { passed: code === 0, unknown: [...unknown].map(([shape, count]) => ({ shape, count })) };
}
