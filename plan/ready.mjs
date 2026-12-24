// Usage: node plan/ready.mjs <block> [--offline]
//
// May a block start? It may when every block it starts after is merged and no pull request in flight
// touches its paths. The answer comes from the plan, the ownership map and the tracker, and no model is
// called. This is the check behind the preflight of a block: docs/plan.md, section 2.
//
// One pull request on its paths does not hold a block back: that of a block it joins, on a path the
// two hold in turn. The block may start before that one is merged, and leaves the path alone until then.
//
// No block of a phase that the person postponed may start, whatever is merged. plan/rates.mjs marks the phase.
//
// It also prints what the block's coordinator has to read first: the open points with their
// recommendations, and what only the person can provide.
//
//   --offline    do not ask the tracker. The block is looked up in the plan and the map, and the answer
//                says that the rest was not asked.
//
// It ends with 0 when the block may start, with 1 when it may not, with 3 when the tracker was not
// asked and the answer is therefore not known, and with 2 when it could not run.
//
// The plan, the map and the numbers of the tickets are read from the checkout it runs in, so the
// answer is as fresh as that checkout. Run it on the head of the main branch.
//
// The tracker is GitHub, reached through its command line `gh`. Nothing is written to it.
import fs from "node:fs";
import { execFileSync } from "node:child_process";
import { fileURLToPath } from "node:url";
import { plan as loadPlan, before, earlier, insideOf, postponedOn } from "./lib.mjs";
import { ownerOf } from "./owner.mjs";
import { repeatsOnly, titleOf } from "./ticket.mjs";
import { REPO } from "./rates.mjs";

// The block a pull request belongs to: the line "Block: B08" of its text, or a branch named b08-...
export function blockOfPull(pull) {
  const m = /^\s*Block:\s*(B\d\d)\b/im.exec(pull.body || "") || /^(b\d\d)(?!\d)/i.exec(pull.branch || "");
  return m ? m[1].toUpperCase() : null;
}

// `tracker` answers two questions, or is null when the tracker is not asked:
//   ticket(number)   { closed, merged, how, comments }. `merged` is true for a ticket that was closed as
//                    completed, and false for one closed as not planned or as a duplicate, which `how` names
//   pulls()          the open pull requests, each { number, branch, body, files }. `files` holds every
//                    path a pull request touches, the old path of a moved file included
// `numberOf(id)` is the ticket of a block. Returns the lines to print and whether the block may start.
export function readiness(p, id, numberOf, tracker) {
  const b = p.byId[id];
  const name = (x) => `${titleOf(p.byId[x])} (#${numberOf(x)})`;
  const out = { lines: [], problems: 0, asked: tracker !== null };
  const say = (ok, text) => {
    out.lines.push(`  ${ok === null ? "    " : ok ? "ok  " : "NOT "} ${text}`);
    if (ok === false) out.problems++;
  };

  out.lines.push(`${name(id)}, wave ${b.wave}`, "");
  if (postponedOn(b)) {
    out.lines.push("Its phase");
    say(false, `phase ${b.phase} was postponed on ${postponedOn(b)}, by a decision of the person. None of its blocks starts until the person takes it up again`);
    out.lines.push("");
  }
  out.lines.push("Starts after");
  const pre = before(p, b);
  if (!pre.length) say(true, "nothing");
  for (const d of pre) {
    if (!tracker) say(null, `${name(d)}: not asked`);
    else {
      const t = tracker.ticket(numberOf(d));
      say(t.closed && t.merged, `${name(d)} ${t.closed ? (t.merged ? "is closed" : `was closed ${t.how}, so its work is not merged`) : "is still open"}`);
    }
  }

  const inside = insideOf(p, b);
  if (inside) out.lines.push("", "Closes after"), say(null, `${name(inside.id)}. The days of use of this block may run inside its days`);

  out.lines.push("", "Paths");
  if (b.owns.length) say(true, `${b.owns.length} ${b.owns.length === 1 ? "pattern" : "patterns"} in plan/owners.toml`);
  else say(true, "none of its own. A fix lands in the block that owns its path");
  if (tracker) {
    let busy = 0;
    // The blocks this block joins and does not start after. It may start before such a block is merged.
    const started = earlier(p, id);
    const joined = new Set([...earlier(p, id, true)].filter((x) => !started.has(x)));
    const some = (list) => (list.length === 1 ? list[0] : `${list[0]} and ${list.length - 1} more of its paths`);
    for (const pull of tracker.pulls()) {
      const other = blockOfPull(pull);
      if (other === id) continue;
      const mine = pull.files.filter((f) => {
        const o = ownerOf(p.owners, f);
        return o.kind === "block" && o.blocks.includes(id);
      });
      if (!mine.length) continue;
      // A path that this block holds in turn with a block it joins is that block's until it is merged.
      // Its pull request there is as the plan has it, and this block leaves the path alone until then.
      const theirs = joined.has(other) ? mine.filter((f) => ownerOf(p.owners, f).blocks.includes(other)) : [];
      const rest = mine.filter((f) => !theirs.includes(f));
      if (theirs.length) say(null, `pull request #${pull.number} (${pull.branch}) of ${other} is open on ${some(theirs)}, held in turn with ${other}. This block joins ${other}, and leaves ${theirs.length === 1 ? "that path" : "those paths"} alone until ${other} is merged`);
      if (!rest.length) continue;
      busy++;
      say(false, `pull request #${pull.number} (${pull.branch}) is open and touches ${some(rest)}`);
    }
    if (!busy) say(true, "no open pull request of another block touches them");
    const own = tracker.ticket(numberOf(id));
    out.lines.push("", "Its ticket");
    say(!own.closed, own.closed ? "is closed already" : "is open");
    if (own.comments) say(null, `has ${own.comments} ${own.comments === 1 ? "comment" : "comments"}. An answer of the person there replaces a recommendation below`);
  }

  if (b.open.length) {
    out.lines.push("", "Open points. The recommendation is taken, unless the person answered otherwise on the ticket");
    for (const [q, r] of b.open) out.lines.push(`  - ${q} ${r}`);
  }
  const needs = b.needs.filter((s) => !repeatsOnly(s));
  if (needs.length) {
    out.lines.push("", "Needs");
    for (const n of needs) out.lines.push(`  - ${n}`);
  }
  out.ok = out.problems === 0;
  out.lines.push("", !out.ok ? `${id} cannot start yet.` : out.asked ? `${id} may start.` : `${id} has its place in the plan and the map. The tracker was not asked, so whether it may start is not known.`);
  return out;
}

// What GitHub says of a ticket. The ticket of a block is closed as completed when its change is
// merged. Any other reason means that the work is not on the main branch.
export function ticketState(t) {
  const how = { completed: "as completed", not_planned: "as not planned", duplicate: "as a duplicate" }[t.state_reason] || "without saying that it is completed";
  return { closed: t.state === "closed", merged: t.state_reason === "completed", how, comments: t.comments };
}

// Every path a pull request touches, from GitHub's list of its files. A moved file is touched at its
// old path as well.
export const touched = (files) => files.flatMap((f) => (f.previous_filename ? [f.filename, f.previous_filename] : [f.filename]));

function ghTracker() {
  const gh = (route) => JSON.parse(execFileSync("gh", ["api", route], { encoding: "utf8", maxBuffer: 64 * 1024 * 1024, stdio: ["ignore", "pipe", "pipe"] }));
  const all = (route) => {
    const list = [];
    for (let page = 1; ; page++) {
      const part = gh(`${route}${route.includes("?") ? "&" : "?"}per_page=100&page=${page}`);
      list.push(...part);
      if (part.length < 100) return list;
    }
  };
  return {
    ticket: (number) => ticketState(gh(`repos/${REPO}/issues/${number}`)),
    pulls: () => all(`repos/${REPO}/pulls?state=open`).map((x) => ({ number: x.number, branch: x.head.ref, body: x.body, files: touched(all(`repos/${REPO}/pulls/${x.number}/files`)) })),
  };
}

function main() {
  const args = process.argv.slice(2);
  const id = (args.find((a) => !a.startsWith("--")) || "").toUpperCase();
  if (!id) {
    // The comment at the top of this file is the usage text.
    const lines = fs.readFileSync(fileURLToPath(import.meta.url), "utf8").split("\n");
    console.log(lines.slice(0, lines.findIndex((l) => !l.startsWith("//"))).map((l) => l.slice(3)).join("\n"));
    return 2;
  }
  const p = loadPlan("ahead");
  if (!p.byId[id]) {
    console.error(`${id} is not a block of the plan`);
    return 2;
  }
  const state = JSON.parse(fs.readFileSync(new URL("./tickets.json", import.meta.url), "utf8"));
  const numberOf = (x) => state.tickets[x]?.number ?? "no ticket";
  let r;
  try {
    r = readiness(p, id, numberOf, args.includes("--offline") ? null : ghTracker());
  } catch (e) {
    console.error(`The tracker could not be asked: ${String(e.stderr || e.message).trim().split("\n").pop()}\nWith --offline the block is looked up in the plan and the map alone.`);
    return 2;
  }
  console.log(r.lines.join("\n"));
  return !r.ok ? 1 : r.asked ? 0 : 3;
}

if (process.argv[1] && fs.realpathSync.native(process.argv[1]) === fs.realpathSync.native(fileURLToPath(import.meta.url))) process.exitCode = main();
