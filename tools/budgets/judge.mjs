// The judge of the performance budgets: the measures of a night on one system against the trend of
// the nights before it on that system.
//
// A measure is a line `hive-budget {...}` that a test printed (hive_testkit::nightly::budget), as
// { budget, measure, unit, value } with `better` ("lower" unless it says "higher") and `judged`
// (true unless it says false, for a measure that only gives context). Every test of the lane also
// gives the measure `seconds` of a budget named after the test, from the time that nextest gave it,
// so that a soak or a load test is timed from outside. Those seconds hold the fixture of the test, the
// start of its daemon and its own pauses, so they are context where the test prints a judged measure of
// its own. The lane runs the budgets several times, and the value of a measure for the night is the
// median of its tries.
//
// The window of a measure is the last WINDOW nights on the same system whose verdict was held,
// improved, learning or accepted, from the last accepted night on: a night that was worse never
// enters it. The machines of a hosted runner differ from night to night, so the window holds the nights
// on the same model of processor alone where LEARNING of them count, and all of them otherwise. For the
// nights on one model a single worse night counts as well: on a slower model every night is worse than
// the window of all, and it would never have five of its own. The price is that a slowdown which shows
// on every second night alone becomes the level of its model once such nights are half of its window. A value
// is worse where it is worse than the median of the window by more
// than the largest of SHARE of that median, SPREAD median absolute deviations of the window and,
// for the time of a whole test, LEAST, and improves where it is better by as much. With fewer than LEARNING nights in the window the verdict
// is learning, and nothing fails. A measure of context is kept and never judged.
//
// One worse night on one system is most often the machine, so its verdict is `once` and nothing fails, also
// where it comes again and again with a night between that is not worse. A
// value that is worse regresses where the night before was worse too, or where the measure is worse on
// TOGETHER systems in the same night. From the STEP-th worse night in a row on it is a step, which the
// failure names with the night at which it began. It fails its lane until it is mended or accepted. A
// regression or a step is
// accepted by a comment of a member on the ticket of the lane, `accept: <system> <budget>
// <measure>: <reason>`: the next night of that measure is written as accepted, and its window
// starts again there.
//
// On a real node the budget is held as a bound, and not as a trend: that is the selftest of the
// nodes (block B25), whose numbers come back through a comment on the ticket of the nodes.
import { casesOf } from "../nightly/lane.mjs";

/** The nights of a window. */
export const WINDOW = 14;
/** The nights that a window needs before it judges. */
export const LEARNING = 5;
/** The systems on which a measure is worse in one night, by which it regresses at once. */
export const TOGETHER = 3;
/** The worse nights in a row, this one among them, from which on they are a step. */
export const STEP = 5;
/** The verdicts of a night that was worse than its window. */
export const WORSE = ["once", "regressed", "step"];
/** The share of the median that a regression passes: a fifth. */
export const SHARE = 0.2;
/** The median absolute deviations of the window that a regression passes, where they are more than the share. */
export const SPREAD = 3;
/**
 * The least difference that a regression passes, by the unit of its measure, where it is more than
 * the share and the spread: 20 ms of the time that the runner gave a whole test, in `seconds`. That
 * time is rounded to a millisecond and holds the start of a process, so a fifth of a test of 5 ms is
 * one step of its clock. In the first nights of the trends, 19 to 24 December 2026 on four systems,
 * no test under 100 ms ran more than 14 ms over its own median, and four of them ran more than 10 ms
 * over it. A fifth of 100 ms is these 20 ms, so a test that takes longer is
 * judged as if there were no least. A measure in another unit has none: a test states it itself, as
 * the percentile of many calls in `ms`, and there a small difference is what the budget is for.
 * @type {Record<string, number>}
 */
export const LEAST = { seconds: 0.02 };
/** The mark of a line of a measure. */
export const MARK = "hive-budget ";
/** The units that a measure may have. */
export const UNITS = ["ms", "seconds", "count", "bytes", "per_second", "share"];

/**
 * A measure from one line that a test printed, or null where the line is none.
 * @param {string} line
 * @returns {{ budget: string, measure: string, unit: string, value: number, better: "lower" | "higher", judged: boolean } | null}
 */
export function measureOf(line) {
  if (!line.startsWith(MARK)) return null;
  let read;
  try {
    read = JSON.parse(line.slice(MARK.length));
  } catch {
    return null;
  }
  if (read === null || typeof read !== "object" || Array.isArray(read)) return null;
  const { budget, measure, unit, value, better = "lower", judged = true } = read;
  const named = (/** @type {unknown} */ name) => typeof name === "string" && /^[a-z0-9_]+(\.[a-z0-9_]+)*$/.test(name);
  if (!named(budget) || !named(measure) || !UNITS.includes(unit) || typeof value !== "number" || !Number.isFinite(value)) return null;
  if ((better !== "lower" && better !== "higher") || typeof judged !== "boolean") return null;
  return { budget, measure, unit, value, better, judged };
}

/**
 * The measures of a report of nextest: the lines `hive-budget` of each test that passed, and the
 * seconds of each test that passed, which are context where the test printed a judged measure. A test
 * that failed measures nothing: its failure is the lane's.
 * @param {string} xml
 */
export function measuresOf(xml) {
  return casesOf(xml)
    .filter((c) => c.outcome === "passed" || c.outcome === "flaky")
    .flatMap((c) => {
      const own = c.out.split(/\r?\n/).map(measureOf).filter((m) => m !== null);
      return [...own, { budget: c.test.replace(" ", "/"), measure: "seconds", unit: "seconds", value: c.seconds, better: /** @type {const} */ ("lower"), judged: !own.some((m) => m.judged) }];
    });
}

/**
 * The median of numbers. The median of none is NaN.
 * @param {number[]} values
 */
export function median(values) {
  const sorted = [...values].sort((a, b) => a - b);
  if (sorted.length === 0) return NaN;
  const middle = Math.floor(sorted.length / 2);
  return sorted.length % 2 ? sorted[middle] : (sorted[middle - 1] + sorted[middle]) / 2;
}

/**
 * The median absolute deviation of numbers from their median.
 * @param {number[]} values
 */
export const deviation = (values) => median(values.map((v) => Math.abs(v - median(values))));

/**
 * The values of a night, one for each measure: the median of its tries.
 * @param {ReturnType<typeof measuresOf>[]} tries the measures of each try
 */
export function nightOf(tries) {
  /** @type {Map<string, { budget: string, measure: string, unit: string, better: string, judged: boolean, values: number[] }>} */
  const found = new Map();
  for (const measures of tries)
    for (const m of measures) {
      const key = `${m.budget} ${m.measure}`;
      const seen = found.get(key) ?? { budget: m.budget, measure: m.measure, unit: m.unit, better: m.better, judged: m.judged, values: [] };
      if (seen.unit !== m.unit || seen.better !== m.better) throw new Error(`${key} is measured in ${seen.unit}, ${seen.better} better, and in ${m.unit}, ${m.better} better`);
      seen.judged &&= m.judged;
      seen.values.push(m.value);
      found.set(key, seen);
    }
  return new Map([...found].map(([key, { values, ...m }]) => [key, { ...m, value: median(values), tries: values.length }]));
}

/**
 * The window of a measure: the values of the last WINDOW nights that count, from the last accepted
 * night on, of its lines on one system, oldest first. They are those on the processor `cpu` alone
 * where LEARNING of them count, for which a night that was worse `once` counts too.
 * @param {{ value: number, verdict: string, cpu?: string | null }[]} history
 * @param {string | null} [cpu]
 */
export function windowOf(history, cpu = null) {
  const from = history.findLastIndex((n) => n.verdict === "accepted");
  const since = history.slice(Math.max(from, 0));
  const count = ["held", "improved", "learning", "accepted"];
  const alike = cpu === null ? [] : since.filter((n) => n.cpu === cpu && [...count, "once"].includes(n.verdict));
  return (alike.length >= LEARNING ? alike : since.filter((n) => count.includes(n.verdict))).slice(-WINDOW).map((n) => n.value);
}

/**
 * The verdict of a night that was worse than its window, by the nights before it and the other
 * systems. `since` is the night at which the row of worse nights began, or null where this one is the
 * first of them, and `moved` holds the processor of the night before that row and the one of its first
 * night, or is null where they are the same or one is not known.
 * @param {{ night?: string, verdict: string, cpu?: string | null }[]} history the lines of the measure on the system, oldest first
 * @param {boolean} together whether it is worse on TOGETHER systems this night
 * @param {string | null} [cpu] the processor of this night
 * @returns {{ verdict: "once" | "regressed" | "step", since: string | null, moved: [string, string] | null }}
 */
export function worseOf(history, together, cpu = null) {
  const last = history.findLastIndex((n) => !WORSE.includes(n.verdict));
  const row = history.slice(last + 1);
  const since = row[0]?.night ?? null;
  const before = history[last]?.cpu ?? null;
  const first = (row.length > 0 ? row[0].cpu : cpu) ?? null;
  /** @type {[string, string] | null} */
  const moved = before !== null && first !== null && before !== first ? [before, first] : null;
  if (row.length + 1 >= STEP) return { verdict: "step", since, moved };
  return { verdict: row.length > 0 || together ? "regressed" : "once", since, moved };
}

/**
 * The verdict on the value of a night against its window.
 * @param {number} value
 * @param {number[]} window
 * @param {{ better?: string, judged?: boolean, unit?: string }} [how]
 * @returns {{ verdict: "context" | "learning" | "held" | "improved" | "regressed", median?: number, deviation?: number, limit?: number }}
 */
export function verdictOf(value, window, { better = "lower", judged = true, unit = "" } = {}) {
  if (!judged) return { verdict: "context" };
  if (window.length < LEARNING) return { verdict: "learning" };
  const centre = median(window);
  const spread = deviation(window);
  const margin = Math.max(SHARE * Math.abs(centre), SPREAD * spread, LEAST[unit] ?? 0);
  const worse = better === "higher" ? centre - value : value - centre;
  const verdict = worse > margin ? "regressed" : -worse > margin ? "improved" : "held";
  return { verdict, median: centre, deviation: spread, limit: better === "higher" ? centre - margin : centre + margin };
}

/**
 * The regressions that comments accept, one for each line `accept: <system> <budget> <measure>: <reason>`
 * with a reason.
 * @param {string} text
 */
export function acceptedOf(text) {
  return [...text.matchAll(/^accept: ([a-z0-9_]+(?:-[a-z0-9_]+)+) (\S+) (\S+): *(\S.*?)\s*$/gm)].map(([, system, budget, measure, reason]) => ({ system, budget, measure, reason }));
}
