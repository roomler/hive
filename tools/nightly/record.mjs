// Usage: node tools/nightly/record.mjs <results folder> --night <date> --event <name> --run <link> --commit <sha> --lanes <json> --jobs <json> --act <true|false>
//
// The record of a night: what the job `record` of the nightly workflow runs once every lane ended.
//
// It reads the result of each lane on each system from the folder into which the job downloaded
// what the lanes uploaded (lane.mjs), and makes of them the outcome of each ticket of a lane:
// failed where a system failed it, or where the job of the lane failed on a system before the lane
// wrote its result there; not run where the plan left the lane out or its job was cancelled or
// skipped. It adds the line of the night to the history (history.mjs) and keeps the tickets
// (tickets.mjs). It marks the flaky tests that the lane `tests` found, and keeps a ticket for each
// that stays flaky for a week (flaky.mjs).
//
// With `--act true`, which the workflow gives a run on the schedule on the main branch alone, it
// writes the history and the tickets. Any other run, a lane tried on a branch by hand among them,
// writes what it would do to the summary of its job and changes nothing. It ends with 1 where it
// could not write what it should; a lane that failed fails its own job, not this one.
import fs from "node:fs";
import path from "node:path";
import { isMain } from "../ci/main.mjs";
import { flakyOf, MARKS } from "./flaky.mjs";
import { addToHistory, ghHistory, linesOf, NIGHTS } from "./history.mjs";
import { flagsOf, LANES, SYSTEMS } from "./plan.mjs";
import { ghForge, keepTickets, LABEL } from "./tickets.mjs";

/** The tickets of each lane: a lane may report to more than one. */
export const TICKETS = { measure: ["budgets", "soak"], tests: ["tests"] };

/**
 * The results that the lanes wrote, read from every file `<ticket>-<system>.json` under a folder.
 * @param {string} folder
 * @returns {{ lane: string, system: string, passed: boolean, failures: string[] }[]}
 */
export function readResults(folder) {
  /** @type {any[]} */
  const results = [];
  for (const entry of fs.readdirSync(folder, { withFileTypes: true, recursive: true })) {
    if (!entry.isFile() || !entry.name.endsWith(".json")) continue;
    const file = path.join(entry.parentPath, entry.name);
    const result = JSON.parse(fs.readFileSync(file, "utf8"));
    const known = typeof result.lane === "string" && typeof result.system === "string" && typeof result.passed === "boolean" && Array.isArray(result.failures);
    if (!known) throw new Error(`${path.relative(folder, file)} is no result of a lane: it names no lane, system, passed and failures`);
    results.push(result);
  }
  return results;
}

/**
 * The outcome of each ticket of the night, or null where its lane did not run.
 * @param {{ lane: string, system: string, passed: boolean, failures: string[] }[]} results
 * @param {{ lanes: string[], jobs: Record<string, { result: string }> }} run the lanes of the plan, and the jobs of the workflow as `needs` gives them
 * @returns {Map<string, { passed: boolean, failures: string[] } | null>}
 */
export function outcomesOf(results, { lanes, jobs }) {
  /** @type {Map<string, { passed: boolean, failures: string[] } | null>} */
  const outcomes = new Map();
  for (const [lane, tickets] of Object.entries(TICKETS)) {
    const job = jobs[lane]?.result;
    const ran = lanes.includes(lane) && (job === "success" || job === "failure");
    for (const ticket of tickets) {
      if (!ran) {
        outcomes.set(ticket, null);
        continue;
      }
      const failures = [];
      for (const system of SYSTEMS) {
        const found = results.filter((r) => r.lane === ticket && r.system === system);
        if (found.length === 0) failures.push(`${system}: the job of the lane ended before the lane wrote its result`);
        for (const r of found) failures.push(...(r.passed && r.failures.length === 0 ? [] : r.failures.length ? r.failures : [`${system}: the lane failed and named no failure`]));
      }
      outcomes.set(ticket, { passed: failures.length === 0, failures });
    }
  }
  return outcomes;
}

/**
 * The line of the night in nights.jsonl.
 * @param {{ night: string, event: string, run: string, commit: string }} night
 * @param {Map<string, { passed: boolean } | null>} outcomes
 */
export function nightLineOf({ night, event, run, commit }, outcomes) {
  /** @type {Record<string, string>} */
  const lanes = {};
  for (const [ticket, outcome] of outcomes) lanes[ticket] = outcome === null ? "not run" : outcome.passed ? "passed" : "failed";
  return { night, event, run, commit, lanes };
}

/**
 * The record of a night.
 * @param {{ folder: string, night: string, event: string, run: string, commit: string, lanes: string[], jobs: Record<string, { result: string }>, act: boolean }} given
 * @param {{ history: import("./history.mjs").History, forge: import("./tickets.mjs").Forge, print: (line: string) => void }} io
 * @returns {Promise<boolean>} whether it did all that it should
 */
export async function record(given, io) {
  const results = readResults(given.folder);
  const outcomes = outcomesOf(results, given);
  const line = nightLineOf(given, outcomes);
  let whole = true;
  io.print(`## The record of the night of ${given.night}`);
  io.print("");
  /** @type {Map<string, unknown[]>} */
  const additions = new Map([[NIGHTS, [line]]]);
  /** @type {Map<string, { passed: boolean, failures: string[] }>} */
  let flakyTickets = new Map();
  if (outcomes.get("tests")) {
    try {
      const head = await io.history.head();
      const past = head === null ? [] : linesOf(await io.history.read(MARKS, head));
      const flaky = flakyOf(given.night, results, past, await io.forge.open(LABEL));
      if (flaky.marks.length) additions.set(MARKS, flaky.marks);
      flakyTickets = flaky.tickets;
      for (const text of flaky.printed) io.print(text);
    } catch (error) {
      whole = false;
      io.print(`The flaky tests could not be listed: ${/** @type {Error} */ (error).message}`);
    }
    io.print("");
  }
  for (const [ticket, outcome] of outcomes) io.print(`- ${ticket}: ${line.lanes[ticket]}${outcome && !outcome.passed ? `, ${outcome.failures.length} failing` : ""}`);
  io.print("");
  try {
    if (given.act) io.print(`The history: the night is commit ${await addToHistory(io.history, additions, `The night of ${given.night}`)} of the branch.`);
    else io.print(`The history: a run that is not on the schedule on the main branch adds nothing. It would add to ${NIGHTS}: \`${JSON.stringify(line)}\`, and ${additions.get(MARKS)?.length ?? 0} marks of flaky tests to ${MARKS}.`);
  } catch (error) {
    whole = false;
    io.print(`The history could not be written: ${/** @type {Error} */ (error).message}`);
  }
  try {
    const done = await keepTickets(io.forge, new Map([...outcomes, ...flakyTickets]), { night: given.night, run: given.run, act: given.act });
    io.print(done.length ? "The tickets:" : "The tickets: nothing to do.");
    for (const step of done) io.print(`- ${step}`);
  } catch (error) {
    whole = false;
    io.print(`The tickets could not be kept: ${/** @type {Error} */ (error).message}`);
  }
  return whole;
}

if (isMain(import.meta.url)) {
  const [folder, ...rest] = process.argv.slice(2);
  const flags = flagsOf(rest, ["night", "event", "run", "commit", "lanes", "jobs", "act"]);
  const lanes = JSON.parse(flags.lanes ?? "[]");
  if (!Array.isArray(lanes) || lanes.some((l) => !LANES.includes(l))) throw new Error(`--lanes is a list of JSON of the lanes ${LANES.join(", ")}`);
  const repository = process.env.GITHUB_REPOSITORY ?? "";
  const summary = process.env.GITHUB_STEP_SUMMARY;
  const print = (/** @type {string} */ text) => {
    process.stdout.write(`${text}\n`);
    if (summary) fs.appendFileSync(summary, `${text}\n`);
  };
  const given = { folder: folder ?? "", night: flags.night ?? "", event: flags.event ?? "", run: flags.run ?? "", commit: flags.commit ?? "", lanes, jobs: JSON.parse(flags.jobs ?? "{}"), act: flags.act === "true" };
  const whole = await record(given, { history: ghHistory(repository), forge: ghForge(repository), print });
  process.exitCode = whole ? 0 : 1;
}
