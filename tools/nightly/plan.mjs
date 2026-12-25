// Usage: node tools/nightly/plan.mjs --event <name> --week <true|false> --lanes <names|all> --night <date> --weekday <1-7>
//
// The plan of a run of the nightly workflow, as lines `name=value` for the outputs of its job
// `plan`, which every lane of block B23 reads:
//   lanes    the lanes of the run, as a list of JSON: every lane on the schedule, and on a run by
//            hand those that it names, or every lane where it names `all`
//   week     true on a run on the schedule on a Sunday, and on a run by hand that asks for it
//   night    the date of the night, as the runner gave it
//   shards   the shards of the lane mutants, as a list of JSON: one on a night, more in the week,
//            each a job of its own
//
// The date is read once, by the runner, in the step that starts this script, and handed to every
// lane from here: no script of the lanes reads the clock.
import { isMain } from "../ci/main.mjs";

/** The lanes that the plan turns on and off, each a job of the nightly workflow. */
export const LANES = ["measure", "tests", "fuzz", "mutants", "schema", "browsers", "ledger"];

/**
 * The systems on which the lanes that run on each system run, as the matrix of their jobs names
 * them. The record of the night reads a lane as failed on a system that left no result.
 */
export const SYSTEMS = ["linux-x86_64", "linux-aarch64", "windows-x86_64", "macos-arm64"];

/**
 * The lanes that run on fewer systems: libFuzzer runs on Linux x86_64 alone, and so does mutation
 * testing, whose mutants change no code of one system; the schema lane holds the exported schema
 * against the reader, which is the same on every system, so it runs on one. So do the flows of the
 * web UI in three engines, which each change runs in Chromium on the three systems, and the page
 * of the coverage ledger, which its generator writes the same from the sources on every system.
 * @type {Record<string, string[]>}
 */
export const ONLY_ON = { fuzz: ["linux-x86_64"], mutants: ["linux-x86_64"], schema: ["linux-x86_64"], browsers: ["linux-x86_64"], ledger: ["linux-x86_64"] };

/**
 * The systems of a lane, on which the record reads its results.
 * @param {string} lane
 */
export const systemsOf = (lane) => ONLY_ON[lane] ?? SYSTEMS;

/**
 * The scale of the simulated week of the soak on a night, the least that holds a million events,
 * and in the week, twice that. hive_testkit::nightly::week says what each scale was measured to hold.
 */
export const NIGHT_SCALE = 81;
export const WEEK_SCALE = 162;

/**
 * The shards of the lane mutants on a night, and in the week, each a job of its own.
 *
 * What a hosted runner took in December 2026, with its two jobs of cargo-mutants: 19.5 s for a
 * mutant of hive-rules, about 25 s for one of hive-vault, and 5 to 6 minutes for one of hive-store,
 * whose unit tests take 385 s without optimisation. Each shard spends beside them 82 s before it
 * begins and a baseline of each crate, 71 s, 165 s and 486 s. A shard is stopped after 110 minutes
 * on a night and 170 in the week.
 *
 * On a night, the 360 mutants of hive-rules and 15 of hive-vault that were new on 24 December come
 * to about 128 minutes in one shard and 36 in each of four, which leaves room for some 48 mutants
 * of hive-store. In the week, 334 of hive-store, 360 and 55 come to about 126 to 148 minutes in each
 * of sixteen shards, and to four hours in each of eight. A shard that is stopped is the sign for more
 * shards, or for faster tests.
 */
export const NIGHT_SHARDS = 4;
export const WEEK_SHARDS = 16;
/** The most shards that run at once, so that the week leaves the merge queue its machines. */
export const SHARDS_AT_ONCE = 8;

/**
 * The plan, from what the workflow says.
 * @param {{ event: string, week?: string, lanes?: string, night: string, weekday: string }} given
 * @returns {{ lanes: string[], week: boolean, scale: number, night: string, shards: number[] }}
 */
export function outputsOf({ event, week = "", lanes = "all", night, weekday }) {
  if (!/^\d{4}-\d{2}-\d{2}$/.test(night ?? "")) throw new Error(`the night is a date of the form YYYY-MM-DD, not ${JSON.stringify(night)}`);
  if (!/^[1-7]$/.test(weekday ?? "")) throw new Error(`the day of the week is 1 to 7, Monday to Sunday, not ${JSON.stringify(weekday)}`);
  const isWeek = week === "true" || (event === "schedule" && weekday === "7");
  const named = (lanes ?? "").split(/[\s,]+/).filter(Boolean);
  const asked = event === "schedule" || named.length === 0 || named.includes("all") ? LANES : [...new Set(named)];
  const unknown = asked.find((lane) => !LANES.includes(lane));
  if (unknown !== undefined) throw new Error(`${unknown} is no lane of the night. There are: ${LANES.join(", ")}, or all.`);
  return { lanes: LANES.filter((lane) => asked.includes(lane)), week: isWeek, scale: isWeek ? WEEK_SCALE : NIGHT_SCALE, night, shards: [...Array(isWeek ? WEEK_SHARDS : NIGHT_SHARDS).keys()] };
}

/**
 * The lines of the outputs of the job.
 * @param {{ lanes: string[], week: boolean, scale: number, night: string, shards: number[] }} plan
 */
export const linesOf = (plan) => [`lanes=${JSON.stringify(plan.lanes)}`, `week=${plan.week}`, `scale=${plan.scale}`, `night=${plan.night}`, `shards=${JSON.stringify(plan.shards)}`];

/**
 * The value of each `--<name> <value>` of the command line.
 * @param {string[]} argv
 * @param {string[]} names
 */
export function flagsOf(argv, names) {
  /** @type {Record<string, string>} */
  const flags = {};
  for (let at = 0; at < argv.length; at += 2) {
    const name = /^--([a-z]+)$/.exec(argv[at])?.[1];
    if (name === undefined || !names.includes(name)) throw new Error(`no such flag here: ${argv[at]}. There are: ${names.map((n) => `--${n}`).join(", ")}.`);
    if (at + 1 >= argv.length) throw new Error(`--${name} needs a value`);
    flags[name] = argv[at + 1];
  }
  return flags;
}

if (isMain(import.meta.url)) {
  const flags = flagsOf(process.argv.slice(2), ["event", "week", "lanes", "night", "weekday"]);
  const plan = outputsOf({ event: flags.event ?? "", week: flags.week, lanes: flags.lanes, night: flags.night ?? "", weekday: flags.weekday ?? "" });
  process.stdout.write(linesOf(plan).map((line) => `${line}\n`).join(""));
}
