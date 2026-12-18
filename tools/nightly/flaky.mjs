// The list of flaky tests: what the record of a night (record.mjs) does with the tests that the
// lane `tests` found flaky.
//
// A test is flaky on a night where it failed its first try and passed the try after it, on any
// system: the lane names it in the `flaky` of its result, from the report of nextest. The record
// adds a mark for it, { night, system, test }, to `flaky.jsonl` of the history. A test is listed
// while its last mark is less than WEEK nights old. A test that has been listed for WEEK nights
// without a break of WEEK clean nights gets a ticket of its own, `flaky <test>`, which stays open
// while it is listed and is closed by the first night on which it is no longer listed. A flaky test
// fails no lane: a test that failed every try is the lane's failure, and only a ticket that opens
// asks for a fix.
import { laneOf } from "./tickets.mjs";

/** The nights of a week: a mark lists a test for that many nights, and a ticket waits as long. */
export const WEEK = 7;

/** The start of the name of the ticket of a flaky test. */
export const FLAKY = "flaky ";

/** The file of the marks in the history. */
export const MARKS = "flaky.jsonl";

/**
 * The nights from one day to another, as `YYYY-MM-DD`.
 * @param {string} from
 * @param {string} to
 */
export function daysBetween(from, to) {
  const day = (/** @type {string} */ text) => {
    if (!/^\d{4}-\d{2}-\d{2}$/.test(text)) throw new Error(`a night is a day as YYYY-MM-DD, not ${JSON.stringify(text)}`);
    return Date.parse(`${text}T00:00:00Z`) / 86_400_000;
  };
  return day(to) - day(from);
}

/**
 * The marks of a night: one for each test that a result of the lane `tests` names flaky.
 * @param {{ lane: string, system: string, flaky?: string[] }[]} results
 * @param {string} night
 */
export const marksOf = (results, night) =>
  results.filter((r) => r.lane === "tests").flatMap((r) => [...new Set(r.flaky ?? [])].sort().map((test) => ({ night, system: r.system, test })));

/**
 * The tests listed on a night, from all their marks up to it: for each, the night since which it
 * has been listed without a break, its last mark, the systems of its marks since then, and whether
 * it has a ticket.
 * @param {{ night: string, system: string, test: string }[]} marks
 * @param {string} night
 */
export function standingOf(marks, night) {
  /** @type {Map<string, { since: string, last: string, systems: string[], ticket: boolean }>} */
  const listed = new Map();
  const tests = [...new Set(marks.map((m) => m.test))].sort();
  for (const test of tests) {
    const nights = marks.filter((m) => m.test === test && daysBetween(m.night, night) >= 0).sort((a, b) => a.night.localeCompare(b.night));
    if (nights.length === 0) continue;
    const last = nights[nights.length - 1].night;
    if (daysBetween(last, night) >= WEEK) continue;
    let from = 0;
    for (let i = 1; i < nights.length; i += 1) if (daysBetween(nights[i - 1].night, nights[i].night) >= WEEK) from = i;
    const since = nights[from].night;
    const systems = [...new Set(nights.slice(from).map((m) => m.system))].sort();
    listed.set(test, { since, last, systems, ticket: daysBetween(since, night) >= WEEK });
  }
  return listed;
}

/**
 * The flaky tests of a night: its marks, the outcome of the ticket of each test that has one or
 * should have one, and the lines of the summary.
 * @param {string} night
 * @param {{ lane: string, system: string, flaky?: string[] }[]} results
 * @param {{ night: string, system: string, test: string }[]} past the marks of the nights before
 * @param {{ number: number, body: string }[]} open the open tickets of the night
 */
export function flakyOf(night, results, past, open) {
  const marks = marksOf(results, night);
  const listed = standingOf([...past, ...marks], night);
  /** @type {Map<string, { passed: boolean, failures: string[] }>} */
  const tickets = new Map();
  for (const [test, standing] of listed) if (standing.ticket) tickets.set(`${FLAKY}${test}`, { passed: false, failures: [`${test} is flaky since ${standing.since}`] });
  for (const ticket of open) {
    const lane = laneOf(ticket.body);
    if (lane?.startsWith(FLAKY) && !listed.get(lane.slice(FLAKY.length))?.ticket) tickets.set(lane, { passed: true, failures: [] });
  }
  const printed = listed.size
    ? [`The flaky tests: ${listed.size} listed.`, "", "| test | since | last | systems | ticket |", "|---|---|---|---|---|", ...[...listed].map(([test, s]) => `| ${test} | ${s.since} | ${s.last} | ${s.systems.join(", ")} | ${s.ticket ? "yes" : "no"} |`)]
    : ["The flaky tests: none listed."];
  return { marks, tickets, printed };
}
