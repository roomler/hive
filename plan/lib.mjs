// Loads the blocks and the ownership map, checks them, and computes what the plan page and the tickets show:
// size, agent-hours by tier, cost, wall clock, waves, and a calendar for a given width.
// No dependencies. Nothing here calls a model or a network.
import fs from "node:fs";
import { UNIT_HOURS, RATES, TIERS, MIXES, CLASSES, FINDINGS_SHARE, WALL, DAY_HOURS, PHASES } from "./rates.mjs";
import { parseMap, ownsOf } from "./owner.mjs";
import foundations from "./blocks/0-foundations.mjs";
import see from "./blocks/1-see.mjs";
import steer from "./blocks/2-steer.mjs";
import launch from "./blocks/3-launch.mjs";
import spread from "./blocks/4-spread.mjs";
import know from "./blocks/5-know.mjs";

const sum = (a) => a.reduce((x, y) => x + y, 0);
const round = (x, step = 1) => Math.round(x / step) * step;

export const LAYERS = ["static", "unit", "property", "contract", "replay", "snapshot", "component", "integration", "end to end", "node", "live", "soak", "fuzz", "mutation"];
const CHECKERS = ["script", "verifier", "person", "node"];
const LONG_DASH = new RegExp("[" + String.fromCharCode(0x2013, 0x2014) + "]");

// The paths of every block are written in one place, plan/owners.toml, and nowhere in the block files.
export const readOwners = () => parseMap(fs.readFileSync(new URL("./owners.toml", import.meta.url), "utf8"));

// The blocks of its phase that an acceptance leaves to the acceptance of the next phase.
export const laterOf = (b) => (b && b.accept && b.accept.later) || [];

// What is wrong with the blocks that the acceptances leave to the next one, as sentences. A block left
// to the next acceptance is a block of the same phase and no acceptance, and the last phase has no next.
export function laterProblems(blocks) {
  const byId = Object.fromEntries(blocks.map((b) => [b.id, b]));
  const accept = {};
  for (const b of blocks) if (b.accept) accept[b.phase] = b;
  const problems = [];
  for (const b of blocks) {
    for (const id of laterOf(b)) {
      if (!byId[id] || byId[id].phase !== b.phase || byId[id].accept) problems.push(`${b.id}: leaves ${id} to the next acceptance, which is no block of its phase`);
    }
    if (laterOf(b).length && !accept[b.phase + 1]) problems.push(`${b.id}: leaves blocks to the next acceptance, and its phase is the last`);
  }
  return problems;
}

// The day on which the phase of a block was postponed, or null. The mark is in plan/rates.mjs.
export const postponedOn = (b) => PHASES[b.phase].postponed || null;

// The blocks of the phases that are not postponed: what is built now, and what the calendar holds.
export const current = (plan) => plan.blocks.filter((b) => !postponedOn(b));

// What is wrong with the marks of the postponed phases, as sentences.
export const postponedProblems = (phases) => phases.filter((ph, i) => i > 0 && phases[i - 1].postponed && !ph.postponed).map((ph) => `phase ${ph.n}: follows a postponed phase and is not postponed`);

// The acceptance whose days of use those of this one may run inside, or null.
export const insideOf = (plan, b) => (b.accept && b.accept.inside ? plan.accept[b.phase - 1] : null);

// What an acceptance starts after, in words: every block of its phase but those it leaves to the next
// acceptance, and the blocks that the acceptance before it left to it. `name` writes a block.
export function acceptAfter(plan, b, name) {
  const but = laterOf(b);
  const left = laterOf(plan.accept[b.phase - 1]);
  const inside = insideOf(plan, b);
  return `every block of phase ${b.phase}${but.length ? " but " + but.map(name).join(", ") : ""}${left.length ? ", and " + left.map(name).join(", ") + " of phase " + (b.phase - 1) : ""}${inside ? ", and all that " + name(inside.id) + " starts after" : ""}`;
}

export function load() {
  const owners = readOwners();
  // A block that joins the plan later takes the next free number and stands in the file of its phase, so
  // the blocks are put into the order of their ids here.
  const source = [...foundations, ...see, ...steer, ...launch, ...spread, ...know].sort((a, b) => (a.id < b.id ? -1 : a.id > b.id ? 1 : 0));
  const blocks = source.map((b) => ({
    after: [], labels: [], out: [], constraints: [], needs: [], platforms: [], open: [], refs: [], tests: [], ...b, owns: ownsOf(owners, b.id),
  }));
  const byId = Object.fromEntries(blocks.map((b) => [b.id, b]));
  const problems = [];
  for (const b of source) if (Object.hasOwn(b, "owns")) problems.push(`${b.id}: the paths of a block are written in plan/owners.toml, not in the block`);
  for (const id of Object.keys(owners.blocks)) if (!byId[id]) problems.push(`plan/owners.toml: ${id} is not a block`);
  if (!byId[owners.scaffold]) problems.push(`plan/owners.toml: scaffold names ${owners.scaffold}, which is not a block`);
  const seen = new Set();
  blocks.forEach((b, i) => {
    if (seen.has(b.id)) problems.push(`${b.id}: id used twice`);
    seen.add(b.id);
    if (b.id !== "B" + String(i + 1).padStart(2, "0")) problems.push(`${b.id}: ids have to be in order, without a gap`);
    for (const k of ["title", "goal", "area", "klass", "mix"]) if (!b[k]) problems.push(`${b.id}: no ${k}`);
    if (!CLASSES[b.klass]) problems.push(`${b.id}: unknown class ${b.klass}`);
    if (!MIXES[b.mix]) problems.push(`${b.id}: unknown mix ${b.mix}`);
    if (!b.tasks || !b.tasks.length) problems.push(`${b.id}: no tasks`);
    for (const [n] of b.tasks || []) if (!(n > 0) || (n * 2) % 1 !== 0) problems.push(`${b.id}: a task size has to be a multiple of 0.5`);
    if (!b.done || !b.done.length) problems.push(`${b.id}: no checklist`);
    if (!b.tests.length) problems.push(`${b.id}: no tests`);
    if (!b.owns.length && !b.accept) problems.push(`${b.id}: owns no path in plan/owners.toml`);
    if (!b.refs.length) problems.push(`${b.id}: no references`);
    if (!(b.lanes >= 1)) problems.push(`${b.id}: no lanes`);
    if (!(b.person >= 0)) problems.push(`${b.id}: no person time`);
    for (const d of [...b.deps, ...b.after]) {
      if (!byId[d]) problems.push(`${b.id}: depends on unknown ${d}`);
      else if (byId[d].phase > b.phase) problems.push(`${b.id}: depends on ${d} of a later phase`);
    }
    for (const [by] of b.done || []) if (!CHECKERS.includes(by)) problems.push(`${b.id}: unknown checker ${by}`);
    if (!(b.done || []).some(([by]) => by === "script" || by === "node")) problems.push(`${b.id}: no checklist line that a script or a node can tick`);
    for (const [layer] of b.tests) if (!LAYERS.includes(layer)) problems.push(`${b.id}: unknown test layer ${layer}`);
    if (b.phase >= 1 && !b.tests.some(([layer]) => ["integration", "end to end", "node", "live"].includes(layer))) problems.push(`${b.id}: no integration or end-to-end test`);
    if (LONG_DASH.test(JSON.stringify(b))) problems.push(`${b.id}: holds an en or em dash`);
    // the two labels follow from the block itself: a checklist line for a real node, notes per operating system
    const marks = new Set(b.labels);
    for (const l of marks) if (!["platform", "nodes"].includes(l)) problems.push(`${b.id}: unknown label ${l}`);
    if ((b.done || []).some(([by]) => by === "node")) marks.add("nodes");
    else if (marks.has("nodes")) problems.push(`${b.id}: labelled nodes, with no checklist line for a node`);
    if (b.platforms.length) marks.add("platform");
    b.labels = ["platform", "nodes"].filter((l) => marks.has(l));
  });
  // acceptance blocks: one per phase from 1 on, depending on everything of its phase and on the acceptance before it.
  // `accept.later` names blocks of its phase that it does not start after. Each of them is closed before the
  // acceptance of the next phase starts instead, which then starts after it.
  // `accept.inside` lets the days of use of an acceptance run inside those of the one before it. It then starts
  // after all that the one before it starts after, and joins that one: it is not closed before it.
  const accept = {};
  for (const b of blocks) if (b.accept) accept[b.phase] = b;
  for (const p of PHASES) if (p.n >= 1 && !accept[p.n]) problems.push(`phase ${p.n}: no acceptance block`);
  problems.push(...laterProblems(blocks), ...postponedProblems(PHASES), ...noPhaseGateProblems(blocks), ...builtFromFreezeProblems(PHASES));
  for (const b of blocks) {
    b.depsOwn = [...b.deps];
    if (!b.accept) continue;
    const mine = blocks.filter((x) => x.phase === b.phase && x.id !== b.id && !laterOf(b).includes(x.id)).map((x) => x.id);
    const left = laterOf(accept[b.phase - 1]);
    const prev = accept[b.phase - 1];
    if (b.accept.inside && !prev) { problems.push(`${b.id}: its days of use have no acceptance before it to run inside`); continue; }
    b.deps = [...new Set([...b.deps, ...mine, ...(b.accept.inside ? prev.deps : prev ? [prev.id] : []), ...left])];
    if (b.accept.inside) b.after = [...b.after, prev.id];
  }
  const freeze = blocks.find((b) => b.freeze);
  if (!freeze) problems.push("no block declares the contract freeze");
  // cycles, over what has to be merged first and what has to be joined
  const state = {};
  const visit = (id, path) => {
    if (state[id] === 2) return;
    if (state[id] === 1) { problems.push(`cycle: ${[...path, id].join(" > ")}`); return; }
    state[id] = 1;
    for (const d of [...byId[id].deps, ...byId[id].after]) if (byId[d]) visit(d, [...path, id]);
    state[id] = 2;
  };
  for (const b of blocks) visit(b.id, []);
  if (problems.length) throw new Error("The plan does not hold together:\n  " + problems.join("\n  "));
  return { blocks, byId, accept, freeze, owners };
}

// Size, hours, cost and wall clock of every block.
export function estimate(plan) {
  const { blocks } = plan;
  for (const b of blocks) {
    b.own = sum(b.tasks.map((t) => t[0]));
    b.units = b.own;
    b.findings = 0;
  }
  for (const b of blocks) {
    if (!b.accept) continue;
    const phaseUnits = sum(blocks.filter((x) => x.phase === b.phase && !x.accept).map((x) => x.units));
    b.findings = round(phaseUnits * FINDINGS_SHARE, 0.5);
    b.units = b.own + b.findings;
  }
  for (const b of blocks) {
    b.hours = b.units * UNIT_HOURS;
    const mix = MIXES[b.mix];
    b.tierHours = Object.fromEntries(TIERS.filter((t) => mix[t]).map((t) => [t, b.hours * mix[t]]));
    b.cost = sum(Object.entries(b.tierHours).map(([t, h]) => h * RATES[t]));
    b.costLow = b.cost * CLASSES[b.klass].low;
    b.costHigh = b.cost * CLASSES[b.klass].high;
    b.costAtMax = b.hours * RATES.max;
    b.hoursLow = b.hours * CLASSES[b.klass].low;
    b.hoursHigh = b.hours * CLASSES[b.klass].high;
    const build = WALL.fixedHours + (b.units * WALL.hoursPerUnitPerWorker) / b.lanes;
    b.wall = b.accept ? Math.max(build, b.accept.days * DAY_HOURS) : build;
    b.agents = b.accept ? 2 : b.lanes + 1;
  }
  return plan;
}

// What is wrong with the marks of the blocks that wait for the acceptance of no phase, as sentences. The mark
// `noPhaseGate` stands on the block and holds the day on which the person said so. A block of a phase before
// the third waits for no acceptance anyway, and an acceptance waits for the one before it.
export const noPhaseGateProblems = (blocks) => blocks.filter((b) => b.noPhaseGate && (b.accept || b.phase < 3 || !/^\d{4}-\d{2}-\d{2}$/.test(b.noPhaseGate)))
  .map((b) => `${b.id}: the mark noPhaseGate is the day of a decision, on a block that would wait for the acceptance of a phase`);

// What is wrong with the marks of the phases that are built from the freeze on, as sentences. The mark
// `builtFromFreeze` stands on the phase, in plan/rates.mjs, and holds the day on which the person said so. The
// blocks of a phase before the third wait for no acceptance anyway.
export const builtFromFreezeProblems = (phases) => phases.filter((ph) => ph.builtFromFreeze && (ph.n < 3 || !/^\d{4}-\d{2}-\d{2}$/.test(ph.builtFromFreeze)))
  .map((ph) => `phase ${ph.n}: the mark builtFromFreeze is the day of a decision, on a phase that would wait for the acceptance of another`);

// The block that has to be done before a block of this phase may be built.
// "ahead": the order that was decided. A block may be built while the phase before its own is still being accepted,
// and no earlier (decision D25), but for two marks: a block with `noPhaseGate`, and a block of a phase with
// `builtFromFreeze`, wait for the freeze alone.
// "gated": the same order without the mark of the phase. For comparison only.
// "strict": a phase is built only when the one before it is accepted, without any exception. For comparison only.
export function gateOf(plan, b, rule = "ahead") {
  if (b.accept || b.phase === 0) return null;
  if (rule !== "strict" && b.noPhaseGate) return plan.freeze.id;
  if (rule === "ahead" && PHASES[b.phase].builtFromFreeze) return plan.freeze.id;
  const need = rule === "strict" ? b.phase - 1 : b.phase - 2;
  if (need >= 1) return plan.accept[need].id;
  return plan.freeze.id;
}

// Everything that has to be merged before a block starts: its own dependencies and its gate.
export function before(plan, b, rule = "ahead") {
  const g = gateOf(plan, b, rule);
  return g && !b.deps.includes(g) ? [...b.deps, g] : [...b.deps];
}

// Every block that is merged before a block is: what it starts after, and what those start after.
// With `joins`, what the block joins counts as well: it may start before such a block is merged, and
// cannot finish before it.
export function earlier(plan, id, joins = false, seen = new Set()) {
  const b = plan.byId[id];
  for (const d of [...before(plan, b), ...(joins ? b.after : [])]) {
    if (seen.has(d)) continue;
    seen.add(d);
    earlier(plan, d, joins, seen);
  }
  return seen;
}

// An acceptance whose days of use run inside those of another stands in a wave after it, because it closes after it.
export function waves(plan, rule = "ahead") {
  const level = {};
  const of = (id) => {
    if (level[id] !== undefined) return level[id];
    const b = plan.byId[id];
    const pre = [...before(plan, b, rule), ...(b.accept ? b.after : [])];
    level[id] = pre.length ? 1 + Math.max(...pre.map(of)) : 0;
    return level[id];
  };
  for (const b of plan.blocks) b.wave = of(b.id);
  return plan;
}

// A calendar: which block runs when, with at most `width` agents at work. The postponed phases are not in it.
// With `early`, that many agents are at work until phase 1 is built, and `width` after that.
export function schedule(plan, { width, rule = "ahead", early = null }) {
  const { byId } = plan;
  const blocks = current(plan);
  const phases = PHASES.filter((ph) => !ph.postponed);
  const pre = Object.fromEntries(blocks.map((b) => [b.id, before(plan, b, rule)]));
  // priority: the longest chain of wall clock that still hangs on a block
  const succ = Object.fromEntries(blocks.map((b) => [b.id, []]));
  for (const b of blocks) for (const d of [...pre[b.id], ...b.after]) succ[d].push(b.id);
  const tail = {};
  const tailOf = (id) => (tail[id] !== undefined ? tail[id] : (tail[id] = byId[id].wall + Math.max(0, ...succ[id].map(tailOf))));
  blocks.forEach((b) => tailOf(b.id));

  const start = {}, end = {}, cause = {};
  const running = []; // { id, until, agents, join }
  const parked = new Set();
  let t = 0, used = 0, peak = 0, agentHours = 0, room = 0, guard = 0;
  const done = (id) => end[id] !== undefined;
  const firstBuilt = () => blocks.every((b) => b.phase > 1 || b.accept || done(b.id));
  while (blocks.some((b) => !done(b.id))) {
    if (++guard > 100000) throw new Error("the calendar does not end");
    const cap = early && !firstBuilt() ? early : width;
    // a block whose late inputs have arrived takes a short join
    for (const id of [...parked]) {
      const b = byId[id];
      if (b.after.every(done) && (used + 2 <= cap || used === 0)) {
        parked.delete(id);
        running.push({ id, until: t + WALL.joinHours, agents: 2, join: true });
        used += 2;
      }
    }
    const ready = blocks
      .filter((b) => start[b.id] === undefined && pre[b.id].every(done))
      .sort((a, b) => tail[b.id] - tail[a.id]);
    for (const b of ready) {
      const agents = Math.min(b.agents, cap);
      if (used + agents > cap && used > 0) continue;
      const wall = b.accept ? b.wall : b.wall * (b.agents / agents);
      start[b.id] = t;
      cause[b.id] = pre[b.id].slice().sort((x, y) => end[y] - end[x])[0] || null;
      running.push({ id: b.id, until: t + wall, agents });
      used += agents;
    }
    peak = Math.max(peak, used);
    if (!running.length) throw new Error("nothing can run at hour " + t.toFixed(1) + ": " + blocks.filter((b) => !done(b.id)).map((b) => b.id).join(" "));
    const next = Math.min(...running.map((r) => r.until));
    agentHours += used * (next - t);
    room += cap * (next - t);
    t = next;
    for (let i = running.length - 1; i >= 0; i--) {
      const r = running[i];
      if (r.until > t + 1e-9) continue;
      running.splice(i, 1);
      used -= r.agents;
      const b = byId[r.id];
      if (!r.join && !b.after.every(done)) parked.add(r.id);
      else {
        end[r.id] = t;
        if (r.join) cause[r.id] = b.after.slice().sort((x, y) => end[y] - end[x])[0];
      }
    }
    // an acceptance that waits for the one its days ran inside closes with it, and has nothing to join
    for (const id of [...parked]) {
      const b = byId[id];
      if (!b.accept || !b.after.every(done)) continue;
      parked.delete(id);
      end[id] = t;
      cause[id] = b.after.slice().sort((x, y) => end[y] - end[x])[0];
    }
  }
  const firstBuiltAt = Math.max(...blocks.filter((b) => b.phase <= 1 && !b.accept).map((b) => end[b.id]));
  const last = blocks.slice().sort((a, b) => end[b.id] - end[a.id])[0];
  const path = [];
  for (let id = last.id; id; id = cause[id]) path.unshift(id);
  const phaseOf = (pick) => Object.fromEntries(phases.map((p) => [p.n, Math.max(...blocks.filter((b) => b.phase === p.n && pick(b)).map((b) => end[b.id]))]));
  const phaseStart = Object.fromEntries(phases.map((p) => [p.n, Math.min(...blocks.filter((b) => b.phase === p.n).map((b) => start[b.id]))]));
  // the days of use, where a day that two phases are in use counts once
  let use = 0, until = 0;
  for (const b of blocks.filter((x) => x.accept).sort((x, y) => start[x.id] - start[y.id])) {
    const z = start[b.id] + b.accept.days * DAY_HOURS;
    use += Math.max(0, z - Math.max(start[b.id], until));
    until = Math.max(until, z);
  }
  return {
    width, rule, start, end, hours: t, days: t / DAY_HOURS, peak, path,
    phaseStart, phaseBuilt: phaseOf((b) => !b.accept), phaseEnd: phaseOf(() => true),
    use, busy: agentHours / room, slotHours: agentHours, firstBuiltAt,
  };
}

export function totals(blocks) {
  const tier = Object.fromEntries(TIERS.map((t) => [t, sum(blocks.map((b) => b.tierHours[t] || 0))]));
  return {
    blocks: blocks.length,
    units: sum(blocks.map((b) => b.units)),
    hours: sum(blocks.map((b) => b.hours)),
    hoursLow: sum(blocks.map((b) => b.hoursLow)),
    hoursHigh: sum(blocks.map((b) => b.hoursHigh)),
    tier,
    cost: sum(blocks.map((b) => b.cost)),
    costLow: sum(blocks.map((b) => b.costLow)),
    costHigh: sum(blocks.map((b) => b.costHigh)),
    costAtMax: sum(blocks.map((b) => b.costAtMax)),
    person: sum(blocks.map((b) => b.person)),
    tests: Object.fromEntries(LAYERS.map((l) => [l, sum(blocks.map((b) => b.tests.filter(([x]) => x === l).length))])),
  };
}

export function plan(rule = "ahead") {
  return waves(estimate(load()), rule);
}

// formatting shared by the page and the tickets
export const money = (x) => "$" + (x >= 1000 ? round(x, 10).toLocaleString("en-US") : String(round(x, x >= 100 ? 5 : 1)));
export const hours = (x) => (x >= 10 ? Math.round(x).toLocaleString("en-US") : String(round(x, 0.5))) + " h";
export const size = (x) => String(round(x, 0.5));
export const days = (h) => String(round(h / DAY_HOURS, 0.5));
export const dur = (h) => (h >= 2 * DAY_HOURS ? round(h / DAY_HOURS, 0.5) + " days" : h >= DAY_HOURS ? "1 day" : round(h, 0.5) + " h");
export const personTime = (m) => (m >= 90 ? round(m / 60, 0.5) + " h" : m + " min");
export const percent = (x) => Math.round(x * 100) + " %";
