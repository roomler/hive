// The measured agent-hours and cost of each block of the build, and the constants of the plan that
// would follow from them. This module is pure: it takes what `historyOf` of `hive.mjs` read, and the
// text of the plan's page, and it changes nothing, the plan least of all.
//
// An agent-hour is one hour in which one agent was at work: the time from its start to its first
// request, and from each request to its next, counts where it is no longer than `GAP_MS`, and
// nothing else does; agents that work beside each other count each. Between two such requests a
// model answered or a tool ran, or the agent waited, which Hive does not tell apart: so a wait up to
// `GAP_MS` counts here, and the agent-hour of `docs/plan.md` counts none. A longer pause is a wait for
// a worker, for the person or for a limit.
//
// The split of an agent's time that Hive shows is given beside it and not used. A request that no
// source timed counts there from the latest event of its whole session, which beside other workers
// is one of theirs, and a run that was only imported has no time of tools: so it is far too low.
//
// What names the block of an agent, the first of these that names one:
//   given   the file of matches of the caller, by the harness's id of a worker or a session, or by
//           Hive's id of an agent
//   agent   the name of the agent
//   run     the name of the run, for an agent that no other agent started
//   ticket  the ticket of the run, by the tickets of the plan's page, for the same agents
//   folder  the last name of the checkout, or of the folder, of a session of the agent, such as
//           `wt-b14-mend`
//   title   the title of a session of the agent, where the caller asked for titles
//   parent  the agent that started it, where that agent is matched to one block
//
// Hive holds no prompt and no branch, and the name of a worker that a harness started inside a
// session is the type of the worker, so most workers name no block. A text that names several blocks
// matches none.
//
// What is matched to no block is never put on a block in silence. It is of two kinds:
//   served  an agent that names no block or several, and that started agents which name some: a
//           coordinator. An agent that names one block while agents under it name another is one too.
//   unnamed an agent that names no block, and under which nobody does.
// The time and the cost of a served agent are spread over the blocks under it, in the share of the
// time of the agents there, and stand in a column of their own (decision D7 of #26). The share of
// the agents there that name no block is spread over nothing.
//
// What cannot be known from Hive, and is therefore said and not guessed: whether a block is
// finished, which the caller says; what was done before the first day that Hive holds, or on a node
// or in a harness that it does not; and which of two builds of one block was thrown away, so that a
// block built twice counts both.

import { dollars } from "./money.mjs";

/** @typedef {"given" | "agent" | "run" | "ticket" | "folder" | "title" | "parent"} By */

/**
 * What an agent used of one tier and one model.
 * @typedef {{ tier: string | null, model: string | null, micros: bigint, unpriced: number, requests: number }} Used
 */

/**
 * An agent, as Hive's API gives it.
 * @typedef {object} Worker
 * @property {string} id
 * @property {string | null} parent
 * @property {string} name
 * @property {string | null} role
 * @property {string | null} started its start, or null where Hive knows none and so no time of it
 * @property {boolean} going whether it has no end yet
 * @property {number[]} times when each of its requests came back, in milliseconds since 1970, in order
 * @property {number[][]} strays the same for each worker of which Hive holds no start: Hive counts the
 *   requests of such a worker, and their cost, under this agent
 * @property {number} model milliseconds of its requests, as Hive splits its time
 * @property {number} tools milliseconds inside its tool calls, by the same
 * @property {bigint} micros
 * @property {number} unpriced its requests of unknown cost
 * @property {number} requests
 * @property {string[]} ids the harness's ids of it and of its sessions
 * @property {string[]} folders the last names of the checkouts of its sessions
 * @property {string[]} titles
 * @property {Used[]} used
 */

/**
 * A run with its agents.
 * @typedef {{ name: string, ticket: string | null, workers: Worker[], unplaced?: boolean }} History
 *   `unplaced` where the caller asked for one repository and Hive recorded none for a folder of the
 *   run, as for one that was gone: it may be of that repository or not, so it names a block by the
 *   file of matches alone
 */

/**
 * What the reading of the runs left out.
 * @typedef {{ unread: number, older: boolean, elsewhere: number }} Missed the items of the log that did
 *   not read, whether runs were left out for the day on which they started, and how many were for
 *   their folders, which are all of another repository
 */

/** @typedef {{ units: number, klass: string }} Planned */

/** @typedef {{ blocks: Record<string, Planned>, tickets: Record<string, string>, unitHours: number, rates: Record<string, number> }} Plan */

/**
 * @typedef {object} Spent
 * @property {number} agents
 * @property {number} untimed agents with a request whose time Hive does not hold, so that their time is not known in full
 * @property {number} ms the time at work
 * @property {number} split the model and tool time of Hive's own split, beside it
 * @property {bigint} micros the cost that is known
 * @property {number} unpriced the requests whose cost is unknown and stands in no sum
 * @property {number} requests
 */

/**
 * @typedef {object} OfBlock
 * @property {Spent} own the agents that are matched to the block
 * @property {Spent} reviews those of them that review, by their role or their name; in `own` too
 * @property {{ ms: number, micros: bigint }} spread the block's share of the agents that served several
 * @property {number} runs
 * @property {Partial<Record<By, number>>} by how its agents were matched
 * @property {string | null} first the first day on which an agent of it started
 * @property {string | null} last
 * @property {boolean} cut whether it may have begun before: that is the first day of all that was read, or older runs were left out
 */

/**
 * @typedef {object} Measured
 * @property {{ runs: number, agents: number, going: number, strays: number, first: string | null, last: string | null, unread: number, elsewhere: number, unplaced: { runs: number, ms: number, micros: bigint }, unused: number, byGap: Record<string, number> }} over
 * @property {Spent} all
 * @property {Record<string, OfBlock>} blocks
 * @property {Spent} matched
 * @property {Spent} served
 * @property {{ ms: number, micros: bigint }} unspread what of `served` is spread over no block
 * @property {Spent} unnamed
 * @property {Record<string, Spent>} tiers agents by the one tier of their requests, `mixed`, or `untiered`
 * @property {Record<string, Spent>} models agents by the one model of their requests, or `mixed`
 */

/** A block's number in a text: not inside a longer word or number. */
const BLOCK = /(?<![A-Za-z0-9])[Bb](\d{2})(?![A-Za-z0-9])/g;

/** Who reviews, by the name or the role of the agent. */
const REVIEW = /review|verif/i;

/**
 * The longest time between two requests of an agent that counts as work. A command that an agent
 * waits for may run for ten minutes in the harness that builds Hive, and the answer comes after it.
 */
export const GAP_MS = 15 * 60_000;

/** Other bounds, whose totals are shown, so that a reader sees how much rests on the choice. */
export const OTHER_GAPS = [5 * 60_000, 10 * 60_000, 30 * 60_000];

/**
 * The share that the hours of the blocks under a constant have to have of those hours and of all that
 * is of no block together. What is of no block may be theirs, so the true hours of a unit lie between
 * the measured and the measured divided by the share: at 0.8 no more than a quarter above.
 */
export const ENOUGH = 0.8;

/** The fewest blocks before the agent-hours of a unit are proposed, and of a class before its range is. */
export const FEWEST = 3;

/** The fewest agent-hours before those of a unit are proposed, and of a tier before its price is. */
export const LEAST_HOURS = 10;

const HOUR = 3_600_000;

/**
 * The blocks of the plan that a text names, each once.
 * @param {string} text
 * @param {Record<string, unknown>} known
 * @returns {string[]}
 */
export const blocksIn = (text, known) => [...new Set([...text.matchAll(BLOCK)].map((m) => `B${m[1]}`))].filter((id) => Object.hasOwn(known, id));

/** The text does not read as the plan's page. */
export class NotPlan extends Error {}

/**
 * What the plan's page says now: the size and the class of each block, the ticket of each, the
 * agent-hours of a unit, and the dollars of an agent-hour by tier.
 * @param {string} page the text of `docs/plan.md`
 * @returns {Plan}
 */
export function planOf(page) {
  /** @type {Plan} */
  const plan = { blocks: {}, tickets: {}, unitHours: 0, rates: {} };
  /** @type {string[]} */
  let head = [];
  let units = 0;
  let hours = 0;
  for (const line of page.split(/\r?\n/)) {
    if (!line.startsWith("|")) {
      head = [];
      continue;
    }
    const cells = line.split("|").slice(1, -1).map((cell) => cell.trim());
    if (head.length === 0) {
      head = cells;
      continue;
    }
    const cell = (/** @type {string} */ name) => cells[head.indexOf(name)] ?? "";
    const block = /^\[(B\d{2})\]\(\S*\/issues\/(\d+)\)$/.exec(cell("#"));
    if (block !== null && head.includes("Size") && head.includes("Class")) {
      const size = Number(cell("Size"));
      const spent = Number(cell("Agent-hours"));
      if (!(size > 0) || !(spent > 0)) throw new NotPlan("a block without a size or agent-hours");
      plan.blocks[block[1]] = { units: size, klass: cell("Class") };
      plan.tickets[block[2]] = block[1];
      units += size;
      hours += spent;
    }
    const rate = /^\$(\d+(?:\.\d+)?)$/.exec(cell("Per agent-hour"));
    if (rate !== null && head[0] === "Tier") for (const tier of cells[0].matchAll(/`([a-z]+)`/g)) plan.rates[tier[1]] ??= Number(rate[1]);
  }
  if (units === 0 || Object.keys(plan.rates).length === 0) throw new NotPlan("no table of blocks, or none of the rates");
  // The page rounds the hours of a block, so the constant is read from all of them together.
  plan.unitHours = Math.round((hours / units) * 10) / 10;
  return plan;
}

/**
 * The time at work of an agent, and of each worker that Hive counts under it for want of a start.
 * @param {Pick<Worker, "started" | "times" | "strays">} worker
 * @param {number} [gap]
 * @returns {number}
 */
export function atWork(worker, gap = GAP_MS) {
  let sum = 0;
  for (const [index, times] of [worker.times, ...worker.strays].entries()) {
    let before = index > 0 || worker.started === null ? Number.NaN : Date.parse(worker.started);
    for (const at of times) {
      // A start that is not known, or that comes after a request, begins nothing.
      if (at - before > 0 && at - before <= gap) sum += at - before;
      before = at;
    }
  }
  return sum;
}

/** @returns {Spent} */
const nothing = () => ({ agents: 0, untimed: 0, ms: 0, split: 0, micros: 0n, unpriced: 0, requests: 0 });

/** Whether an agent has a request whose time Hive does not hold. */
const isUntimed = (/** @type {Worker} */ worker) => worker.times.length + worker.strays.flat().length < worker.requests;

/**
 * @param {Spent} sum changed in place
 * @param {Worker} worker
 */
function add(sum, worker) {
  sum.agents += 1;
  if (isUntimed(worker)) sum.untimed += 1;
  sum.ms += atWork(worker);
  sum.split += worker.model + worker.tools;
  sum.micros += worker.micros;
  sum.unpriced += worker.unpriced;
  sum.requests += worker.requests;
}

/** @typedef {{ kind: "block", block: string, by: By } | { kind: "served" } | { kind: "unnamed" }} Match */

/**
 * The match of every agent of a run, by its id.
 * @param {History} run
 * @param {Plan} plan
 * @param {Record<string, string>} given
 * @returns {{ matches: Map<string, Match>, under: Map<string, Worker[]> }} and the agents under each
 */
export function matchesOf(run, plan, given = {}) {
  const byId = new Map(run.workers.map((worker) => [worker.id, worker]));
  /** The agents above one, the nearest first; a loop of parents, which Hive never gives, ends. */
  const above = (/** @type {Worker} */ worker) => {
    /** @type {Worker[]} */
    const found = [];
    for (let at = byId.get(worker.parent ?? ""); at !== undefined && at !== worker && !found.includes(at); at = byId.get(at.parent ?? "")) found.push(at);
    return found;
  };
  /** @type {Map<string, Worker[]>} */
  const under = new Map(run.workers.map((worker) => [worker.id, []]));
  /** @type {Map<string, { blocks: string[], by: By }>} */
  const own = new Map();
  for (const worker of run.workers) {
    for (const parent of above(worker)) under.get(parent.id)?.push(worker);
    const root = !byId.has(worker.parent ?? "");
    /** @type {[By, string[]][]} */
    const sources = [
      ["given", [worker.id, ...worker.ids].filter((id) => Object.hasOwn(given, id)).map((id) => given[id])],
      ["agent", [worker.name]],
      ["run", root ? [run.name] : []],
      ["ticket", root && run.ticket !== null && Object.hasOwn(plan.tickets, run.ticket) ? [plan.tickets[run.ticket]] : []],
      ["folder", worker.folders],
      ["title", worker.titles],
    ];
    for (const [by, texts] of run.unplaced ? sources.slice(0, 1) : sources) {
      const blocks = [...new Set(texts.flatMap((text) => blocksIn(text, plan.blocks)))];
      if (blocks.length > 0) {
        own.set(worker.id, { blocks, by });
        break;
      }
    }
  }
  /** @type {Map<string, Match>} */
  const matches = new Map();
  /** @type {(worker: Worker) => Match} */
  const named = (worker) => {
    const said = own.get(worker.id);
    const below = new Set((under.get(worker.id) ?? []).flatMap((one) => own.get(one.id)?.blocks ?? []));
    if (said?.blocks.length === 1 && (said.by === "given" || [...below].every((block) => block === said.blocks[0]))) return { kind: "block", block: said.blocks[0], by: said.by };
    return said !== undefined || below.size > 0 ? { kind: "served" } : { kind: "unnamed" };
  };
  for (const worker of run.workers) {
    let match = named(worker);
    if (match.kind !== "block" && !own.has(worker.id)) {
      // The nearest agent above that says anything decides: one block, or none where it served several.
      const near = above(worker).map(named).find((one) => one.kind !== "unnamed");
      const below = (under.get(worker.id) ?? []).flatMap((one) => own.get(one.id)?.blocks ?? []);
      if (near?.kind === "block" && below.every((block) => block === near.block)) match = { kind: "block", block: near.block, by: "parent" };
    }
    matches.set(worker.id, match);
  }
  return { matches, under };
}

/** The name of a model where it is one that can stand in a text: another may hold a path or an account. */
const modelName = (/** @type {string | null} */ model) => (model === null ? "unknown" : /^[A-Za-z0-9.-]+$/.test(model) ? model : "other");

/** The one value of a list whose values are all the same, or `mixed`. */
const oneOf = (/** @type {string[]} */ values) => (new Set(values).size === 1 ? values[0] : "mixed");

/**
 * The measured time and cost of each block, and of what is matched to none.
 * @param {History[]} runs
 * @param {Plan} plan
 * @param {Record<string, string>} [given] blocks by an id of an agent, each a block of the plan
 * @param {Missed} [missed]
 * @returns {Measured}
 */
export function measure(runs, plan, given = {}, missed = { unread: 0, older: false, elsewhere: 0 }) {
  const started = runs.flatMap((run) => run.workers.flatMap((worker) => (worker.started === null ? [] : [worker.started.slice(0, 10)]))).sort();
  const ids = new Set(runs.flatMap((run) => run.workers.flatMap((worker) => [worker.id, ...worker.ids])));
  /** @type {Measured} */
  const measured = {
    over: { runs: runs.length, agents: 0, going: 0, strays: 0, first: started[0] ?? null, last: started.at(-1) ?? null, unread: missed.unread, elsewhere: missed.elsewhere, unplaced: { runs: 0, ms: 0, micros: 0n }, unused: Object.keys(given).filter((id) => !ids.has(id)).length, byGap: Object.fromEntries(OTHER_GAPS.map((gap) => [String(gap / 60_000), runs.reduce((sum, run) => sum + run.workers.reduce((of, worker) => of + atWork(worker, gap), 0), 0)])) },
    all: nothing(),
    blocks: {},
    matched: nothing(),
    served: nothing(),
    unspread: { ms: 0, micros: 0n },
    unnamed: nothing(),
    tiers: {},
    models: {},
  };
  const block = (/** @type {string} */ id) => (measured.blocks[id] ??= { own: nothing(), reviews: nothing(), spread: { ms: 0, micros: 0n }, runs: 0, by: {}, first: null, last: null, cut: missed.older });
  for (const run of runs) {
    const { matches, under } = matchesOf(run, plan, given);
    if (run.unplaced) {
      measured.over.unplaced.runs += 1;
      for (const worker of run.workers) {
        measured.over.unplaced.ms += atWork(worker);
        measured.over.unplaced.micros += worker.micros;
      }
    }
    /** @type {Set<string>} */
    const seen = new Set();
    for (const worker of run.workers) {
      const match = /** @type {Match} */ (matches.get(worker.id));
      measured.over.agents += 1;
      if (worker.going) measured.over.going += 1;
      measured.over.strays += worker.strays.length;
      add(measured.all, worker);
      if (worker.used.length > 0) {
        add((measured.tiers[oneOf(worker.used.map((used) => used.tier ?? "untiered"))] ??= nothing()), worker);
        add((measured.models[oneOf(worker.used.map((used) => modelName(used.model)))] ??= nothing()), worker);
      }
      if (match.kind === "unnamed") add(measured.unnamed, worker);
      if (match.kind === "block") {
        const of = block(match.block);
        add(measured.matched, worker);
        add(of.own, worker);
        if (REVIEW.test(worker.name) || REVIEW.test(worker.role ?? "")) add(of.reviews, worker);
        of.by[match.by] = (of.by[match.by] ?? 0) + 1;
        if (!seen.has(match.block)) of.runs += 1;
        seen.add(match.block);
        const day = worker.started?.slice(0, 10) ?? null;
        if (day !== null) {
          if (of.first === null || day < of.first) of.first = day;
          if (of.last === null || day > of.last) of.last = day;
          of.cut = missed.older || of.first === measured.over.first;
        }
      }
      if (match.kind === "served") {
        add(measured.served, worker);
        const ms = atWork(worker);
        /** @type {Map<string | null, number>} */
        const weights = new Map();
        let whole = 0;
        for (const one of under.get(worker.id) ?? []) {
          const its = matches.get(one.id);
          if (its?.kind === "served") continue;
          const to = its?.kind === "block" ? its.block : null;
          const work = atWork(one);
          weights.set(to, (weights.get(to) ?? 0) + work);
          whole += work;
        }
        let msLeft = ms;
        let microsLeft = worker.micros;
        // Where the time of an agent there is not known in full, no share is known.
        const known = whole > 0 && !(under.get(worker.id) ?? []).some(isUntimed);
        for (const [to, weight] of weights) {
          if (to === null || !known) continue;
          // Rounded down, so that the shares never pass the whole: the rest is spread over nothing.
          const part = { ms: Number((BigInt(ms) * BigInt(weight)) / BigInt(whole)), micros: (worker.micros * BigInt(weight)) / BigInt(whole) };
          const of = block(to);
          of.spread.ms += part.ms;
          of.spread.micros += part.micros;
          msLeft -= part.ms;
          microsLeft -= part.micros;
        }
        measured.unspread.ms += msLeft;
        measured.unspread.micros += microsLeft;
      }
    }
  }
  measured.blocks = Object.fromEntries(Object.entries(measured.blocks).sort(([a], [b]) => (a < b ? -1 : 1)));
  return measured;
}

/** A share from 0 to 1 of a whole, or null of nothing. */
const share = (/** @type {number | bigint} */ part, /** @type {number | bigint} */ whole) => (Number(whole) === 0 ? null : Number(part) / Number(whole));

const tenth = (/** @type {number} */ value) => Math.round(value * 10) / 10;

/** Dollars of an agent-hour, to the cent, or null without time. */
const perHour = (/** @type {{ ms: number, micros: bigint }} */ spent) => (spent.ms === 0 ? null : Number(dollars((spent.micros * BigInt(HOUR)) / BigInt(spent.ms))));

/**
 * @typedef {object} Proposal
 * @property {{ now: number, own: number | null, spread: number | null, most: number | null, proposed: number | null, why: string }} unitHours
 *   the hours of a unit by the plan, by the matched agents alone, with what was spread, with all that
 *   is of no block too, and the proposed
 * @property {{ blocks: string[], units: number, share: number | null }} rests the blocks it rests on,
 *   and the share that their hours have of those and of the hours of no block together
 * @property {Record<string, string>} leftOut why a measured block is not among them
 * @property {Record<string, { now: number, measured: number | null, hours: number, atLeast: boolean, proposed: number | null }>} rates
 *   dollars per agent-hour by tier, `atLeast` where requests of unknown cost are missing in it
 * @property {{ measured: number | null, hours: number, atLeast: boolean }} untiered of the agents whose tier nobody chose
 * @property {Record<string, { blocks: number, low: number, high: number, proposed: boolean }>} classes
 *   the lowest and the highest hours of a unit of the blocks of a class, as a part of the measured one
 */

/**
 * The constants that the measured figures would give, each only where they carry it.
 * @param {Measured} measured
 * @param {Plan} plan
 * @param {string[] | null} [finished] the blocks that the caller says are finished
 * @returns {Proposal}
 */
export function proposal(measured, plan, finished = null) {
  /** @type {Record<string, string>} */
  const leftOut = {};
  /** @type {string[]} */
  const base = [];
  for (const [id, of] of Object.entries(measured.blocks)) {
    if (finished !== null && !finished.includes(id)) leftOut[id] = "not said to be finished";
    else if (of.cut) leftOut[id] = "seen on the first day that was read, or older runs were left out, so it may have begun before";
    else if (of.own.untimed > 0) leftOut[id] = `the time of ${of.own.untimed} of its agents is not known in full`;
    else if (of.own.ms === 0) leftOut[id] = "no time of an agent of its own";
    else base.push(id);
  }
  const units = base.reduce((sum, id) => sum + plan.blocks[id].units, 0);
  const own = base.reduce((sum, id) => sum + measured.blocks[id].own.ms, 0);
  const spread = base.reduce((sum, id) => sum + measured.blocks[id].spread.ms, 0);
  const loose = measured.unnamed.ms + measured.unspread.ms;
  const theirs = share(own + spread, own + spread + loose);
  const withSpread = units === 0 ? null : (own + spread) / HOUR / units;
  let why = "";
  if (withSpread === null) why = "no block to rest on";
  else if (finished === null) why = "nobody said which blocks are finished";
  else if (base.length < FEWEST) why = `fewer than ${FEWEST} blocks to rest on`;
  else if (own + spread < LEAST_HOURS * HOUR) why = `less than ${LEAST_HOURS} hours to rest on`;
  else if (measured.unnamed.untimed + measured.served.untimed > 0) why = "the time of agents of no block, or of several, is not known in full";
  else if (theirs === null || theirs < ENOUGH) why = `the hours of its blocks are less than ${ENOUGH * 100} % of them and of those of no block`;
  else if (tenth(withSpread) === 0) why = "it rounds to nothing";
  const carries = why === "";
  /** @type {Proposal["rates"]} */
  const rates = {};
  for (const [tier, now] of Object.entries(plan.rates)) {
    const spent = measured.tiers[tier] ?? nothing();
    const each = perHour(spent);
    const sound = spent.unpriced === 0 && spent.untimed === 0 && spent.ms >= LEAST_HOURS * HOUR && (each ?? 0) > 0;
    rates[tier] = { now, measured: each, hours: tenth(spent.ms / HOUR), atLeast: spent.unpriced > 0, proposed: sound ? each : null };
  }
  const untiered = measured.tiers.untiered ?? nothing();
  /** @type {Proposal["classes"]} */
  const classes = {};
  if (withSpread !== null) {
    for (const klass of [...new Set(base.map((id) => plan.blocks[id].klass))].sort()) {
      const parts = base.filter((id) => plan.blocks[id].klass === klass).map((id) => (measured.blocks[id].own.ms + measured.blocks[id].spread.ms) / HOUR / plan.blocks[id].units / withSpread);
      const low = tenth(Math.min(...parts));
      classes[klass] = { blocks: parts.length, low, high: tenth(Math.max(...parts)), proposed: carries && parts.length >= FEWEST && low > 0 };
    }
  }
  return {
    unitHours: { now: plan.unitHours, own: units === 0 ? null : tenth(own / HOUR / units), spread: withSpread === null ? null : tenth(withSpread), most: units === 0 ? null : tenth((own + spread + loose) / HOUR / units), proposed: carries && withSpread !== null ? tenth(withSpread) : null, why },
    rests: { blocks: base, units, share: theirs },
    leftOut,
    rates,
    untiered: { measured: perHour(untiered), hours: tenth(untiered.ms / HOUR), atLeast: untiered.unpriced > 0 },
    classes,
  };
}

const hoursOf = (/** @type {number} */ ms) => (ms / HOUR).toFixed(1);
const percent = (/** @type {number | null} */ part) => (part === null ? "none" : `${(part * 100).toFixed(1)} %`);
const money = (/** @type {bigint} */ micros, /** @type {number} */ unpriced = 0) => `${unpriced > 0 ? "at least " : ""}$${dollars(micros)}`;
const figure = (/** @type {number | null} */ value, before = "") => (value === null ? "not measured" : `${before}${value}`);

/**
 * The measured figures and the proposal as a text, which holds numbers, days, the numbers of blocks,
 * and the names of tiers and models, and nothing else of what was read.
 * @param {Measured} measured
 * @param {Proposal} proposed
 * @param {Plan} plan
 * @returns {string}
 */
export function says(measured, proposed, plan) {
  const { all, over } = measured;
  const part = (/** @type {string} */ what, /** @type {{ ms: number, micros: bigint, unpriced?: number, agents?: number }} */ spent) =>
    `| ${what} | ${spent.agents ?? ""} | ${hoursOf(spent.ms)} | ${percent(share(spent.ms, all.ms))} | ${money(spent.micros, spent.unpriced)} | ${percent(share(spent.micros, all.micros))} |`;
  const lines = [
    `An agent-hour is one hour in which one agent was at work: from its start to its first request, and from each of its requests to its next, where that is no longer than ${GAP_MS / 60_000} minutes. A wait up to that long counts too, which the agent-hour of the plan leaves out. Agents beside each other count each.`,
    "",
    `Read: ${over.runs} runs with ${over.agents} agents that started from ${over.first ?? "no day"} to ${over.last ?? "no day"}, ${over.going} of them without an end. ${over.strays} more workers have no start that Hive holds, and their hours and cost stand on the agents of their sessions. What was done before the first day, or where Hive did not see it, is in no figure.`,
    ...(over.elsewhere + over.unplaced.runs > 0
      ? [`${over.elsewhere} runs of another repository were left out. For a folder of ${over.unplaced.runs} runs Hive recorded no repository, so they may be of this one or not: they are counted, with ${hoursOf(over.unplaced.ms)} agent-hours and ${money(over.unplaced.micros)}, and stand as of no block but where a match names them.`]
      : []),
    `Of ${all.requests} requests ${all.unpriced} are of unknown cost and stand in no sum; of ${all.untimed} agents the time of a request is not held, so their time is not known in full; ${over.unread} items of the log did not read.${over.unused > 0 ? ` ${over.unused} of the given matches name nothing that was read.` : ""}`,
    `With another bound than ${GAP_MS / 60_000} minutes all agent-hours are: ${Object.entries(over.byGap).map(([minutes, ms]) => `${hoursOf(ms)} at ${minutes} minutes`).join(", ")}. Hive's own split of the time gives ${hoursOf(all.split)}, which is too low where workers share a session.`,
    "",
    "| Matched to | Agents | Agent-hours | Share | Cost | Share |",
    "|---|---|---|---|---|---|",
    part("one block", measured.matched),
    part("several blocks: a coordinator", measured.served),
    part("of these, spread over no block", measured.unspread),
    part("no block", measured.unnamed),
    part("all", all),
    "",
    "| Block | Agents | Runs | Matched by | Agent-hours, own | of these reviews | Spread on it | Cost, own | Spread on it | Planned units | First day |",
    "|---|---|---|---|---|---|---|---|---|---|---|",
    ...Object.entries(measured.blocks).map(
      ([id, of]) =>
        `| ${id} | ${of.own.agents} | ${of.runs} | ${Object.entries(of.by).map(([by, n]) => `${by} ${n}`).join(", ")} | ${hoursOf(of.own.ms)} | ${hoursOf(of.reviews.ms)} | ${hoursOf(of.spread.ms)} | ${money(of.own.micros, of.own.unpriced)} | ${money(of.spread.micros)} | ${plan.blocks[id].units} | ${of.first ?? ""}${of.cut ? ", or before" : ""} |`,
    ),
    "",
    "| Model of an agent's requests | Agents | Agent-hours | Cost | Per agent-hour |",
    "|---|---|---|---|---|",
    ...Object.entries(measured.models).map(([model, spent]) => `| ${model} | ${spent.agents} | ${hoursOf(spent.ms)} | ${money(spent.micros, spent.unpriced)} | ${figure(perHour(spent), "$")} |`),
    "",
    "| Constant | Now | Measured | Proposed |",
    "|---|---|---|---|",
    `| agent-hours of a unit | ${proposed.unitHours.now} | ${proposed.unitHours.spread === null ? figure(null) : `at least ${proposed.unitHours.spread}, own alone ${proposed.unitHours.own}, at most ${proposed.unitHours.most}`} | ${proposed.unitHours.proposed ?? `stays: ${proposed.unitHours.why}`} |`,
    ...Object.entries(proposed.rates).map(([tier, rate]) => `| dollars per agent-hour, ${tier} | ${rate.now} | ${rate.atLeast ? "at least " : ""}${figure(rate.measured)}, over ${rate.hours} h | ${rate.proposed ?? "stays"} |`),
    `| dollars per agent-hour, no tier chosen | | ${proposed.untiered.atLeast ? "at least " : ""}${figure(proposed.untiered.measured)}, over ${proposed.untiered.hours} h | no constant |`,
    ...Object.entries(proposed.classes).map(([klass, range]) => `| range of class ${klass} | | ${range.low} to ${range.high}, over ${range.blocks} blocks | ${range.proposed ? `${range.low} to ${range.high}` : "stays"} |`),
    "",
    `The agent-hours of a unit rest on ${proposed.rests.blocks.length} blocks with ${proposed.rests.units} planned units${proposed.rests.blocks.length > 0 ? ` (${proposed.rests.blocks.join(", ")})` : ""}. Of their hours and those of no block together ${percent(proposed.rests.share)} are theirs.`,
    ...Object.entries(proposed.leftOut).map(([id, reason]) => `Left out: ${id}, ${reason}.`),
  ];
  return lines.join("\n") + "\n";
}
