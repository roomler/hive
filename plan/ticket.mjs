// Renders a block of the plan as the text of its ticket, and the "Build plan" ticket that holds them all.
// Pure functions: nothing here reads a file or calls the tracker.
import { before, current, earlier, gateOf, insideOf, laterOf, totals, schedule, money, hours, size, dur, personTime, percent } from "./lib.mjs";
import { MAP, ownerOf } from "./owner.mjs";
import { MIXES, TIERS, CLASSES, PHASES, RATES, UNIT_HOURS, FINDINGS_SHARE, WIDTHS, PROFILES, PROFILE, DAY_HOURS, REPO, TRIGGER_LABEL } from "./rates.mjs";

export const TRACKING_TITLE = "Build plan";
export const marker = (id) => `<!-- hive-block: ${id} -->`;
export const titleOf = (b) => `${b.id} · ${b.title}`;

// The labels of a block's ticket.
export function labelsOf(b) {
  return [b.accept ? "acceptance" : "block", ...(b.accept ? [] : [`area:${b.area}`]), `wave:${b.wave}`, ...b.labels];
}

// The labels that the plan sets on a ticket. Any other label on a ticket is left as it is.
export const setByPlan = (name) => ["block", "acceptance", "tracking", "platform", "nodes"].includes(name) || /^(area|wave):/.test(name);

// Does the tracker show a ticket as the plan wants it? `issue` is the ticket as the tracker gives
// it, and `want` is what the plan writes: a title, a body, labels and, for the ticket of a block,
// the number of its milestone. The tracker itself is asked, and nothing of an earlier run is
// remembered for this. So a run that creates no ticket writes nothing into the repository, and the
// state of the tickets needs no commit after a change to the plan.
//
// Line ends and blanks at the end of a line do not count, because the tracker may keep them in its
// own way. Nor does a label that the plan does not set, nor whether the ticket is open or closed.
//
// Nor does a ticked box. A line of a checklist is ticked on the ticket, by whoever the line names,
// and never in the plan. So the ticks are the tracker's own, as the labels of other people are: a
// ticket is held against the plan with its boxes empty, and `withTicks` keeps them when the ticket
// is written again.
const plain = (text) => (text || "").replace(/\r\n?/g, "\n").replace(/[ \t]+$/gm, "").trim();
const empty = (text) => plain(text).replace(/^([ \t]*- \[)[xX](\] )/gm, "$1 $2");
export function shows(issue, want) {
  if (!issue) return false;
  if (issue.title !== want.title || empty(issue.body) !== empty(want.body)) return false;
  const has = issue.labels.map((l) => (typeof l === "string" ? l : l.name)).filter((n) => setByPlan(n) || want.labels.includes(n)).sort();
  const wanted = [...want.labels].sort();
  if (has.length !== wanted.length || has.some((n, i) => n !== wanted[i])) return false;
  return !("milestone" in want) || (issue.milestone ? issue.milestone.number : null) === want.milestone;
}

// The text of the plan for a ticket, with the ticks that the ticket shows now. `shown` is the text
// that the tracker has. A box stays ticked where the plan still has the line word for word. A line
// that the plan has changed asks for something else than what was ticked, so its box is empty again.
export function withTicks(body, shown) {
  const ticked = new Set([...plain(shown).matchAll(/^[ \t]*- \[[xX]\] (.*)$/gm)].map((m) => m[1]));
  return body.replace(/^([ \t]*- \[) (\] )(.*)$/gm, (line, open, close, text) => (ticked.has(text.replace(/[ \t\r]+$/, "")) ? `${open}x${close}${text}` : line));
}

// What the relations in the tracker lack against the plan, and what they have too much. The tracker
// is asked for these as well, so a relation that somebody took away by hand is made again.
//
// `has` gives, by the number of a ticket, the ticket it is a sub-ticket of (`parent`) and the numbers
// of the tickets it is blocked by (`blockedBy`). `numberOf` gives the ticket of a block, and
// `tracking` is the number of the ticket that holds them all. Returns the blocks to make sub-tickets
// (`sub`), and pairs of a block and the block it is to be shown as blocked by (`block`) or no longer
// to be shown so (`unblock`).
//
// Only a relation between two tickets of the plan is the plan's. A block that somebody has marked as
// blocked by another ticket, a contract change for one, keeps that mark.
export function relationsDue(plan, numberOf, tracking, has) {
  const blockOf = new Map(plan.blocks.map((b) => [numberOf(b.id), b.id]));
  const due = { sub: [], block: [], unblock: [] };
  for (const b of plan.blocks) {
    const now = has[numberOf(b.id)] || { parent: null, blockedBy: [] };
    if (now.parent !== tracking) due.sub.push(b.id);
    const want = before(plan, b);
    for (const n of now.blockedBy) if (blockOf.has(n) && !want.includes(blockOf.get(n))) due.unblock.push([b.id, blockOf.get(n)]);
    for (const d of want) if (!now.blockedBy.includes(numberOf(d))) due.block.push([b.id, d]);
  }
  return due;
}

// Every label the plan uses, with a colour and what it means.
export function allLabels(plan) {
  const out = [
    ["block", "1d76db", "A block of the build plan: one ticket, one run"],
    ["acceptance", "5319e7", "The acceptance of a phase: closed by daily use, not by tests"],
    ["tracking", "0e8a16", "Holds the blocks of the build plan as its sub-tickets"],
    ["platform", "c5def5", "Has work or tests that differ on Windows, macOS and Linux"],
    ["nodes", "fbca04", "A line of its checklist is ticked by a script on a real node"],
    [TRIGGER_LABEL, "0e8a16", "Everything this ticket starts after is closed. The trigger label of the project"],
    ["contract-change", "d93f0b", "Asks for a change to a contract, a workspace dependency, a command or the ownership map"],
  ];
  for (const area of [...new Set(plan.blocks.filter((b) => !b.accept).map((b) => b.area))].sort()) out.push([`area:${area}`, "ededed", `Part of Hive: ${area}`]);
  for (let w = 0; w <= Math.max(...plan.blocks.map((b) => b.wave)); w++) out.push([`wave:${w}`, "bfd4f2", `Wave ${w} of the build plan: blocks of one wave can run side by side`]);
  return out.map(([name, color, description]) => ({ name, color, description }));
}

const DONE_WHEN = {
  0: "The contracts are frozen: one thin path from a hook to a printed tree runs on Windows, macOS and Linux.",
  1: "A real twelve-hour run with thirty-odd workers is drawn live, and its totals match a recount from the transcripts within 2 %.",
  2: "A week of real work ran with rotation through Hive only, including an account change, and the shadow report's predicted saving was checked against the measured one.",
  3: "One real ticket went from trigger to merged change through a workflow, a schedule fired overnight and caught up after the laptop slept, and a preflight stopped a run before its first session.",
  4: "One run had workers on two nodes, used a target through a route, and had its change reviewed by another harness.",
  5: "An agent in a fresh session answered \"where did we decide this, and why\" from the knowledge base, with the source.",
};

export function allMilestones(plan) {
  return PHASES.map((ph) => {
    const t = totals(plan.blocks.filter((b) => b.phase === ph.n));
    return {
      title: ph.milestone,
      description: `Done when: ${DONE_WHEN[ph.n]} ${t.blocks} blocks, ${Math.round(t.hours)} agent-hours, ${money(t.cost)} (${money(t.costLow)} to ${money(t.costHigh)}) in API-equivalent money.`,
    };
  });
}

const table = (head, rows) => [`| ${head.join(" | ")} |`, `|${head.map(() => "---").join("|")}|`, ...rows.map((r) => `| ${r.join(" | ")} |`)].join("\n");
const cell = (s) => String(s).replace(/\|/g, "\\|");
const mixText = (name) => TIERS.filter((k) => MIXES[name][k]).map((k) => `\`${k}\` ${percent(MIXES[name][k])}`).join(", ");

// A reference to a page of the docs or to the ownership map: a path, or a link once the file is in the
// repository's main branch.
function docRef(text, links) {
  const m = /^((?:docs\/[\w\-./]+\.md)|GLOSSARY\.md|README\.md|CONTRIBUTING\.md|plan\/owners\.toml)(.*)$/.exec(text);
  if (!m) return text;
  return links ? `[\`${m[1]}\`](https://github.com/${REPO}/blob/main/${m[1]})${m[2]}` : `\`${m[1]}\`${m[2]}`;
}

// A needs line that only repeats which blocks come first says nothing the lists do not say.
export const repeatsOnly = (s) => s.replace(/B\d\d/g, "").replace(/Joins with|Gate:|the contract freeze|phase \d accepted|Every block of phase \d|Nothing from another block|\band\b/g, "").replace(/[\s.,()]/g, "") === "";

export function ticketBody(plan, b, { numberOf = () => null, links = false } = {}) {
  const ph = PHASES[b.phase];
  const name = (id) => (numberOf(id) ? `#${numberOf(id)} · ` : "") + `${id} ${plan.byId[id].title}`;
  const gate = gateOf(plan, b);
  const out = [];
  out.push(marker(b.id));
  out.push("<!-- Generated from plan/blocks/ by plan/tickets.mjs. Change the block in its source file, not here. -->");
  out.push("");
  out.push(`**Block ${b.id}** of the build plan (${docRef("docs/plan.md", links)}) · phase ${ph.n} · ${ph.name} · wave ${b.wave} · area \`${b.area}\``);
  out.push("");
  out.push("The ticket is a plan in Hive's sense: a brief, a shape, steps, needs, an estimate and open points.");

  out.push("", "## Brief", "");
  out.push(`**Goal.** ${b.goal}`);
  if (b.out.length) out.push("", "**Not in this block**", ...b.out.map((x) => `- ${x}`));
  if (b.constraints.length) out.push("", "**Constraints**", ...b.constraints.map((x) => `- ${x}`));
  out.push("", "**Checklist.** Each line names who may tick it: a `script`, a `verifier` in a fresh session, a script on a real `node`, or the `person`.");
  out.push(...b.done.map(([by, text]) => `- [ ] \`${by}\` ${text}`));
  out.push("", "**References**", ...b.refs.map((x) => `- ${docRef(x, links)}`));

  out.push("", "## Shape", "");
  if (b.accept) {
    out.push(`- **Workflow** \`acceptance\`: the phase is in daily use for at least ${b.accept.days} days, its cells are checked on real nodes, an analyst reads the phase's runs against their tickets, and the person answers the gate.`);
    out.push(`- **Fixes** that daily use turns up are part of this block: ${size(b.findings)} units, which is ${percent(FINDINGS_SHARE)} of the size of the phase. Each fix lands in the block that owns its path.`);
  } else {
    out.push(`- **Workflow** \`block\`, started by the label \`${TRIGGER_LABEL}\`: a check that the block is ready, the swarm, the checks on the three systems, a review of the whole change, the checks on real nodes where the block has them, the merge gate.`);
    out.push(`- **Swarm** \`block-delivery\`: a coordinator on \`deep\` and up to ${b.lanes} workers at once. Developers run on \`standard\`, each in a worktree of its own, with one tester beside them. A reviewer in a fresh session reads each developer's change.`);
  }
  out.push(`- **Tiers** are chosen by route. The planning share of the agent-hours is ${mixText(b.mix)}.${b.mix === "critical" ? " The paths of this block that are under a pin run at `max`." : ""}`);
  if (!b.owns.length) out.push("- **Owns** nothing of its own.");
  else {
    // The paths come from plan/owners.toml. A path that stands under two blocks is theirs in turn.
    const turns = b.owns.filter((o) => o.with.length);
    // What lies in a folder of the block and is not its own: a folder of another block, or a shared file.
    const inside = new Map();
    for (const o of b.owns) for (const x of o.inside) inside.set(x.pattern, x.blocks);
    const byName = ([x], [y]) => (x < y ? -1 : x > y ? 1 : 0);
    const theirs = [...inside].filter(([, blocks]) => blocks.length).sort(byName);
    const shared = [...inside].filter(([, blocks]) => !blocks.length).sort(byName);
    const and = (xs) => (xs.length < 2 ? xs.join("") : `${xs.slice(0, -1).join(", ")} and ${xs[xs.length - 1]}`);
    const apart = inside.size ? ", apart from what the next line names" : "";
    // The block that made the skeleton may still add an empty crate or module under a path of another block.
    const skeleton = plan.owners.scaffold;
    const empty = b.id !== skeleton && b.owns.some((o) => o.pattern.startsWith("crates/")) ? ` The exception is a contract change, which may add an empty module there in the name of ${skeleton}.` : "";
    out.push(`- **Owns** ${b.owns.map((o) => `\`${o.pattern}\`${o.note ? ` (${o.note})` : ""}`).join(", ")}. ${turns.length ? "No block that is built beside this one changes these paths" : "No other block changes these paths"}${apart}.${empty}`);
    if (inside.size) {
      const parts = [];
      if (theirs.length) parts.push(theirs.map(([x, blocks]) => `\`${x}\` (${and(blocks)})`).join(", "));
      if (shared.length) parts.push(`shared, each under the rule the map gives for it, ${shared.map(([x]) => `\`${x}\``).join(", ")}`);
      // A file beside such a folder goes with the folder: see `ownerOf`.
      const folders = [...inside.keys()].some((x) => x.endsWith("/**"));
      out.push(`- **Inside them, and not its own**: ${parts.join("; ")}.${folders ? " A file that stands beside one of these folders and bears its name, as `x.rs` or `x.ts` beside `x/`, goes with that folder." : ""}`);
    }
    // Paths that are held with the same blocks stand together.
    const groups = new Map();
    for (const o of turns) {
      const key = [...o.with].sort().join(" ");
      groups.set(key, [...(groups.get(key) || []), o.pattern]);
    }
    if (turns.length) {
      // Where the plan puts two holders in order only by a join, the block that joins waits for the other.
      const byStart = (x) => earlier(plan, b.id).has(x) || earlier(plan, x).has(b.id);
      const waits = turns.flatMap((o) => o.with.filter((x) => !byStart(x)).map((x) => (earlier(plan, b.id, true).has(x) ? `This block joins ${x}, and \`${o.pattern}\` is ${x}'s until ${x} is merged.` : `${x} joins this block, and leaves \`${o.pattern}\` alone until this block is merged.`)));
      out.push(`- **In turn**, one block after the other and never side by side: ${[...groups].map(([key, paths]) => `with ${and(key.split(" "))} ${paths.map((x) => `\`${x}\``).join(", ")}`).join("; ")}.${waits.length ? ` ${waits.join(" ")}` : ""}`);
    }
    // The map is a file of the block that holds it, and every block writes one thing into it.
    const holder = ownerOf(plan.owners, MAP);
    if (holder.kind === "block" && holder.blocks.includes(b.id)) out.push(`- **The map** \`${MAP}\` is among these paths, with one exception: a block may add new ground to its own list in it, as a part of its own change. ${docRef("CONTRIBUTING.md", links)} says where.`);
    out.push(`- **Check** \`just owners ${b.id}\` holds a change against the ownership map, ${docRef("plan/owners.toml", links)}, which also lists the shared paths with their rules. ${docRef("CONTRIBUTING.md", links)} says what a change may touch.`);
  }

  out.push("", "## Steps", "");
  const steps = b.tasks.map(([n, text], i) => [i + 1, cell(text), size(n)]);
  if (b.accept) steps.push(["", `Fixes that daily use turns up (${percent(FINDINGS_SHARE)} of the size of the phase).`, size(b.findings)]);
  steps.push(["", "**All**", `**${size(b.units)}**`]);
  out.push(table(["#", "Step", "Size"], steps));
  out.push("", `Size 1 is one change of reviewable size: about 350 added lines with its tests, and ${UNIT_HOURS} agent-hours.`);

  out.push("", "## Tests", "");
  out.push(table(["Layer", "Test"], b.tests.map(([layer, text]) => [`\`${layer}\``, cell(text)])));
  if (b.platforms.length) out.push("", "**On the three systems**", ...b.platforms.map((x) => `- ${x}`));
  out.push("", `The layers, the test kit and the rules for the three systems and for real nodes are in ${docRef("docs/testing.md", links)}.`);

  out.push("", "## Needs", "");
  if (b.accept) {
    const short = (id) => (numberOf(id) ? `#${numberOf(id)}` : id);
    const but = laterOf(b);
    const left = laterOf(plan.accept[b.phase - 1]);
    const mine = plan.blocks.filter((x) => x.phase === b.phase && x.id !== b.id && !but.includes(x.id));
    out.push(`- **Starts after** every block of phase ${b.phase}${but.length ? " but those below" : ""}: ${mine.map((x) => short(x.id)).join(", ")}.`);
    if (but.length) out.push(`- **Not waited for:** ${but.map(name).join("; ")}. This acceptance does not wait for them, and each is closed before ${name(plan.accept[b.phase + 1].id)} starts instead.`);
    if (left.length) out.push(`- **Starts after** as well, from phase ${b.phase - 1}: ${left.map(name).join("; ")}. ${name(plan.accept[b.phase - 1].id)} did not wait for them, and this acceptance does.`);
    const inside = insideOf(plan, b);
    if (inside) {
      out.push(`- **Starts after** as well, all that ${name(inside.id)} starts after: ${inside.deps.map(short).join(", ")}.`);
      out.push(`- **Closes after** ${name(inside.id)}. The ${b.accept.days} days of use of this block may run inside the ${inside.accept.days} days of that one, and this block is not closed before it.`);
    } else if (plan.accept[b.phase - 1]) out.push(`- **Not before** ${name(plan.accept[b.phase - 1].id)}. A phase is switched on only when the one before it is in daily use.`);
  } else {
    out.push(b.depsOwn.length ? `- **Starts after** (merged first): ${b.depsOwn.map(name).join("; ")}.` : "- **Starts after** nothing.");
    const early = PHASES[b.phase].builtFromFreeze;
    if (gate) out.push(`- **Not before** ${name(gate)}. ${plan.byId[gate].freeze ? "No block is built on a contract before the freeze." : `A block is built once the phase two before its own is accepted.`}${b.noPhaseGate ? ` It waits for the acceptance of no phase, by a decision of the person of ${b.noPhaseGate}.` : early ? ` By a decision of the person of ${early} this block is built before the acceptance of phase ${b.phase - 2}. Its phase is switched on no earlier for that.` : ""}`);
    if (b.after.length) out.push(`- **Joins with** (built against the contract, joined when the other is merged): ${b.after.map(name).join("; ")}.`);
  }
  for (const x of b.needs.filter((s) => !repeatsOnly(s))) out.push(`- ${x}`);

  out.push("", "## Estimate", "");
  const rows = [
    ["Size", `${size(b.units)} units`, ""],
    ["Agent-hours", `${Math.round(b.hours)}`, `${Math.round(b.hoursLow)} to ${Math.round(b.hoursHigh)}`],
    ["Cost, tiers by route", money(b.cost), `${money(b.costLow)} to ${money(b.costHigh)}`],
    ["Cost at `max` throughout", money(b.costAtMax), ""],
    ["Wall clock", b.accept ? `at least ${b.accept.days} days of use` : `${dur(b.wall)} with ${b.lanes} workers at once`, ""],
    ["The person", personTime(b.person), ""],
  ];
  out.push(table(["", "Likely", "Range"], rows));
  out.push("", `Class ${b.klass}: ${CLASSES[b.klass].says}. Cost is API-equivalent money at list prices. On a subscription the same work is a share of a limit. The method is in ${docRef("docs/plan.md", links)}, section 5. Estimates are replaced by measured figures after each acceptance.`);

  if (b.open.length) {
    out.push("", "## Open points", "");
    out.push(table(["Question", "Recommendation"], b.open.map(([q, r]) => [cell(q), cell(r)])));
    out.push("", "A recommendation is taken when the block starts, unless the person answered otherwise on this ticket.");
  }
  return out.join("\n") + "\n";
}

// The ticket that holds every block as a sub-ticket.
export function trackingBody(plan, { numberOf = () => null, links = false } = {}) {
  const all = totals(plan.blocks);
  const off = PHASES.filter((ph) => ph.postponed);
  const refOf = (id) => (numberOf(id) ? `#${numberOf(id)}` : `${id} ${plan.byId[id].title}`);
  const out = [];
  out.push(marker("plan"));
  out.push("<!-- Generated from plan/ by plan/tickets.mjs. Change the plan in its source files, not here. -->");
  out.push("");
  out.push(`How Hive gets built: ${all.blocks} blocks of work in ${PHASES.length} phases, each block a ticket with its own brief, steps, tests, needs and estimate. The plan is written in Hive's own terms, as if Hive were building Hive. The whole of it, with the method behind the numbers, is in ${docRef("docs/plan.md", links)}. How it is tested is in ${docRef("docs/testing.md", links)}.`);
  out.push("");
  if (off.length) out.push(`Postponed, by a decision of the person: ${off.map((ph) => `phase ${ph.n} · ${ph.name} on ${ph.postponed}`).join(", ")}. The blocks stay in the plan, and none of them starts until the person takes its phase up again. The calendar holds the other ${current(plan).length} blocks.`, "");
  out.push("Nothing is built yet, and every number is an estimate. They are replaced by measured figures as soon as phase 1 can measure.");

  out.push("", "## Totals", "");
  const rows = PHASES.map((ph) => {
    const t = totals(plan.blocks.filter((b) => b.phase === ph.n));
    return [`**${ph.n} · ${ph.name}**`, t.blocks, size(t.units), `${Math.round(t.hours)} (${Math.round(t.hoursLow)} to ${Math.round(t.hoursHigh)})`, `${money(t.cost)} (${money(t.costLow)} to ${money(t.costHigh)})`, money(t.costAtMax), personTime(t.person)];
  });
  rows.push(["**All**", `**${all.blocks}**`, `**${size(all.units)}**`, `**${Math.round(all.hours).toLocaleString("en-US")}** (${Math.round(all.hoursLow).toLocaleString("en-US")} to ${Math.round(all.hoursHigh).toLocaleString("en-US")})`, `**${money(all.cost)}** (${money(all.costLow)} to ${money(all.costHigh)})`, `**${money(all.costAtMax)}**`, `**${personTime(all.person)}**`]);
  out.push(table(["Phase", "Blocks", "Size", "Agent-hours (range)", "Cost, tiers by route (range)", "Cost at `max` throughout", "The person"], rows));
  out.push("", `Size 1 is one change of reviewable size and ${UNIT_HOURS} agent-hours. Cost is API-equivalent money at list prices: $${RATES.max} per agent-hour on \`max\`, $${RATES.deep} on \`deep\`, $${RATES.standard} on \`standard\`, $${RATES.fast.toFixed(2)} on \`fast\` and \`bulk\`.`);

  out.push("", "## Calendar", "");
  const calendarRow = (name, opts, mark = "") => {
    const s = schedule(plan, { ...opts, rule: "ahead" });
    return [`${mark}${name}${mark}`, `${mark}${(s.hours / DAY_HOURS).toFixed(1)}${mark}`, (s.use / DAY_HOURS).toFixed(1)];
  };
  out.push(table(["Agents at work at once", "Build days", "Of them, days of use"], [
    ...WIDTHS.map((width) => calendarRow(`${width} throughout`, { width })),
    ...PROFILES.map((o) => calendarRow(`${o.early} while phase 1 is built, then ${o.width}`, o, o === PROFILE ? "**" : "")),
  ]));
  const ungated = plan.blocks.filter((b) => b.noPhaseGate);
  const early = PHASES.filter((ph) => ph.builtFromFreeze);
  out.push("", `A build day is ${DAY_HOURS} hours in which agents run and the person is within reach. Each phase is switched on only when the one before it is in daily use, but for phase 3, whose days of use may run inside those of phase 2. A block is built once the phase two before its own is accepted, so building runs one phase ahead of the phase being accepted (decision D25).${early.map((ph) => ` The blocks of phase ${ph.n} are built from the contract freeze on, by a decision of the person of ${ph.builtFromFreeze}, and the phase is switched on no earlier for that.`).join("")}${ungated.length ? ` ${ungated.map((b) => b.id).join(" and ")} wait for the acceptance of no phase, neither to be built nor to be used.` : ""} Speed comes first: the row in bold is the calendar the plan recommends, as far as the accounts' limits and the person's hours for gates allow it.`);

  out.push("", "## Blocks, by wave", "");
  out.push("Blocks of one wave can run side by side. A wave starts when what it starts after is merged.");
  for (let w = 0; w <= Math.max(...plan.blocks.map((b) => b.wave)); w++) {
    const list = plan.blocks.filter((b) => b.wave === w);
    out.push("", `**Wave ${w}** · ${list.length} ${list.length === 1 ? "block" : "blocks"} · ${Math.round(list.reduce((s, b) => s + b.hours, 0))} agent-hours`, ...list.map((b) => `- ${refOf(b.id)}`));
  }

  out.push("", "## How the tickets are kept", "");
  out.push(`- A milestone is a phase. The labels \`block\` and \`acceptance\` say what kind of ticket it is, \`wave:<n>\` its wave and \`area:<name>\` the part of Hive.`);
  out.push("- `platform` marks a block with work or tests that differ on Windows, macOS and Linux. `nodes` marks a block with a checklist line that a script ticks on a real node.");
  out.push(`- \`${TRIGGER_LABEL}\` is the trigger label of the project. It is set on a ticket when everything it starts after is closed.`);
  out.push("- A block is changed in its source file under `plan/blocks/`, never in its ticket. `node plan/tickets.mjs` brings the tickets up to date.");
  return out.join("\n") + "\n";
}
