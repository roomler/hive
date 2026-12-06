// Usage: node plan/tickets.mjs <stage>... [options]
//
//   --dry <folder>    write every ticket as a Markdown file into the folder, and touch nothing else
//   --check           say which tickets, labels and relations the tracker shows otherwise than the plan
//                     has them, and change nothing. Ends with 1 when one differs
//   --labels          create or update the labels
//   --milestones      create or update the milestones, one per phase
//   --tickets         create the tickets that are missing, update those that differ from the plan
//   --tracking        create or update the ticket named "Build plan"
//   --relations       make every block a sub-ticket of "Build plan", and show what each block is blocked by
//   --all             the five stages above, in that order
//
// Options:
//   --limit <n>       with --tickets: create at most n tickets in this run
//   --doc-links       write references to the docs as links. Use it once the docs are on the main branch.
//                     The choice is remembered. --no-doc-links turns it off again.
//   --repo <owner/name>   another repository than the one in plan/rates.mjs
//
// The tracker is GitHub, reached through its command line `gh`, which has to be signed in with the right to
// write tickets. plan/tickets.json remembers which block is which ticket, and nothing else.
//
// What a ticket shows, and how the tickets are related, is read from the tracker itself. A ticket is
// written again only where it differs from the plan, and a relation is made only where it is missing.
// Nothing of the last run is remembered for that. So a run that creates no ticket leaves the
// repository as it is: after a change to the plan is merged, the tickets are brought up to date from
// the main branch, and no commit has to follow.
import fs from "node:fs";
import path from "node:path";
import { execFileSync } from "node:child_process";
import { fileURLToPath } from "node:url";
import { plan as loadPlan, before } from "./lib.mjs";
import { PHASES, REPO } from "./rates.mjs";
import { ticketBody, trackingBody, titleOf, labelsOf, allLabels, allMilestones, relationsDue, setByPlan, shows, withTicks, TRACKING_TITLE } from "./ticket.mjs";

const args = process.argv.slice(2);
const has = (flag) => args.includes(flag);
const valueOf = (flag) => (has(flag) ? args[args.indexOf(flag) + 1] : null);
const stages = ["--labels", "--milestones", "--tickets", "--tracking", "--relations"].filter((s) => has(s) || has("--all"));
if (!stages.length && !has("--dry") && !has("--check")) {
  console.log(fs.readFileSync(fileURLToPath(import.meta.url), "utf8").split("\n").filter((l) => l.startsWith("//")).map((l) => l.slice(3)).join("\n"));
  process.exit(0);
}

const repo = valueOf("--repo") || REPO;
const root = path.resolve(path.dirname(fileURLToPath(import.meta.url)), "..");
const statePath = path.join(root, "plan", "tickets.json");
const state = fs.existsSync(statePath) ? JSON.parse(fs.readFileSync(statePath, "utf8")) : {};
state.repo ??= repo;
state.tickets ??= {};
if (state.repo !== repo) throw new Error(`plan/tickets.json belongs to ${state.repo}, not to ${repo}`);
if (has("--doc-links")) state.docLinks = true;
if (has("--no-doc-links")) state.docLinks = false;
const links = state.docLinks === true;
// An earlier form of this script kept a hash of what it had written, and a list of the relations it
// had made. The tracker is asked now.
for (const t of [...Object.values(state.tickets), state.tracking]) if (t) delete t.hash;
delete state.sub;
delete state.blockedBy;

const PAUSE = 700; // milliseconds after every call that changes something
// The state is written only when it has changed, so that a run which changes nothing touches no file.
const save = () => {
  const text = JSON.stringify(state, null, 2) + "\n";
  const old = fs.existsSync(statePath) ? fs.readFileSync(statePath, "utf8").replace(/\r\n/g, "\n") : null;
  if (old !== text) fs.writeFileSync(statePath, text);
};
const sleep = (ms) => Atomics.wait(new Int32Array(new SharedArrayBuffer(4)), 0, 0, ms);
const p = loadPlan("ahead");

function gh(method, route, body) {
  const argv = ["api", "--method", method, route];
  if (body !== undefined) argv.push("--input", "-");
  for (let attempt = 1; ; attempt++) {
    try {
      const out = execFileSync("gh", argv, { input: body === undefined ? "" : JSON.stringify(body), encoding: "utf8", maxBuffer: 64 * 1024 * 1024, stdio: ["pipe", "pipe", "pipe"] });
      // a question in GraphQL is posted, and changes nothing
      if (method !== "GET" && route !== "graphql") sleep(PAUSE);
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
    if (m[1] === "plan") state.tracking ??= { number: i.number, id: i.id };
    else if (p.byId[m[1]]) state.tickets[m[1]] ??= { number: i.number, id: i.id };
  }
  return { byNumber, next: Math.max(0, ...all.map((i) => i.number)) + 1 };
}

// The relations as the tracker has them: for every ticket, by its number, the ticket it is a
// sub-ticket of and the tickets it is blocked by. One question for every hundred tickets.
function relations() {
  const [owner, name] = repo.split("/");
  const query = "query($owner: String!, $name: String!, $after: String) { repository(owner: $owner, name: $name) { issues(first: 100, after: $after) { pageInfo { hasNextPage endCursor } nodes { number parent { number } blockedBy(first: 100) { totalCount nodes { number } } } } } }";
  const out = {};
  for (let after = null; ; ) {
    const answer = gh("POST", "graphql", { query, variables: { owner, name, after } });
    const page = answer?.data?.repository?.issues;
    if (!page) throw new Error(`the tracker did not say how the tickets are related: ${JSON.stringify(answer?.errors ?? answer).slice(0, 300)}`);
    for (const i of page.nodes) {
      if (i.blockedBy.totalCount > i.blockedBy.nodes.length) throw new Error(`#${i.number} is blocked by more tickets than one answer of the tracker holds`);
      out[i.number] = { parent: i.parent ? i.parent.number : null, blockedBy: i.blockedBy.nodes.map((n) => n.number) };
    }
    if (!page.pageInfo.hasNextPage) return out;
    after = page.pageInfo.endCursor;
  }
}

// The number every block has or will get: the known ones, then the next free numbers in the order of the ids.
function numbering(next) {
  const guess = {};
  for (const b of p.blocks) if (!state.tickets[b.id]) guess[b.id] = next++;
  return { numberOf: (id) => state.tickets[id]?.number ?? guess[id] ?? null, tracking: state.tracking?.number ?? next };
}

const labelsFor = (mine, issue) => [...mine, ...(issue ? issue.labels.map((l) => l.name).filter((n) => !setByPlan(n) && !mine.includes(n)) : [])];
// What is sent for a ticket that exists: the text of the plan with the boxes that are ticked on the
// ticket, and the labels of the plan beside those that somebody else has set.
const written = (w, issue) => ({ ...w, body: withTicks(w.body, issue?.body), labels: labelsFor(w.labels, issue) });

// What the plan writes: for the ticket of a block, and for the ticket that holds them all.
// `milestone` gives the number of a milestone by its title.
const wantOf = (b, numberOf, milestone) => ({ title: titleOf(b), body: ticketBody(p, b, { numberOf, links }), labels: labelsOf(b), milestone: milestone[PHASES[b.phase].milestone] });
const wantTracking = (numberOf) => ({ title: TRACKING_TITLE, body: trackingBody(p, { numberOf, links }), labels: ["tracking"] });

// Says which tickets, labels and relations the tracker shows otherwise than the plan has them. It
// reads the tracker and writes nothing, there or here. Ends with 1 when something differs.
function check() {
  const milestone = milestones({ write: false });
  const { byNumber, next } = survey();
  const { numberOf } = numbering(next);
  const differ = [];
  for (const b of p.blocks) {
    const t = state.tickets[b.id];
    if (!t) differ.push(`${titleOf(b)} has no ticket`);
    else if (!shows(byNumber[t.number], wantOf(b, numberOf, milestone))) differ.push(`#${t.number} ${titleOf(b)}`);
  }
  if (!state.tracking) differ.push(`${TRACKING_TITLE} has no ticket`);
  else if (!shows(byNumber[state.tracking.number], wantTracking(numberOf))) differ.push(`#${state.tracking.number} ${TRACKING_TITLE}`);
  const have = Object.fromEntries(listAll(`repos/${repo}/labels`).map((l) => [l.name, l]));
  const labels = allLabels(p).filter((l) => !have[l.name] || have[l.name].color !== l.color || (have[l.name].description || "") !== l.description);
  // a ticket that does not exist yet has no relation to ask for
  const every = state.tracking && p.blocks.every((b) => state.tickets[b.id]);
  const due = every ? relationsDue(p, numberOf, state.tracking.number, relations()) : { sub: [], block: [], unblock: [] };
  for (const d of differ) console.log(`differs: ${d}`);
  for (const l of labels) console.log(`differs: the label ${l.name}`);
  for (const id of due.sub) console.log(`differs: ${id} is not a sub-ticket of "${TRACKING_TITLE}"`);
  for (const [id, d] of due.block) console.log(`differs: ${id} is not shown as blocked by ${d}`);
  for (const [id, d] of due.unblock) console.log(`differs: ${id} is shown as blocked by ${d}, and the plan no longer has that`);
  const relationsOff = due.sub.length + due.block.length + due.unblock.length;
  console.log(`${differ.length} of ${p.blocks.length + 1} tickets, ${labels.length} of ${allLabels(p).length} labels and ${relationsOff} relations differ from the plan.`);
  return differ.length || labels.length || relationsOff ? 1 : 0;
}

function syncTickets() {
  const milestone = milestones({ write: false });
  for (const ph of PHASES) if (!milestone[ph.milestone]) throw new Error(`milestone "${ph.milestone}" does not exist. Run --milestones first.`);
  let { byNumber, next } = survey();
  save();
  const want = (b, numberOf) => wantOf(b, numberOf, milestone);
  const limit = Number(valueOf("--limit") || Infinity);
  let made = 0, changed = 0;
  for (const b of p.blocks) {
    if (state.tickets[b.id]) continue;
    if (made >= limit) break;
    const w = want(b, numbering(next).numberOf);
    const issue = gh("POST", `repos/${repo}/issues`, w);
    state.tickets[b.id] = { number: issue.number, id: issue.id };
    // the tracker's answer is the ticket as it shows now
    byNumber[issue.number] = issue;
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
    if (shows(byNumber[t.number], w)) continue;
    gh("PATCH", `repos/${repo}/issues/${t.number}`, written(w, byNumber[t.number]));
    changed++;
    console.log(`updated #${t.number} ${w.title}`);
  }
  console.log(`tickets: ${made} created, ${changed} updated, ${p.blocks.length} in all`);
}

function syncTracking() {
  const { byNumber } = survey();
  for (const b of p.blocks) if (!state.tickets[b.id]) throw new Error(`${b.id} has no ticket yet. Run --tickets first.`);
  const w = wantTracking((id) => state.tickets[id].number);
  if (!state.tracking) {
    const issue = gh("POST", `repos/${repo}/issues`, w);
    state.tracking = { number: issue.number, id: issue.id };
    console.log(`created #${issue.number} ${w.title}`);
  } else if (!shows(byNumber[state.tracking.number], w)) {
    gh("PATCH", `repos/${repo}/issues/${state.tracking.number}`, written(w, byNumber[state.tracking.number]));
    console.log(`updated #${state.tracking.number} ${w.title}`);
  } else console.log(`#${state.tracking.number} ${w.title} is up to date`);
  save();
}

function syncRelations() {
  if (!state.tracking) throw new Error(`"${TRACKING_TITLE}" has no ticket yet. Run --tracking first.`);
  for (const b of p.blocks) if (!state.tickets[b.id]) throw new Error(`${b.id} has no ticket yet. Run --tickets first.`);
  const t = (id) => state.tickets[id];
  const due = relationsDue(p, (id) => t(id).number, state.tracking.number, relations());
  // The tracker may say that a relation is there already, when it was made since the question.
  const same = (e) => /already|duplicate|exists/i.test(e.text || "");
  // A step that the tracker refuses stops the stage, and the run ends with 1. The next run asks the
  // tracker again and goes on from what is there.
  const stopped = (text) => { console.error(text); process.exitCode = 1; };
  let subs = 0;
  for (const id of due.sub) {
    try {
      gh("POST", `repos/${repo}/issues/${state.tracking.number}/sub_issues`, { sub_issue_id: t(id).id });
    } catch (e) {
      if (!same(e)) { stopped(`sub-tickets: stopped at ${id}. ${e.message}`); break; }
    }
    subs++;
  }
  console.log(`sub-tickets: ${subs} added, ${p.blocks.length - due.sub.length + subs} of ${p.blocks.length} in all`);
  const total = p.blocks.reduce((n, b) => n + before(p, b).length, 0);
  let blocks = 0, gone = 0, stop = false;
  // a link the plan no longer has is taken away first, so that a link in the other direction can be made
  for (const [id, d] of due.unblock) {
    try {
      gh("DELETE", `repos/${repo}/issues/${t(id).number}/dependencies/blocked_by/${t(d).id}`);
    } catch (e) {
      if (!/HTTP 404/.test(e.text || "")) { stopped(`blocked by: could not take ${d} away from ${id}. ${e.message}`); stop = true; break; }
    }
    gone++;
  }
  for (const [id, d] of stop ? [] : due.block) {
    try {
      gh("POST", `repos/${repo}/issues/${t(id).number}/dependencies/blocked_by`, { issue_id: t(d).id });
    } catch (e) {
      if (!same(e)) { stopped(`blocked by: stopped at ${id} after ${d}. ${e.message}`); break; }
    }
    blocks++;
  }
  console.log(`blocked by: ${blocks} added, ${gone} taken away, ${total - due.block.length + blocks} of ${total} in all`);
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
} else if (has("--check")) {
  process.exitCode = check();
} else {
  const run = { "--labels": syncLabels, "--milestones": () => milestones({ write: true }), "--tickets": syncTickets, "--tracking": syncTracking, "--relations": syncRelations };
  try {
    for (const s of stages) run[s]();
  } finally {
    save();
  }
}
