// Tests of what the plan writes to the tracker, and of how it tells that a ticket is up to date.
// Run: node --test plan/ticket.test.mjs
// No network and no model: the tracker's answers are written out here.
import { test } from "node:test";
import assert from "node:assert/strict";
import fs from "node:fs";
import path from "node:path";
import { fileURLToPath } from "node:url";
import { labelsOf, relationsDue, setByPlan, shows, ticketBody, titleOf, trackingBody, withTicks } from "./ticket.mjs";
import { before, plan as loadPlan } from "./lib.mjs";

const here = path.dirname(fileURLToPath(import.meta.url));
const want = { title: "B08 · Event store", body: "<!-- hive-block: B08 -->\n\nOne line.\n\n- [ ] `script` A box\n- [ ] `person` Another box\n", labels: ["block", "area:store", "wave:4"], milestone: 2 };
// A ticket as the tracker gives it.
const issue = (over = {}) => ({ number: 8, title: want.title, body: want.body, labels: want.labels.map((name) => ({ name })), milestone: { number: 2, title: "Phase 1" }, state: "open", ...over });
const boxes = (text) => text.split("\n").filter((l) => /^- \[[ x]\] /.test(l));

test("the tracker shows a ticket as the plan wants it", () => {
  assert.equal(shows(issue(), want), true);
  // The tracker keeps line ends and the blanks at the end of a line in its own way.
  assert.equal(shows(issue({ body: "<!-- hive-block: B08 -->\r\n\r\nOne line.  \r\n\r\n- [ ] `script` A box\r\n- [ ] `person` Another box" }), want), true);
  // A label that the plan does not set is somebody's own, and the order of the labels says nothing.
  assert.equal(shows(issue({ labels: [{ name: "wave:4" }, { name: "help wanted" }, { name: "block" }, { name: "ready" }, { name: "area:store" }] }), want), true);
  // A ticket that is closed shows the plan as well as an open one. The plan never opens or closes a ticket.
  assert.equal(shows(issue({ state: "closed" }), want), true);
  // A box is ticked on the ticket. The tick is the tracker's, and the ticket still shows the plan.
  assert.equal(shows(issue({ body: want.body.replace("- [ ] `script`", "- [x] `script`") }), want), true);
  assert.equal(shows(issue({ body: want.body.replace(/- \[ \]/g, "- [X]").replace(/\n/g, "\r\n") }), want), true);
  // The ticket that holds them all has no milestone, and none is asked of it.
  const { milestone, ...tracking } = want;
  assert.equal(milestone, 2);
  assert.equal(shows(issue({ milestone: null }), tracking), true);
});

test("a ticket that differs from the plan is written again", () => {
  assert.equal(shows(undefined, want), false, "a ticket that the tracker does not have");
  assert.equal(shows(issue({ title: "B08 · Event store on SQLite" }), want), false);
  assert.equal(shows(issue({ body: want.body.replace("One line.", "Another line.") }), want), false);
  assert.equal(shows(issue({ body: want.body.replace("A box", "A box of another kind") }), want), false);
  assert.equal(shows(issue({ body: want.body.replace("- [ ] `script` A box\n", "") }), want), false, "a line of the checklist was taken out by hand");
  assert.equal(shows(issue({ body: want.body.replace("One line.", "One line. [x]") }), want), false, "a tick counts only in the box of a line");
  assert.equal(shows(issue({ body: null }), want), false);
  assert.equal(shows(issue({ labels: [{ name: "block" }, { name: "area:store" }] }), want), false, "a label of the plan is missing");
  assert.equal(shows(issue({ labels: [...issue().labels, { name: "wave:5" }] }), want), false, "a label of the plan that the block does not have");
  assert.equal(shows(issue({ labels: [...issue().labels, { name: "platform" }] }), want), false);
  assert.equal(shows(issue({ milestone: { number: 3 } }), want), false);
  assert.equal(shows(issue({ milestone: null }), want), false);
});

test("a ticket that is written again keeps the ticks of the lines that the plan did not change", () => {
  const shown = "<!-- hive-block: B08 -->\r\n\r\nOld line.\r\n\r\n- [x] `script` A box  \r\n- [X] `person` A box that the plan has since reworded\r\n- [x] `node` A box that the plan no longer has\r\n";
  const next = "<!-- hive-block: B08 -->\n\nNew line.\n\n- [ ] `script` A box\n- [ ] `person` A box that the plan has reworded\n- [ ] `script` A box that is new\n";
  assert.deepEqual(boxes(withTicks(next, shown)), ["- [x] `script` A box", "- [ ] `person` A box that the plan has reworded", "- [ ] `script` A box that is new"]);
  // Nothing but the boxes changes, and what is written shows the plan.
  assert.equal(withTicks(next, shown).replace("- [x]", "- [ ]"), next);
  assert.equal(shows(issue({ body: withTicks(next, shown) }), { ...want, body: next }), true);
  // A ticket without a tick, without a text, or one that the tracker does not have.
  for (const none of [next, "", null, undefined]) assert.equal(withTicks(next, none), next);
  // The same words under another name are another line: who may tick it is part of the line.
  assert.equal(withTicks("- [ ] `person` A box\n", "- [x] `script` A box\n"), "- [ ] `person` A box\n");
  // A tick outside a box of a list is no tick.
  assert.equal(withTicks("- [ ] `script` A box\n", "[x] `script` A box\n> - [x] `script` A box\n"), "- [ ] `script` A box\n");
});

test("the labels that the plan sets are the ones it writes on the tickets", () => {
  const p = loadPlan("ahead");
  for (const b of p.blocks) for (const name of labelsOf(b)) assert.equal(setByPlan(name), true, `${b.id}: ${name}`);
  for (const name of ["ready", "ready-for-agent", "contract-change", "help wanted", "areas", "wave"]) assert.equal(setByPlan(name), false, name);
});

test("every ticket of the plan is up to date against itself, however the tracker keeps its text and whatever is ticked", () => {
  const p = loadPlan("ahead");
  for (const b of p.blocks) {
    const w = { title: titleOf(b), body: ticketBody(p, b, { numberOf: () => 7, links: true }), labels: labelsOf(b), milestone: 1 };
    const kept = { title: w.title, body: w.body.replace(/\n/g, "\r\n"), labels: [{ name: "ready" }, ...w.labels.map((name) => ({ name }))].reverse(), milestone: { number: 1 }, state: "closed" };
    assert.equal(shows(kept, w), true, b.id);
    assert.equal(shows({ ...kept, body: `${kept.body}\r\nA line more.` }, w), false, b.id);
    // The boxes of a ticket are the lines of its checklist, one for each and no other. A tick is kept
    // by the words of its line, so no two lines of one checklist may read alike.
    const lines = boxes(w.body);
    assert.deepEqual(lines, b.done.map(([by, text]) => `- [ ] \`${by}\` ${text}`), b.id);
    assert.equal(new Set(lines).size, lines.length, `${b.id}: two lines of its checklist read alike`);
    // Every box ticked: the ticket still shows the plan, and writing it again loses no tick.
    const ticked = w.body.replace(/^- \[ \] /gm, "- [x] ");
    assert.equal(boxes(ticked).every((l) => l.startsWith("- [x] ")), true, b.id);
    assert.equal(shows({ ...kept, body: ticked.replace(/\n/g, "\r\n") }, w), true, b.id);
    assert.equal(withTicks(w.body, ticked.replace(/\n/g, "\r\n")), ticked, b.id);
  }
  // The ticket that holds them all has no box to tick.
  assert.deepEqual(boxes(trackingBody(p, { numberOf: () => 7, links: true })), []);
});

test("the ticket of a block says which acceptance it does not wait for, and by whose word", () => {
  const p = loadPlan("ahead");
  const says = (id) => ticketBody(p, p.byId[id], { numberOf: (x) => Number(x.slice(1)) }).split("\n").find((l) => l.startsWith("- **Not before**"));
  assert.match(says("B43"), /^- \*\*Not before\*\* .*#7\b.* By a decision of the person of 2027-01-02 this block is built before the acceptance of phase 1\. Its phase is switched on no earlier for that\.$/);
  // The wider word of B70 stands alone, and a block of phase 2 waits for no acceptance anyway.
  assert.match(says("B70"), /It waits for the acceptance of no phase, by a decision of the person of 2026-12-25\.$/);
  assert.match(says("B33"), /No block is built on a contract before the freeze\.$/);
  assert.match(says("B53"), /#40\b.* A block is built once the phase two before its own is accepted\.$/);
  const plan = trackingBody(p, { numberOf: (x) => Number(x.slice(1)) });
  assert.match(plan, / The blocks of phase 3 are built from the contract freeze on, by a decision of the person of 2027-01-02, and the phase is switched on no earlier for that\. B70 and B71 wait for the acceptance of no phase, neither to be built nor to be used\./);
});

test("the relations are asked of the tracker: what is missing is made, and what the plan no longer has is taken away", () => {
  const p = loadPlan("ahead");
  const numberOf = (id) => 100 + Number(id.slice(1));
  const HOLDS = 99;
  // The tracker as the plan wants it.
  const full = () => Object.fromEntries(p.blocks.map((b) => [numberOf(b.id), { parent: HOLDS, blockedBy: before(p, b).map(numberOf) }]));
  assert.deepEqual(relationsDue(p, numberOf, HOLDS, full()), { sub: [], block: [], unblock: [] });
  // A tracker that has no relation yet.
  const all = relationsDue(p, numberOf, HOLDS, {});
  assert.deepEqual(all.sub, p.blocks.map((b) => b.id));
  assert.equal(all.block.length, p.blocks.reduce((n, b) => n + before(p, b).length, 0));
  assert.ok(all.block.length > p.blocks.length);
  assert.deepEqual(all.unblock, []);
  // A relation that somebody took away by hand is made again, and no other is touched.
  const less = full();
  const b = p.blocks.find((x) => before(p, x).length >= 2);
  const [first] = before(p, b);
  less[numberOf(b.id)] = { parent: null, blockedBy: less[numberOf(b.id)].blockedBy.filter((n) => n !== numberOf(first)) };
  assert.deepEqual(relationsDue(p, numberOf, HOLDS, less), { sub: [b.id], block: [[b.id, first]], unblock: [] });
  // A relation between two blocks that the plan does not have is taken away. One to a ticket that is
  // no block of the plan, a contract change for one, is somebody's own and stays.
  const more = full();
  const lone = p.blocks.find((x) => x.id !== "B68" && !before(p, x).includes("B68"));
  more[numberOf(lone.id)].blockedBy.push(numberOf("B68"), 7);
  assert.deepEqual(relationsDue(p, numberOf, HOLDS, more), { sub: [], block: [], unblock: [[lone.id, "B68"]] });
  // A block that is the sub-ticket of another ticket.
  const moved = full();
  moved[numberOf("B03")].parent = 7;
  assert.deepEqual(relationsDue(p, numberOf, HOLDS, moved), { sub: ["B03"], block: [], unblock: [] });
});

test("the state file says which block is which ticket, and holds nothing that a run without a new ticket would change", () => {
  // What a ticket shows and how the tickets are related is read from the tracker. A hash of the last
  // text in this file, or a list of the relations made, would change with a change to the plan, and
  // every such change would need a commit of its own after it.
  const state = JSON.parse(fs.readFileSync(path.join(here, "tickets.json"), "utf8"));
  assert.deepEqual(Object.keys(state).sort(), ["docLinks", "repo", "tickets", "tracking"]);
  const p = loadPlan("ahead");
  // A block that joined the plan has no ticket until the script makes one from the main branch, after
  // the change that adds the block is merged. Such a block has the last numbers of the plan, so a block
  // without a ticket before one that has a ticket is a line that somebody lost.
  const ids = p.blocks.map((b) => b.id);
  assert.deepEqual(Object.keys(state.tickets).sort(), ids.slice(0, Object.keys(state.tickets).length));
  for (const [id, t] of [...Object.entries(state.tickets), ["the plan", state.tracking]]) {
    assert.deepEqual(Object.keys(t).sort(), ["id", "number"], id);
    assert.ok(Number.isInteger(t.number) && Number.isInteger(t.id), id);
  }
  const script = fs.readFileSync(path.join(here, "tickets.mjs"), "utf8");
  assert.doesNotMatch(script, /createHash|\.hash = /, "the script keeps no hash of what it wrote");
  assert.doesNotMatch(script, /state\.(sub|blockedBy)\b(?! *;)[^\n]*(=|push)/, "the script keeps no list of the relations it made");
});
