// Usage: node plan/tickets.mjs <stage>... [options]
//
//   --dry <folder>    write every ticket as a Markdown file into the folder, and touch nothing else
//   --labels          create or update the labels
//   --milestones      create or update the milestones, one per phase
//   --tickets         create the tickets that are missing, update those whose text changed
//   --tracking        create or update the ticket named "Build plan"
//   --relations       make every block a sub-ticket of "Build plan", and record what each block is blocked by
//   --all             the five stages above, in that order
//
// Options:
//   --limit <n>       with --tickets: create at most n tickets in this run
//   --doc-links       write references to the docs as links. Use it once the docs are on the main branch.
//                     The choice is remembered. --no-doc-links turns it off again.
//   --repo <owner/name>   another repository than the one in plan/rates.mjs
//
// The tracker is GitHub, reached through its command line `gh`, which has to be signed in with the right to
// write tickets. plan/tickets.json remembers which block is which ticket, so a second run changes only what differs.
import fs from "node:fs";
import path from "node:path";
import crypto from "node:crypto";
import { execFileSync } from "node:child_process";
import { fileURLToPath } from "node:url";
import { plan as loadPlan, before } from "./lib.mjs";
import { PHASES, REPO } from "./rates.mjs";
import { ticketBody, trackingBody, titleOf, labelsOf, allLabels, allMilestones, TRACKING_TITLE } from "./ticket.mjs";

const args = process.argv.slice(2);
const has = (flag) => args.includes(flag);
const valueOf = (flag) => (has(flag) ? args[args.indexOf(flag) + 1] : null);
const stages = ["--labels", "--milestones", "--tickets", "--tracking", "--relations"].filter((s) => has(s) || has("--all"));
if (!stages.length && !has("--dry")) {
  console.log(fs.readFileSync(fileURLToPath(import.meta.url), "utf8").split("\n").filter((l) => l.startsWith("//")).map((l) => l.slice(3)).join("\n"));
  process.exit(0);
}

const repo = valueOf("--repo") || REPO;
const root = path.resolve(path.dirname(fileURLToPath(import.meta.url)), "..");
const statePath = path.join(root, "plan", "tickets.json");
const state = fs.existsSync(statePath) ? JSON.parse(fs.readFileSync(statePath, "utf8")) : {};
state.repo ??= repo;
state.tickets ??= {};
state.sub ??= [];
state.blockedBy ??= {};
if (state.repo !== repo) throw new Error(`plan/tickets.json belongs to ${state.repo}, not to ${repo}`);
if (has("--doc-links")) state.docLinks = true;
if (has("--no-doc-links")) state.docLinks = false;
const links = state.docLinks === true;

const PAUSE = 700; // milliseconds after every call that changes something
const save = () => fs.writeFileSync(statePath, JSON.stringify(state, null, 2) + "\n");
const sleep = (ms) => Atomics.wait(new Int32Array(new SharedArrayBuffer(4)), 0, 0, ms);
const hash = (x) => crypto.createHash("sha256").update(JSON.stringify(x)).digest("hex").slice(0, 16);
const p = loadPlan("ahead");

function gh(method, route, body) {
  const argv = ["api", "--method", method, route];
  if (body !== undefined) argv.push("--input", "-");
  for (let attempt = 1; ; attempt++) {
    try {
      const out = execFileSync("gh", argv, { input: body === undefined ? "" : JSON.stringify(body), encoding: "utf8", maxBuffer: 64 * 1024 * 1024, stdio: ["pipe", "pipe", "pipe"] });
      if (method !== "GET") sleep(PAUSE);
      return out.trim() ? JSON.parse(out) : null;
    } catch (e) {
      const text = `${e.stdout || ""}\n${e.stderr || ""}`.trim();
      if (/secondary rate limit|rate limit exceeded|HTTP 429/i.test(text) && attempt <= 3) {
        console.error(`  the tracker asks to slow down. Waiting ${attempt} min.`);
        sleep(60000 * attempt);
        continue;
      }
      const err = new Error(`${method} ${route}: ${text.split("\n").pop()}`);
      err.text = text;
      throw err;
    }
  }
}

function listAll(route) {
  const out = [];
  for (let page = 1; ; page++) {
    const part = gh("GET", `${route}${route.includes("?") ? "&" : "?"}per_page=100&page=${page}`);
    out.push(...part);
    if (part.length < 100) return out;
  }
}

// Labels the plan sets on a ticket. Any other label on a ticket is left as it is.
const owned = (name) => ["block", "acceptance", "tracking", "platform", "nodes"].includes(name) || /^(area|wave):/.test(name);

function syncLabels() {
  const have = Object.fromEntries(listAll(`repos/${repo}/labels`).map((l) => [l.name, l]));
  let made = 0, changed = 0;
  for (const l of allLabels(p)) {
    if (l.description.length > 100) throw new Error(`label ${l.name}: the description is longer than the tracker allows`);
    const old = have[l.name];
    if (!old) { gh("POST", `repos/${repo}/labels`, l); made++; }
    else if (old.color !== l.color || (old.description || "") !== l.description) { gh("PATCH", `repos/${repo}/labels/${encodeURIComponent(l.name)}`, { color: l.color, description: l.description }); changed++; }
  }
  // a wave or an area the plan no longer has
  const wanted = new Set(allLabels(p).map((l) => l.name));
  let gone = 0;
  for (const name of Object.keys(have)) if (/^(area|wave):/.test(name) && !wanted.has(name)) { gh("DELETE", `repos/${repo}/labels/${encodeURIComponent(name)}`); gone++; }
  console.log(`labels: ${made} created, ${changed} updated, ${gone} removed, ${allLabels(p).length} in all`);
}

function milestones({ write }) {
  const have = Object.fromEntries(listAll(`repos/${repo}/milestones?state=all`).map((m) => [m.title, m]));
  const numbers = {};
  let made = 0, changed = 0;
  for (const m of allMilestones(p)) {
    const old = have[m.title];
    if (old) numbers[m.title] = old.number;
    if (!write) continue;
    if (!old) { numbers[m.title] = gh("POST", `repos/${repo}/milestones`, m).number; made++; }
    else if ((old.description || "") !== m.description) { gh("PATCH", `repos/${repo}/milestones/${old.number}`, { description: m.description }); changed++; }
  }
  if (write) console.log(`milestones: ${made} created, ${changed} updated`);
  return numbers;
}

// Everything in the tracker with a number, and the tickets of the plan among it, found by their marker.
function survey() {
  const all = listAll(`repos/${repo}/issues?state=all`);
  const byNumber = Object.fromEntries(all.map((i) => [i.number, i]));
  for (const i of all) {
    if (i.pull_request) continue;
    const m = /<!-- hive-block: (\w+) -->/.exec(i.body || "");
    if (!m) continue;
    if (m[1] === "plan") state.tracking ??= { number: i.number, id: i.id, hash: "" };
    else if (p.byId[m[1]]) state.tickets[m[1]] ??= { number: i.number, id: i.id, hash: "" };
  }
  return { byNumber, next: Math.max(0, ...all.map((i) => i.number)) + 1 };
}

// The number every block has or will get: the known ones, then the next free numbers in the order of the ids.
function numbering(next) {
  const guess = {};
  for (const b of p.blocks) if (!state.tickets[b.id]) guess[b.id] = next++;
  return { numberOf: (id) => state.tickets[id]?.number ?? guess[id] ?? null, tracking: state.tracking?.number ?? next };
}

const labelsFor = (mine, issue) => [...mine, ...(issue ? issue.labels.map((l) => l.name).filter((n) => !owned(n) && !mine.includes(n)) : [])];

function syncTickets() {
  const milestone = milestones({ write: false });
  for (const ph of PHASES) if (!milestone[ph.milestone]) throw new Error(`milestone "${ph.milestone}" does not exist. Run --milestones first.`);
  let { byNumber, next } = survey();
  save();
  const want = (b, numberOf) => ({ title: titleOf(b), body: ticketBody(p, b, { numberOf, links }), labels: labelsOf(b), milestone: milestone[PHASES[b.phase].milestone] });
  const limit = Number(valueOf("--limit") || Infinity);
  let made = 0, changed = 0;
  for (const b of p.blocks) {
    if (state.tickets[b.id]) continue;
    if (made >= limit) break;
    const w = want(b, numbering(next).numberOf);
    const issue = gh("POST", `repos/${repo}/issues`, w);
    state.tickets[b.id] = { number: issue.number, id: issue.id, hash: hash(w) };
    save();
    if (issue.number !== next) console.log(`  ${b.id} became #${issue.number}, not #${next}. References to it are corrected below.`);
    next = issue.number + 1;
    made++;
    console.log(`created #${issue.number} ${w.title}`);
  }
  const { numberOf } = numbering(next);
  for (const b of p.blocks) {
    const t = state.tickets[b.id];
    if (!t) continue;
    const w = want(b, numberOf);
    if (t.hash === hash(w)) continue;
    gh("PATCH", `repos/${repo}/issues/${t.number}`, { ...w, labels: labelsFor(w.labels, byNumber[t.number]) });
    t.hash = hash(w);
    save();
    changed++;
    console.log(`updated #${t.number} ${w.title}`);
  }
  console.log(`tickets: ${made} created, ${changed} updated, ${p.blocks.length} in all`);
}

function syncTracking() {
  const { byNumber } = survey();
  for (const b of p.blocks) if (!state.tickets[b.id]) throw new Error(`${b.id} has no ticket yet. Run --tickets first.`);
  const w = { title: TRACKING_TITLE, body: trackingBody(p, { numberOf: (id) => state.tickets[id].number, links }), labels: ["tracking"] };
  if (!state.tracking) {
    const issue = gh("POST", `repos/${repo}/issues`, w);
    state.tracking = { number: issue.number, id: issue.id, hash: hash(w) };
    console.log(`created #${issue.number} ${w.title}`);
  } else if (state.tracking.hash !== hash(w)) {
    gh("PATCH", `repos/${repo}/issues/${state.tracking.number}`, { ...w, labels: labelsFor(w.labels, byNumber[state.tracking.number]) });
    state.tracking.hash = hash(w);
    console.log(`updated #${state.tracking.number} ${w.title}`);
  } else console.log(`#${state.tracking.number} ${w.title} is up to date`);
  save();
}

function syncRelations() {
  if (!state.tracking) throw new Error(`"${TRACKING_TITLE}" has no ticket yet. Run --tracking first.`);
  const same = (e) => /already|duplicate|exists/i.test(e.text || "");
  let subs = 0;
  for (const b of p.blocks) {
    if (state.sub.includes(b.id)) continue;
    try {
      gh("POST", `repos/${repo}/issues/${state.tracking.number}/sub_issues`, { sub_issue_id: state.tickets[b.id].id });
    } catch (e) {
      if (!same(e)) { console.error(`sub-tickets: stopped at ${b.id}. ${e.message}`); break; }
    }
    state.sub.push(b.id);
    save();
    subs++;
  }
  console.log(`sub-tickets: ${subs} added, ${state.sub.length} of ${p.blocks.length} in all`);
  let blocks = 0, gone = 0, stop = false;
  for (const b of p.blocks) {
    if (stop) break;
    const done = new Set(state.blockedBy[b.id] || []);
    // a link the plan no longer has is taken away
    for (const d of [...done].filter((x) => !before(p, b).includes(x))) {
      try {
        gh("DELETE", `repos/${repo}/issues/${state.tickets[b.id].number}/dependencies/blocked_by/${state.tickets[d].id}`);
      } catch (e) {
        if (!/HTTP 404/.test(e.text || "")) { console.error(`blocked by: could not take ${d} away from ${b.id}. ${e.message}`); stop = true; break; }
      }
      done.delete(d);
      state.blockedBy[b.id] = [...done].sort();
      save();
      gone++;
    }
    if (stop) break;
    for (const d of before(p, b)) {
      if (done.has(d)) continue;
      try {
        gh("POST", `repos/${repo}/issues/${state.tickets[b.id].number}/dependencies/blocked_by`, { issue_id: state.tickets[d].id });
      } catch (e) {
        if (!same(e)) { console.error(`blocked by: stopped at ${b.id} after ${d}. ${e.message}`); stop = true; break; }
      }
      done.add(d);
      state.blockedBy[b.id] = [...done].sort();
      save();
      blocks++;
    }
  }
  const total = p.blocks.reduce((n, b) => n + before(p, b).length, 0);
  console.log(`blocked by: ${blocks} added, ${gone} taken away, ${Object.values(state.blockedBy).reduce((n, a) => n + a.length, 0)} of ${total} in all`);
}

if (has("--dry")) {
  const dir = path.resolve(valueOf("--dry"));
  fs.mkdirSync(dir, { recursive: true });
  const next = Math.max(0, ...Object.values(state.tickets).map((t) => t.number), state.tracking?.number ?? 0) + 1;
  const { numberOf, tracking } = numbering(next);
  for (const b of p.blocks) fs.writeFileSync(path.join(dir, `${b.id}.md`), `# ${titleOf(b)}\n\nLabels: ${labelsOf(b).join(", ")} · Milestone: ${PHASES[b.phase].milestone}\n\n${ticketBody(p, b, { numberOf, links })}`);
  fs.writeFileSync(path.join(dir, "build-plan.md"), `# ${TRACKING_TITLE}\n\nLabels: tracking · expected number: ${tracking}\n\n${trackingBody(p, { numberOf, links })}`);
  fs.writeFileSync(path.join(dir, "labels.json"), JSON.stringify(allLabels(p), null, 2) + "\n");
  fs.writeFileSync(path.join(dir, "milestones.json"), JSON.stringify(allMilestones(p), null, 2) + "\n");
  console.log(`${p.blocks.length + 1} tickets written to ${dir}. Nothing else was touched.`);
} else {
  const run = { "--labels": syncLabels, "--milestones": () => milestones({ write: true }), "--tickets": syncTickets, "--tracking": syncTracking, "--relations": syncRelations };
  try {
    for (const s of stages) run[s]();
  } finally {
    save();
  }
}
