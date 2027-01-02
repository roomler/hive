// Usage: node plan/render.mjs [--check]
// Writes the generated parts of docs/plan.md and docs/testing.md from the blocks and the rates.
// With --check it changes nothing and fails when a page is out of date.
import fs from "node:fs";
import path from "node:path";
import { fileURLToPath } from "node:url";
import { plan, totals, schedule, current, postponedOn, insideOf, gateOf, acceptAfter, money, hours, size, personTime, percent, LAYERS } from "./lib.mjs";
import { PHASES, WIDTHS, PROFILES, PROFILE, DAY_HOURS, RATES, TIERS, MIXES, CLASSES, UNIT_HOURS, FINDINGS_SHARE, REPO } from "./rates.mjs";

const root = path.resolve(path.dirname(fileURLToPath(import.meta.url)), "..");
const check = process.argv.includes("--check");
const p = plan("ahead");
const strict = plan("strict");
const gated = plan("gated");
const now = current(p); // the blocks of the phases that are not postponed
const phasesNow = PHASES.filter((ph) => !ph.postponed);
const phasesOff = PHASES.filter((ph) => ph.postponed);
const statePath = path.join(root, "plan", "tickets.json");
const state = fs.existsSync(statePath) ? JSON.parse(fs.readFileSync(statePath, "utf8")) : { tickets: {} };

const d1 = (h) => (h / DAY_HOURS).toFixed(1);
const ref = (id) => (state.tickets[id] ? `[${id}](https://github.com/${REPO}/issues/${state.tickets[id].number})` : id);
const range = (lo, hi, f) => `${f(lo)} to ${f(hi)}`;
const whole = (x) => Math.round(x).toLocaleString("en-US");
const table = (head, rows) => [`| ${head.join(" | ")} |`, `|${head.map(() => "---").join("|")}|`, ...rows.map((r) => `| ${r.join(" | ")} |`)].join("\n");

function summary() {
  const rows = PHASES.map((ph) => {
    const t = totals(p.blocks.filter((b) => b.phase === ph.n));
    return [`**${ph.n} · ${ph.name}**${ph.postponed ? ", postponed" : ""}`, t.blocks, size(t.units), `${whole(t.hours)} (${range(t.hoursLow, t.hoursHigh, whole)})`, `${money(t.cost)} (${range(t.costLow, t.costHigh, money)})`, money(t.costAtMax), personTime(t.person)];
  });
  const sum = (name, list) => {
    const t = totals(list);
    rows.push([`**${name}**`, `**${t.blocks}**`, `**${size(t.units)}**`, `**${whole(t.hours)}** (${range(t.hoursLow, t.hoursHigh, whole)})`, `**${money(t.cost)}** (${range(t.costLow, t.costHigh, money)})`, `**${money(t.costAtMax)}**`, `**${personTime(t.person)}**`]);
  };
  sum("All", p.blocks);
  if (phasesOff.length) sum("All but the postponed", now);
  return table(["Phase", "Blocks", "Size", "Agent-hours (range)", "Cost by tier (range)", "Cost at `max` throughout", "The person"], rows);
}

function tiers() {
  const t = totals(p.blocks);
  const rows = TIERS.map((k) => [`\`${k}\``, `$${Number.isInteger(RATES[k]) ? RATES[k] : RATES[k].toFixed(2)}`, Math.round(t.tier[k]).toLocaleString("en-US"), percent(t.tier[k] / t.hours), money(t.tier[k] * RATES[k])]);
  rows.push(["**All**", "", `**${Math.round(t.hours).toLocaleString("en-US")}**`, "100 %", `**${money(t.cost)}**`]);
  return table(["Tier", "Per agent-hour", "Agent-hours", "Share", "Cost"], rows);
}

function mixes() {
  const used = (m) => p.blocks.filter((b) => b.mix === m).length;
  const rows = Object.entries(MIXES).map(([name, mix]) => [`\`${name}\``, TIERS.filter((k) => mix[k]).map((k) => `${k} ${percent(mix[k])}`).join(", "), `$${TIERS.reduce((s, k) => s + (mix[k] || 0) * RATES[k], 0).toFixed(2)}`, used(name)]);
  return table(["Kind of block", "Share of its agent time per tier", "Per agent-hour", "Blocks"], rows);
}

function classes() {
  const rows = Object.entries(CLASSES).map(([k, c]) => [`**${k}**`, c.says, `${percent(c.low)} to ${percent(c.high)}`, p.blocks.filter((b) => b.klass === k).length]);
  return table(["Class", "The block is", "Range around the likely figure", "Blocks"], rows);
}

function blocks() {
  const out = [];
  for (const ph of PHASES) {
    const list = p.blocks.filter((b) => b.phase === ph.n);
    const t = totals(list);
    out.push(`### ${ph.n} · ${ph.name}`, "");
    if (ph.postponed) out.push(`Postponed on ${ph.postponed}, by a decision of the person. None of these blocks starts until the person takes the phase up again.`, "");
    out.push(table(["#", "Block", "Wave", "Starts after", "Not before", "Joins with", "Size", "Agent-hours", "Cost (range)", "Workers", "Class"], list.map((b) => [
      ref(b.id), b.title, b.wave,
      b.accept ? acceptAfter(p, b, (id) => id) : b.depsOwn.join(", ") || "nothing",
      b.accept ? (p.accept[b.phase - 1] && !insideOf(p, b) ? p.accept[b.phase - 1].id : "") : gateOf(p, b) || "",
      b.after.join(", ") || "",
      size(b.units), Math.round(b.hours), `${money(b.cost)} (${range(b.costLow, b.costHigh, money)})`, b.accept ? "" : b.lanes, b.klass,
    ])));
    out.push("", `${list.length} blocks, size ${size(t.units)}, ${Math.round(t.hours)} agent-hours, ${money(t.cost)}.`, "");
  }
  return out.join("\n").trimEnd();
}

function waves() {
  const max = Math.max(...now.map((b) => b.wave));
  const rows = [];
  for (let w = 0; w <= max; w++) {
    const list = now.filter((b) => b.wave === w);
    rows.push([w, list.length, list.map((b) => ref(b.id)).join(" "), whole(list.reduce((s, b) => s + b.hours, 0))]);
  }
  const off = p.blocks.filter(postponedOn);
  if (off.length) rows.push(["none, postponed", off.length, off.map((b) => ref(b.id)).join(" "), whole(off.reduce((s, b) => s + b.hours, 0))]);
  return table(["Wave", "Blocks", "Which", "Agent-hours"], rows);
}

const nameOf = (o) => `${o.early} while phase 1 is built, then ${o.width}`;

function calendar() {
  const row = (name, opts) => {
    const a = schedule(p, { ...opts, rule: "ahead" });
    const s = schedule(strict, { ...opts, rule: "strict" });
    const g = schedule(gated, { ...opts, rule: "gated" });
    return [name, d1(a.hours), d1(g.hours), d1(s.hours), opts.width === 999 ? `at most ${a.peak} at once` : percent(a.busy)];
  };
  const rows = WIDTHS.map((width) => row(`${width} throughout`, { width }));
  for (const o of PROFILES) rows.push(o === PROFILE ? row(`**${nameOf(o)}**`, o).map((x, i) => (i === 1 ? `**${x}**` : x)) : row(nameOf(o), o));
  rows.push(row("no limit", { width: 999 }));
  return table(["Agents at work at once", "Build days, as decided (D25)", "Every phase one ahead", "One phase at a time", "Agent slots in use"], rows);
}

// The work that falls into a stretch of the calendar: each block's agent-hours by the share of its wall clock
// inside the stretch, and the person's time of the blocks that end in it.
function workIn(s, from, to) {
  let agentHours = 0, personMinutes = 0, ended = 0;
  for (const b of now) {
    if (b.accept) continue;
    const a = s.start[b.id], z = s.end[b.id];
    if (z > a) agentHours += b.hours * (Math.max(0, Math.min(z, to) - Math.max(a, from)) / (z - a));
    if (z > from + 1e-9 && z <= to + 1e-9) { personMinutes += b.person; ended++; }
  }
  return { agentHours, personMinutes, ended };
}

function phaseDays() {
  const out = [];
  for (const [name, opts] of [[`With ${nameOf(PROFILE)}`, PROFILE], [`With ${WIDTHS[1]} agents throughout`, { width: WIDTHS[1] }]]) {
    const a = schedule(p, { ...opts, rule: "ahead" });
    out.push(`${name}:`, "");
    out.push(table(["Phase", "Building starts on day", "Built on day", "In daily use on day"], phasesNow.map((ph) => [
      `**${ph.n} · ${ph.name}**`, d1(a.phaseStart[ph.n]), d1(a.phaseBuilt[ph.n]), ph.n === 0 ? d1(a.phaseEnd[0]) + " (the freeze)" : d1(a.phaseEnd[ph.n]),
    ])), "");
  }
  return out.join("\n").trimEnd();
}

// What the calendar says, in numbers, so that the sentences cannot drift from the table.
function reading() {
  // Days are rounded to one decimal first, so that a difference in a sentence is the difference of two cells of the table.
  const r1 = (h) => Math.round((h / DAY_HOURS) * 10) / 10;
  const f1 = (x) => x.toFixed(1);
  const of = { ahead: p, gated, strict };
  const run = (opts, rule = "ahead") => schedule(of[rule], { ...opts, rule });
  const at = (opts, rule = "ahead") => r1(run(opts, rule).hours);
  const mid = WIDTHS[1], top = WIDTHS[WIDTHS.length - 1];
  const t = totals(now);
  const rows = [...WIDTHS.map((width) => ({ width })), ...PROFILES];
  const prof = run(PROFILE), flat = run({ width: mid });
  const profDays = r1(prof.hours), flatDays = r1(flat.hours), noLimit = at({ width: 999 });
  const strictFlat = at({ width: mid }, "strict");
  const gains = rows.map((o) => at(o, "gated") - at(o));
  const most = Math.max(0, ...gains), least = Math.max(0, ...gains.map((x) => -x));
  const builtOn = (rule) => f1(r1(run(PROFILE, rule).phaseBuilt[3]));
  const freeze = prof.phaseEnd[0], built = prof.firstBuiltAt;
  const wide = workIn(prof, freeze, built);
  const wideDays = r1(built) - r1(freeze);
  const sizes = {};
  for (const x of now) sizes[x.wave] = (sizes[x.wave] || 0) + 1;
  const widest = Object.keys(sizes).sort((x, y) => sizes[y] - sizes[x])[0];
  return [
    `- **The calendar is mostly days of use.** On ${f1(r1(prof.use))} of the ${f1(profDays)} days a phase is in use and waits for its acceptance. No number of agents and no order of building shortens them: with no limit on agents the calendar still takes ${f1(noLimit)} days.`,
    `- **Width pays while phase 1 is built, and hardly after it.** Wave ${widest}, the first after the freeze, has ${sizes[widest]} blocks. With ${PROFILE.early} agents until phase 1 is built and ${PROFILE.width} after it, the calendar is ${f1(profDays)} days: ${f1(flatDays - profDays)} days less than with ${mid} agents throughout, and ${f1(profDays - at({ width: top }))} more than with ${top} throughout. More agents than that buy ${f1(Math.max(0, profDays - noLimit))} days at most.`,
    `- **Building ahead of the acceptances saves ${f1(strictFlat - flatDays)} days** at ${mid} agents against one phase at a time, ${percent((strictFlat - flatDays) / strictFlat)} of that calendar.`,
    `- **Building phase 3 from the freeze on has it built earlier, and hardly in use earlier.** In the recommended calendar phase 3 is built on day ${builtOn("ahead")}, against day ${builtOn("gated")} if it waited for the acceptance of phase 1, and the calendar takes ${f1(profDays)} days against ${f1(at(PROFILE, "gated"))}. Over the rows of the table the calendar is at most ${f1(most)} days shorter for it, and at most ${f1(least)} days longer: a block of phase 3 holds agents that an acceptance is waiting for, and its phase is switched on no earlier.`,
    `- **The wide stretch is short and dense.** It runs from the freeze on day ${f1(r1(freeze))} to day ${f1(r1(built))}. In those ${f1(wideDays)} days about ${whole(wide.agentHours)} agent-hours are worked, ${whole(wide.agentHours / wideDays)} a day against ${whole(t.hours / profDays)} a day over the whole calendar, and ${wide.ended} blocks with ${personTime(wide.personMinutes)} of the person's time come to their gates. With ${mid} agents throughout, the same building takes ${f1(r1(flat.firstBuiltAt) - r1(flat.phaseEnd[0]))} days.`,
  ].join("\n");
}

function longest() {
  const a = schedule(p, { width: 999, rule: "ahead" });
  const steps = a.path.map((id) => `${ref(id)} ${p.byId[id].accept ? "(" + p.byId[id].accept.days + " days of use)" : "(" + d1(a.end[id] - a.start[id]) + " d)"}`);
  const built = Math.max(...a.path.filter((id) => !p.byId[id].accept).map((id) => a.end[id]));
  const use = a.path.filter((id) => p.byId[id].accept).reduce((s, id) => s + p.byId[id].accept.days, 0);
  return `${steps.join(", then ")}.\n\nThe building on this chain takes ${d1(built)} days. The other ${use} days are days of use.`;
}

function labelled() {
  const rows = [
    ["`platform`", "the block has work or tests that differ on Windows, macOS and Linux"],
    ["`nodes`", "a line of its checklist is ticked by a script on a real node"],
  ].map(([label, means]) => {
    const list = p.blocks.filter((b) => b.labels.includes(label.replace(/`/g, "")));
    return [label, means, list.length, list.map((b) => ref(b.id)).join(" ")];
  });
  return table(["Label", "Means", "Blocks", "Which"], rows);
}

// The testing page: every end-to-end test, every check on a real node, every live test, and what differs per system.
const short = (b) => `${ref(b.id)} · ${b.title}`;

function endToEnd() {
  const rows = [];
  for (const b of p.blocks) for (const [layer, text] of b.tests) if (layer === "end to end") rows.push([b.phase, short(b), text]);
  return table(["Phase", "Block", "End-to-end test"], rows);
}

function nodeChecks() {
  const rows = [];
  for (const b of p.blocks) for (const [by, text] of b.done) if (by === "node") rows.push([b.phase, short(b), text]);
  return table(["Phase", "Block", "Ticked by a script on a real node"], rows);
}

function live() {
  const rows = [];
  for (const b of p.blocks) for (const [layer, text] of b.tests) if (layer === "live") rows.push([b.phase, short(b), text]);
  return table(["Phase", "Block", "Live"], rows);
}

function systems() {
  const rows = p.blocks.filter((b) => b.platforms.length).map((b) => [short(b), b.platforms.join("<br/>")]);
  return table(["Block", "What differs"], rows);
}

function person() {
  const rows = PHASES.map((ph) => {
    const list = p.blocks.filter((b) => b.phase === ph.n);
    const acc = list.filter((b) => b.accept).reduce((s, b) => s + b.person, 0);
    const rest = list.filter((b) => !b.accept).reduce((s, b) => s + b.person, 0);
    const lines = list.reduce((s, b) => s + b.done.filter(([by]) => by === "person").length, 0);
    return [`**${ph.n} · ${ph.name}**`, personTime(rest), acc ? personTime(acc) : "", personTime(rest + acc), lines];
  });
  const all = p.blocks.reduce((s, b) => s + b.person, 0);
  rows.push(["**All**", "", "", `**${personTime(all)}**`, p.blocks.reduce((s, b) => s + b.done.filter(([by]) => by === "person").length, 0)]);
  return table(["Phase", "On its blocks", "On its acceptance", "Together", "Checklist lines only the person can tick"], rows);
}

function tests() {
  const used = LAYERS.filter((l) => p.blocks.some((b) => b.tests.some(([x]) => x === l)));
  const rows = PHASES.map((ph) => {
    const t = totals(p.blocks.filter((b) => b.phase === ph.n));
    return [`**${ph.n} · ${ph.name}**`, ...used.map((l) => t.tests[l] || ""), used.reduce((s, l) => s + t.tests[l], 0)];
  });
  const t = totals(p.blocks);
  rows.push(["**All**", ...used.map((l) => `**${t.tests[l]}**`), `**${used.reduce((s, l) => s + t.tests[l], 0)}**`]);
  return table(["Phase", ...used, "all"], rows);
}

function checkers() {
  const kinds = ["script", "verifier", "node", "person"];
  const rows = PHASES.map((ph) => {
    const list = p.blocks.filter((b) => b.phase === ph.n);
    return [`**${ph.n} · ${ph.name}**`, ...kinds.map((k) => list.reduce((s, b) => s + b.done.filter(([by]) => by === k).length, 0))];
  });
  rows.push(["**All**", ...kinds.map((k) => `**${p.blocks.reduce((s, b) => s + b.done.filter(([by]) => by === k).length, 0)}**`)]);
  return table(["Phase", "a script", "a verifier", "a node", "the person"], rows);
}

function facts() {
  const t = totals(now);
  const a10 = schedule(p, { width: WIDTHS[1], rule: "ahead" });
  const prof = schedule(p, { ...PROFILE, rule: "ahead" });
  const off = p.blocks.filter(postponedOn).length;
  return [
    `- **${t.blocks} blocks** in ${phasesNow.length} phases, ${Math.max(...now.map((b) => b.wave)) + 1} waves.${off ? ` Another ${off} blocks, of ${phasesOff.length === 1 ? "phase" : "the phases"} ${phasesOff.map((ph) => ph.n).join(" and ")}, are [postponed](#postponed-phases) and in none of these figures.` : ""} Size ${size(t.units)} units, of which ${size(now.reduce((s, b) => s + b.findings, 0))} are fixes that daily use is expected to turn up.`,
    `- **${Math.round(t.hours).toLocaleString("en-US")} agent-hours**, with a range of ${Math.round(t.hoursLow).toLocaleString("en-US")} to ${Math.round(t.hoursHigh).toLocaleString("en-US")}.`,
    `- **${money(t.cost)} in API-equivalent money** with tiers chosen by route, range ${range(t.costLow, t.costHigh, money)}. With every hour at \`max\`, as the work is done today: ${money(t.costAtMax)}.`,
    `- **${prof.days.toFixed(1)} build days** with ${PROFILE.early} agents at work while phase 1 is built and ${PROFILE.width} after it, ${a10.days.toFixed(1)} with ${WIDTHS[1]} throughout. On ${d1(prof.use)} of those days a phase is in use and waits for its acceptance.`,
    `- **${personTime(t.person)} of the person's time**: gates, answers, sign-ins, and the acceptance of each phase.`,
  ].join("\n");
}

const parts = { facts, summary, tiers, mixes, classes, blocks, waves, calendar, phaseDays, reading, longest, labelled, person, tests, checkers, endToEnd, nodeChecks, live, systems };

function fill(file) {
  const full = path.join(root, file);
  let text = fs.readFileSync(full, "utf8");
  const old = text;
  text = text.replace(/<!-- generated:([a-zA-Z]+) -->[\s\S]*?<!-- \/generated:\1 -->/g, (all, name) => {
    if (!parts[name]) throw new Error(`${file}: no generator named ${name}`);
    return `<!-- generated:${name} -->\n${parts[name]()}\n<!-- /generated:${name} -->`;
  });
  if (text === old) return false;
  if (check) { console.error(`${file} is out of date. Run: node plan/render.mjs`); process.exitCode = 1; return true; }
  fs.writeFileSync(full, text);
  return true;
}

for (const file of ["docs/plan.md", "docs/testing.md"]) console.log(file, fill(file) ? (check ? "out of date" : "written") : "up to date");
if (!check) console.log(`unit ${UNIT_HOURS} h · findings share ${percent(FINDINGS_SHARE)} · ${p.blocks.length} blocks · ${hours(totals(p.blocks).hours)} · ${money(totals(p.blocks).cost)}`);
