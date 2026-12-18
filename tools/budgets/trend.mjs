// The trend of the performance budgets: what the record of a night (tools/nightly/record.mjs) does
// with the measures that the lane `measure` printed.
//
// The lane writes, beside its result for each ticket and system, the reports of nextest of its
// runs: five tries of the budgets, one run of the soak. Every measure of those reports
// (judge.mjs) gets one value for the night, the median of its tries, and the record judges it
// against the lines of the same measure on the same system in `trend/<system>.jsonl` of the
// history, then adds one line for it there:
//   { night, run, commit, image, budget, measure, unit, value, tries, verdict, median, deviation, limit }
// `median`, `deviation` and `limit` are those of the window, where it judged one.
//
// A measure that regresses fails the ticket of its lane (`budgets` or `soak`) with the line
// `<system>: <budget> <measure> regressed`, which stays the same from night to night, so that the
// ticket is commented on only when the set of what regresses changes; the values stand in the
// summary of the record and in the trend. The line names a cause it can see: a new image of the
// runner, or a floor of the machine (a measure of context of the same budget whose name starts
// with `floor`) that moved by as much as a regression may.
//
// A regression is accepted by a comment of a member on the ticket of its lane, `accept: <system>
// <budget> <measure>: <reason>`, made on or after the night on which the measure began to regress:
// the next night on which it regresses again is written as accepted, fails nothing, and starts its
// window again.
import fs from "node:fs";
import path from "node:path";
import { acceptedOf, measuresOf, median, nightOf, SHARE, verdictOf, WINDOW, windowOf } from "./judge.mjs";

/** The tickets whose reports hold measures. */
export const MEASURED = ["budgets", "soak"];

/**
 * The file of the trend of one system in the history.
 * @param {string} system
 */
export const trendOf = (system) => `trend/${system}.jsonl`;

/**
 * The measures of the night on each system, each with the ticket of its lane, from the reports
 * that lie beside the results of the lanes.
 * @param {{ lane: string, system: string, image?: string | null, reports?: string[], folder: string }[]} results
 * @param {(file: string) => string} [read]
 */
export function nightsOf(results, read = (file) => fs.readFileSync(file, "utf8")) {
  /** @type {Map<string, { image: string | null, measures: { ticket: string, budget: string, measure: string, unit: string, better: string, judged: boolean, value: number, tries: number }[] }>} */
  const nights = new Map();
  for (const result of results) {
    if (!MEASURED.includes(result.lane)) continue;
    const night = nights.get(result.system) ?? { image: null, measures: [] };
    night.image ??= result.image ?? null;
    const tries = (result.reports ?? []).map((report) => measuresOf(read(path.join(result.folder, report))));
    for (const measure of nightOf(tries).values()) night.measures.push({ ticket: result.lane, ...measure });
    nights.set(result.system, night);
  }
  return nights;
}

/**
 * The regressions that the comments accept, each with the time of its comment. A comment of one
 * who is no member accepts nothing.
 * @param {{ body: string, at: string, member: boolean }[]} comments
 */
export const acceptsOf = (comments) => comments.filter((c) => c.member).flatMap((c) => acceptedOf(c.body).map((a) => ({ ...a, at: c.at })));

/**
 * Judges the measures of one night on one system against its trend.
 * @param {{ night: string, run: string, commit: string, system: string, image: string | null }} of
 * @param {{ ticket: string, budget: string, measure: string, unit: string, better: string, judged: boolean, value: number, tries: number }[]} measures
 * @param {any[]} past the lines of the trend of the system, oldest first
 * @param {ReturnType<typeof acceptsOf>} accepts
 */
export function judgeNight({ night, run, commit, system, image }, measures, past, accepts) {
  const lines = [];
  /** @type {Map<string, string[]>} */
  const failures = new Map();
  const of = (/** @type {{ budget: string, measure: string }} */ m) => past.filter((line) => line.budget === m.budget && line.measure === m.measure);
  for (const m of measures) {
    const mine = of(m);
    const judged = verdictOf(m.value, windowOf(mine), m);
    /** @type {string} */
    let verdict = judged.verdict;
    if (verdict === "regressed") {
      const since = mine.slice(mine.findLastIndex((line) => line.verdict !== "regressed") + 1)[0]?.night;
      const accepted = since !== undefined && accepts.some((a) => a.system === system && a.budget === m.budget && a.measure === m.measure && a.at >= since);
      if (accepted) verdict = "accepted";
      else failures.set(m.ticket, [...(failures.get(m.ticket) ?? []), `${system}: ${m.budget} ${m.measure} regressed${causesOf(m, mine.at(-1), { image, measures, of })}`]);
    }
    const window = Object.fromEntries(Object.entries(judged).filter(([key]) => key !== "verdict"));
    lines.push({ night, run, commit, image, budget: m.budget, measure: m.measure, unit: m.unit, value: m.value, tries: m.tries, verdict, ...window });
  }
  return { lines, failures };
}

/**
 * What a regression names as its cause: a new image of the runner, or a floor of the machine that
 * moved by as much as a regression may.
 * @param {{ budget: string }} m
 * @param {{ image?: string | null } | undefined} last the last line of the measure
 * @param {{ image: string | null, measures: { budget: string, measure: string, judged: boolean, value: number }[], of: (m: { budget: string, measure: string }) => { value: number }[] }} night
 */
function causesOf(m, last, { image, measures, of }) {
  const causes = [];
  if (image && last?.image && last.image !== image) causes.push(`on the new image ${image}`);
  for (const floor of measures.filter((f) => f.budget === m.budget && !f.judged && f.measure.startsWith("floor"))) {
    const before = median(of(floor).slice(-WINDOW).map((line) => line.value));
    if (Number.isFinite(before) && Math.abs(floor.value - before) > SHARE * Math.abs(before)) causes.push(`as its ${floor.measure} moved too`);
  }
  return causes.length ? `, ${causes.join(", ")}` : "";
}

/**
 * The table of the summary: the lines that moved, regressed or were accepted, and a count of the
 * verdicts of the rest.
 * @param {Map<string, any[]>} trends the lines of the night, by system
 */
export function tableOf(trends) {
  const round = (/** @type {number | undefined} */ v) => (v === undefined ? "" : String(Number(v.toPrecision(4))));
  const rows = [];
  /** @type {Record<string, number>} */
  const counted = {};
  for (const [system, lines] of trends)
    for (const line of lines) {
      counted[line.verdict] = (counted[line.verdict] ?? 0) + 1;
      if (["regressed", "improved", "accepted"].includes(line.verdict)) rows.push(`| ${system} | ${line.budget} | ${line.measure} | ${round(line.value)} ${line.unit} | ${round(line.median)} | ${round(line.limit)} | ${line.verdict} |`);
    }
  const counts = Object.entries(counted)
    .sort()
    .map(([verdict, n]) => `${n} ${verdict}`)
    .join(", ");
  if (rows.length === 0) return [`The budgets: ${counts || "no measure"}.`];
  return [`The budgets: ${counts}.`, "", "| system | budget | measure | value | median | limit | verdict |", "|---|---|---|---|---|---|---|", ...rows];
}
