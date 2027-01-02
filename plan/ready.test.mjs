// Tests of the readiness check. Run: node --test plan/ready.test.mjs
// No network: the tracker is a stand-in that answers from a list.
import { test } from "node:test";
import assert from "node:assert/strict";
import path from "node:path";
import { spawnSync } from "node:child_process";
import { fileURLToPath } from "node:url";
import { plan as loadPlan, before, builtFromFreezeProblems, current, earlier, gateOf, laterProblems, noPhaseGateProblems, postponedProblems, schedule } from "./lib.mjs";
import { DAY_HOURS, PHASES, PROFILE, WIDTHS } from "./rates.mjs";
import { blockOfPull, readiness, ticketState, touched } from "./ready.mjs";

const p = loadPlan("ahead");
const numberOf = (id) => Number(id.slice(1)); // here B08 is ticket 8
const ticketsOf = (ids) => ids.map(numberOf);
// A tracker in which the named tickets are closed, some of them as not planned, and the named pull requests are open.
const tracker = ({ closed = [], notPlanned = [], pulls = [], comments = {} } = {}) => ({
  ticket: (n) => ({ closed: closed.includes(n) || notPlanned.includes(n), merged: !notPlanned.includes(n), how: "as not planned", comments: comments[n] || 0 }),
  pulls: () => pulls,
});
const text = (r) => r.lines.join("\n");
const allBefore = (id) => ticketsOf(before(p, p.byId[id]));

test("a block with nothing before it may start", () => {
  const r = readiness(p, "B01", numberOf, tracker());
  assert.equal(r.ok, true);
  assert.match(text(r), /Starts after\n  ok\s+nothing/);
  assert.match(text(r), /B01 may start\.$/);
});

test("a block waits for every block it starts after, and for its gate", () => {
  const pre = before(p, p.byId.B08);
  assert.ok(pre.length > 1, "B08 starts after a block and has a gate");
  const one = readiness(p, "B08", numberOf, tracker({ closed: ticketsOf(pre.slice(1)) }));
  assert.equal(one.ok, false);
  assert.equal(one.problems, 1);
  assert.match(text(one), new RegExp(`NOT\\s+${pre[0]} · .* \\(#${numberOf(pre[0])}\\) is still open`));
  assert.match(text(one), /B08 cannot start yet\.$/);
  assert.equal(readiness(p, "B08", numberOf, tracker({ closed: ticketsOf(pre) })).ok, true);
});

test("a ticket that was closed as not planned is not a merged block", () => {
  const r = readiness(p, "B02", numberOf, tracker({ notPlanned: [1] }));
  assert.equal(r.ok, false);
  assert.match(text(r), /NOT\s+B01 · .* \(#1\) was closed as not planned, so its work is not merged/);
});

test("only a ticket that was closed as completed counts as merged", () => {
  const state = (state, state_reason) => ticketState({ state, state_reason, comments: 2 });
  assert.deepEqual(state("closed", "completed"), { closed: true, merged: true, how: "as completed", comments: 2 });
  assert.deepEqual([state("closed", "not_planned").merged, state("closed", "not_planned").how], [false, "as not planned"]);
  assert.deepEqual([state("closed", "duplicate").merged, state("closed", "duplicate").how], [false, "as a duplicate"]);
  assert.deepEqual([state("closed", null).merged, state("closed", null).how], [false, "without saying that it is completed"], "a closed ticket with no reason is not taken for merged");
  assert.deepEqual([state("open", null).closed, state("open", "reopened").closed], [false, false]);
});

test("a pull request that moves a file touches its old path as well", () => {
  const files = touched([{ filename: "crates/hive-store/src/log/a.rs" }, { filename: "docs/moved.rs", previous_filename: "crates/hive-store/src/sqlite/a.rs" }]);
  assert.deepEqual(files, ["crates/hive-store/src/log/a.rs", "docs/moved.rs", "crates/hive-store/src/sqlite/a.rs"]);
  const pull = { number: 95, branch: "b10-projections", body: "Block: B10", files: touched([{ filename: "docs/moved.rs", previous_filename: "crates/hive-store/src/sqlite/a.rs" }]) };
  const r = readiness(p, "B08", numberOf, tracker({ closed: allBefore("B08"), pulls: [pull] }));
  assert.equal(r.ok, false);
  assert.match(text(r), /pull request #95 \(b10-projections\) is open and touches crates\/hive-store\/src\/sqlite\/a\.rs$/m);
});

test("an open pull request of another block on its paths holds a block back", () => {
  const pull = { number: 90, branch: "b10-projections", body: "Block: B10\n\nWhat it does.", files: ["crates/hive-store/src/sqlite/mod.rs", "crates/hive-store/src/log/mod.rs", "crates/hive-store/src/projections/cost/mod.rs"] };
  const r = readiness(p, "B08", numberOf, tracker({ closed: allBefore("B08"), pulls: [pull] }));
  assert.equal(r.ok, false);
  assert.match(text(r), /NOT\s+pull request #90 \(b10-projections\) is open and touches crates\/hive-store\/src\/sqlite\/mod\.rs and 1 more of its paths/);
});

test("its own pull request does not, and neither does one that keeps to other paths", () => {
  const own = { number: 91, branch: "work", body: "Block: B08", files: ["crates/hive-store/src/sqlite/mod.rs"] };
  const byBranch = { number: 92, branch: "b08-event-store", body: "", files: ["crates/hive-store/src/log/mod.rs"] };
  const elsewhere = { number: 93, branch: "b10-projections", body: "Block: B10", files: ["crates/hive-store/Cargo.toml", "Cargo.lock", "crates/hive-store/src/projections/cost/mod.rs"] };
  const r = readiness(p, "B08", numberOf, tracker({ closed: allBefore("B08"), pulls: [own, byBranch, elsewhere] }));
  assert.equal(r.ok, true, text(r));
  assert.match(text(r), /ok\s+no open pull request of another block touches them/);
});

test("a path that is held in turn counts for each of its blocks", () => {
  const pull = { number: 94, branch: "b07-fix", body: "Block: B07", files: ["crates/hive-store/src/ingest/mod.rs"] };
  const r = readiness(p, "B09", numberOf, tracker({ closed: allBefore("B09"), pulls: [pull] }));
  assert.equal(r.ok, false);
  assert.match(text(r), /pull request #94 \(b07-fix\) is open and touches crates\/hive-store\/src\/ingest\/mod\.rs$/m);
});

test("a block that joins another may start while that one's pull request is open on a path they hold in turn", () => {
  // B50 joins B43, and the two hold the folder of `hive run` in turn, B43 first.
  assert.ok(p.byId.B50.after.includes("B43") && !before(p, p.byId.B50).includes("B43"));
  const engine = { number: 96, branch: "b43-runs", body: "Block: B43", files: ["crates/hive/src/cli/run/mod.rs", "crates/hive/src/cli/run/args.rs", "crates/hive-orch/src/runs/mod.rs"] };
  const r = readiness(p, "B50", numberOf, tracker({ closed: allBefore("B50"), pulls: [engine] }));
  assert.equal(r.ok, true, text(r));
  assert.match(text(r), /^\s+pull request #96 \(b43-runs\) of B43 is open on crates\/hive\/src\/cli\/run\/mod\.rs and 1 more of its paths, held in turn with B43\. This block joins B43, and leaves those paths alone until B43 is merged$/m);
  assert.match(text(r), /ok\s+no open pull request of another block touches them/);
  // A path of B50 alone is another matter, also in a pull request of B43.
  const crossing = { ...engine, files: [...engine.files, "ui/src/tabs/templates/a.vue"] };
  const held = readiness(p, "B50", numberOf, tracker({ closed: allBefore("B50"), pulls: [crossing] }));
  assert.equal(held.ok, false);
  assert.match(text(held), /NOT\s+pull request #96 \(b43-runs\) is open and touches ui\/src\/tabs\/templates\/a\.vue$/m);
  // The other way round, the block that is joined does not start while the joining one is on the path.
  const cockpit = { number: 97, branch: "b50-launch", body: "Block: B50", files: ["crates/hive/src/cli/run/mod.rs"] };
  const first = readiness(p, "B43", numberOf, tracker({ closed: allBefore("B43"), pulls: [cockpit] }));
  assert.equal(first.ok, false);
  assert.match(text(first), /NOT\s+pull request #97 \(b50-launch\) is open and touches crates\/hive\/src\/cli\/run\/mod\.rs$/m);
  // A pull request of a third block on the same path holds B50 back as before.
  const third = { number: 98, branch: "b45-planner", body: "Block: B45", files: ["crates/hive/src/cli/run/mod.rs"] };
  assert.equal(readiness(p, "B50", numberOf, tracker({ closed: allBefore("B50"), pulls: [third] })).ok, false);
});

test("a block whose ticket is closed does not start again", () => {
  const r = readiness(p, "B01", numberOf, tracker({ closed: [1] }));
  assert.equal(r.ok, false);
  assert.match(text(r), /Its ticket\n  NOT\s+is closed already/);
});

test("the open points and the needs of the block are printed, with a pointer to the answers on the ticket", () => {
  const r = readiness(p, "B02", numberOf, tracker({ closed: [1], comments: { 2: 3 } }));
  assert.equal(r.ok, true);
  assert.match(text(r), /has 3 comments\. An answer of the person there replaces a recommendation below/);
  assert.match(text(r), /Open points\..*\n  - Which test runner\? `cargo-nextest`/);
  assert.match(text(r), /Needs\n  - The repository's Actions settings/);
  // A needs line that only repeats which blocks come first is left out.
  assert.doesNotMatch(text(readiness(p, "B01", numberOf, tracker())), /\nNeeds\n/);
});

test("an acceptance that owns no path is still checked for what comes before it", () => {
  const accept = p.blocks.find((b) => b.accept && !b.owns.length);
  const r = readiness(p, accept.id, numberOf, tracker({ closed: allBefore(accept.id) }));
  assert.equal(r.ok, true, text(r));
  assert.equal(readiness(p, accept.id, numberOf, tracker({ closed: allBefore(accept.id).slice(1) })).ok, false);
  assert.match(text(r), /Paths\n  ok\s+none of its own\. A fix lands in the block that owns its path/);
});

test("an acceptance does not wait for the blocks it leaves to the next, and the next one does", () => {
  const left = p.byId.B26.accept.later;
  assert.ok(left.length, "B26 leaves blocks to B40");
  const mine = p.blocks.filter((b) => b.phase === 1 && !b.accept).map((b) => b.id);
  assert.deepEqual(before(p, p.byId.B26).filter((id) => mine.includes(id)).sort(), mine.filter((id) => !left.includes(id)).sort());
  for (const id of left) assert.ok(before(p, p.byId.B40).includes(id), `B40 starts after ${id}`);
  // B26 may start with every block that it leaves still open, and B40 may not.
  const open = ticketsOf(left);
  assert.equal(readiness(p, "B26", numberOf, tracker({ closed: allBefore("B26") })).ok, true);
  assert.ok(allBefore("B26").every((n) => !open.includes(n)));
  const r = readiness(p, "B40", numberOf, tracker({ closed: allBefore("B40").filter((n) => !open.includes(n)) }));
  assert.equal(r.ok, false);
  assert.equal(r.problems, left.length);
});

test("an acceptance leaves to the next only blocks of its own phase, and the last phase leaves none", () => {
  assert.deepEqual(laterProblems(p.blocks), []);
  // The plan with B26 leaving the named blocks to the next acceptance instead, and B68 leaving B67.
  const leaving = (later, last = []) => p.blocks.map((b) => (b.id === "B26" ? { ...b, accept: { ...b.accept, later } } : b.id === "B68" ? { ...b, accept: { ...b.accept, later: last } } : b));
  const says = (later, last) => laterProblems(leaving(later, last));
  assert.deepEqual(says(["B99"]), ["B26: leaves B99 to the next acceptance, which is no block of its phase"]);
  assert.deepEqual(says(["B27"]), ["B26: leaves B27 to the next acceptance, which is no block of its phase"]);
  assert.deepEqual(says(["B05"]), ["B26: leaves B05 to the next acceptance, which is no block of its phase"]);
  assert.deepEqual(says(["B26"]), ["B26: leaves B26 to the next acceptance, which is no block of its phase"]);
  assert.deepEqual(says(["B23"], ["B67"]), ["B68: leaves blocks to the next acceptance, and its phase is the last"]);
});

test("no block of a postponed phase may start, whatever is merged", () => {
  const off = p.blocks.filter((b) => PHASES[b.phase].postponed);
  assert.deepEqual([...new Set(off.map((b) => b.phase))], [4, 5]);
  for (const b of off) {
    for (const asked of [tracker({ closed: allBefore(b.id) }), null]) {
      const r = readiness(p, b.id, numberOf, asked);
      assert.equal(r.ok, false, b.id);
      assert.equal(r.problems, 1, b.id);
      assert.match(text(r), new RegExp(`Its phase\\n  NOT\\s+phase ${b.phase} was postponed on \\d{4}-\\d\\d-\\d\\d, by a decision of the person`));
      assert.match(text(r), new RegExp(`${b.id} cannot start yet\\.$`));
    }
  }
  assert.doesNotMatch(text(readiness(p, "B52", numberOf, tracker())), /was postponed on/);
});

test("the calendar leaves the postponed phases out, and the mark alone does it", () => {
  const ids = current(p).map((b) => b.id).sort();
  const s = schedule(p, PROFILE);
  assert.deepEqual(Object.keys(s.end).sort(), ids);
  assert.deepEqual(Object.keys(s.phaseEnd), PHASES.filter((ph) => !ph.postponed).map((ph) => String(ph.n)));
  // Taken up again, every block is in the calendar and the last acceptance ends it.
  const kept = PHASES.map((ph) => ph.postponed);
  try {
    for (const ph of PHASES) delete ph.postponed;
    const all = schedule(p, PROFILE);
    assert.equal(Object.keys(all.end).length, p.blocks.length);
    assert.equal(all.path.at(-1), "B68");
    assert.equal(readiness(p, "B53", numberOf, tracker({ closed: allBefore("B53") })).ok, true);
  } finally {
    PHASES.forEach((ph, i) => { if (kept[i]) ph.postponed = kept[i]; });
  }
});

test("what comes after a postponed phase is postponed as well", () => {
  assert.deepEqual(postponedProblems(PHASES), []);
  assert.deepEqual(postponedProblems([{ n: 3 }, { n: 4, postponed: "2026-12-24" }, { n: 5 }]), ["phase 5: follows a postponed phase and is not postponed"]);
});

test("the days of use of phase 3 may run inside those of phase 2, and its acceptance closes after that one", () => {
  // It may start while B40 is open, and not while a block is open that B40 starts after.
  assert.ok(!before(p, p.byId.B52).includes("B40") && p.byId.B52.after.includes("B40"));
  for (const id of before(p, p.byId.B40)) assert.ok(before(p, p.byId.B52).includes(id), `B52 starts after ${id}`);
  const r = readiness(p, "B52", numberOf, tracker({ closed: allBefore("B52") }));
  assert.equal(r.ok, true, text(r));
  assert.match(text(r), /Closes after\n\s+B40 · .* \(#40\)\. The days of use of this block may run inside its days/);
  assert.equal(readiness(p, "B52", numberOf, tracker({ closed: allBefore("B52").filter((n) => n !== 38) })).ok, false);
  // No other acceptance does this.
  for (const [id, prev] of [["B40", "B26"], ["B62", "B52"], ["B68", "B62"]]) assert.ok(before(p, p.byId[id]).includes(prev), `${id} starts after ${prev}`);
  for (const opts of [...WIDTHS.map((width) => ({ width })), PROFILE, { width: 999 }]) {
    const s = schedule(p, opts);
    const name = JSON.stringify(opts);
    assert.ok(s.start.B52 >= s.start.B40, `${name}: its days start with those of B40 or later`);
    // With six agents phase 3 is built after the week, and nothing overlaps.
    assert.equal(s.start.B52 < s.end.B40, opts.width !== 6, `${name}: whether its days start before B40 is closed`);
    assert.equal(s.end.B52, Math.max(s.end.B40, s.start.B52 + p.byId.B52.wall), `${name}: it closes after its days and after B40, and nothing is added for the join`);
    // A day in which both are in use counts once.
    const both = Math.max(0, Math.min(s.start.B40 + 7 * DAY_HOURS, s.start.B52 + 3 * DAY_HOURS) - s.start.B52);
    assert.ok(Math.abs(s.use - ((3 + 7 + 3) * DAY_HOURS - both)) < 1e-6, name);
  }
  // Where phase 3 is built when the week begins, its days are over before the week is, and it waits for B40.
  const early = { ...p, blocks: p.blocks.map((b) => (b.phase === 3 && !b.accept ? { ...b, wall: 0.1 } : b)) };
  early.byId = Object.fromEntries(early.blocks.map((b) => [b.id, b]));
  const s = schedule(early, { width: 999 });
  assert.ok(s.start.B52 + early.byId.B52.wall < s.end.B40);
  assert.equal(s.end.B52, s.end.B40);
  assert.equal(s.hours, s.end.B40);
});

test("without the tracker the answer says that it was not asked", () => {
  const r = readiness(p, "B08", numberOf, null);
  assert.equal(r.ok, true);
  assert.equal(r.asked, false);
  assert.match(text(r), /: not asked/);
  assert.doesNotMatch(text(r), /B08 may start\./);
  assert.match(text(r), /The tracker was not asked, so whether it may start is not known\.$/);
});

test("a pull request names its block in its text, or in the name of its branch", () => {
  assert.equal(blockOfPull({ body: "Block: B08\n\nText", branch: "anything" }), "B08");
  assert.equal(blockOfPull({ body: "Some words first.\n\n  block: b08", branch: "b10-x" }), "B08", "the text decides before the branch");
  assert.equal(blockOfPull({ body: "", branch: "b08-event-store" }), "B08");
  assert.equal(blockOfPull({ body: null, branch: "B08" }), "B08");
  assert.equal(blockOfPull({ body: "Block: B00", branch: "b08-x" }), "B00", "the form's placeholder is not a block, and the plan says so");
  assert.equal(blockOfPull({ body: "This block: none", branch: "b081-x" }), null);
  assert.equal(blockOfPull({ body: "It unblocks B09.", branch: "fix-typo" }), null);
});

const cli = path.join(path.dirname(fileURLToPath(import.meta.url)), "ready.mjs");
const run = (...argv) => spawnSync(process.execPath, [cli, ...argv], { encoding: "utf8" });

test("the command reads the plan, the map and the ticket numbers of this repository", () => {
  const r = run("b02", "--offline");
  assert.equal(r.status, 3, "without the tracker the answer is not known, and the command does not end as if the block may start");
  assert.match(r.stdout, /^B02 · CI on three systems \(#\d+\), wave 1\n\nStarts after\n\s+B01 · Workspace skeleton and path ownership \(#\d+\): not asked/);
  assert.equal(run("B99", "--offline").status, 2);
  const usage = run();
  assert.equal(usage.status, 2);
  assert.match(usage.stdout, /^Usage: node plan\/ready\.mjs <block> \[--offline\]/);
  assert.match(usage.stdout, /Nothing is written to it\.\n$/, "the usage text ends where the comment at the top of the file ends");
});

test("a block that joins the plan later takes the next free number and belongs to its phase", () => {
  const p = loadPlan("ahead");
  // The files hold the blocks by phase, and the plan holds them by number.
  assert.deepEqual(p.blocks.map((b) => b.id), p.blocks.map((_, i) => "B" + String(i + 1).padStart(2, "0")));
  const late = p.blocks.filter((b, i) => p.blocks.slice(0, i).some((x) => x.phase > b.phase));
  assert.deepEqual(late.map((b) => [b.id, b.phase]), [["B69", 2], ["B70", 3], ["B71", 3]]);
  for (const b of late) {
    // It starts by the gate of its phase, and the person took that gate away from phase 3. The
    // acceptance of that phase waits for it as for any other, unless it leaves the block to the next one, as
    // that of phase 3 leaves B70 and B71.
    assert.equal(gateOf(p, b), p.freeze.id);
    const left = p.accept[b.phase].accept.later || [];
    assert.equal(left.includes(b.id), b.phase === 3);
    assert.equal(before(p, p.accept[b.phase]).includes(b.id), b.phase !== 3);
    // The acceptance of the next phase waits for it as well where it was left to that one, or where its own days of
    // use may run inside those of this one, as those of B52 may inside those of B40.
    const next = p.accept[b.phase + 1];
    assert.equal(before(p, next).includes(b.id), left.includes(b.id) || Boolean(next.accept.inside));
    assert.ok(p.blocks.every((x) => x.accept || x.phase >= b.phase || !before(p, x).includes(b.id)));
  }
});

test("a block with the mark waits for the acceptance of no phase, and every other for its gate", () => {
  const p = loadPlan("ahead");
  assert.deepEqual(p.blocks.filter((b) => b.noPhaseGate).map((b) => b.id), ["B70", "B71"]);
  const accepted = p.blocks.filter((b) => b.accept).map((b) => b.id);
  for (const id of ["B70", "B71"]) {
    assert.equal(gateOf(p, p.byId[id]), p.freeze.id);
    // Neither what it starts after nor what it joins brings an acceptance back in.
    assert.deepEqual([...earlier(p, id, true)].filter((x) => accepted.includes(x)), []);
    // Without the mark of their phase theirs holds alone, and the strict order knows neither.
    assert.equal(gateOf(p, p.byId[id], "gated"), p.freeze.id);
    assert.equal(gateOf(p, p.byId[id], "strict"), "B40");
    const r = readiness(p, id, numberOf, null);
    assert.doesNotMatch(text(r), /B26/);
    // They need the simple conversation and not the whole of B32 and B38, so neither is waited for.
    assert.deepEqual(before(p, p.byId[id]), ["B69", p.freeze.id]);
    assert.ok(p.byId[id].after.includes("B32") && p.byId[id].after.includes("B38"));
  }
  assert.equal(gateOf(p, p.byId.B50, "gated"), "B26");

  assert.deepEqual(noPhaseGateProblems(p.blocks), []);
  const day = "2026-12-25";
  assert.deepEqual(noPhaseGateProblems([{ id: "B01", phase: 3, noPhaseGate: day }, { id: "B02", phase: 3 }]), []);
  for (const wrong of [{ phase: 2, noPhaseGate: day }, { phase: 3, noPhaseGate: true }, { phase: 3, noPhaseGate: day, accept: { days: 3 } }]) {
    assert.equal(noPhaseGateProblems([{ id: "B01", ...wrong }]).length, 1, JSON.stringify(wrong));
  }
});

test("the blocks of phase 3 are built from the freeze on, and nothing is accepted earlier for it", () => {
  const p = loadPlan("ahead");
  assert.deepEqual(PHASES.filter((ph) => ph.builtFromFreeze).map((ph) => ph.n), [3]);
  const ids = p.blocks.filter((b) => b.phase === 3 && !b.accept && !b.noPhaseGate).map((b) => b.id);
  assert.deepEqual(ids, ["B41", "B42", "B43", "B44", "B45", "B46", "B47", "B48", "B49", "B50", "B51"]);
  const accepted = p.blocks.filter((b) => b.accept).map((b) => b.id);
  for (const id of ids) {
    assert.equal(gateOf(p, p.byId[id]), p.freeze.id);
    assert.equal(gateOf(p, p.byId[id], "gated"), "B26");
    assert.equal(gateOf(p, p.byId[id], "strict"), "B40");
    // What it starts after is waited for as before, and nothing of that brings an acceptance back in.
    assert.deepEqual(before(p, p.byId[id]), [...p.byId[id].deps, p.freeze.id]);
    assert.deepEqual([...earlier(p, id, true)].filter((x) => accepted.includes(x)), []);
    const open = readiness(p, id, numberOf, tracker({ closed: allBefore(id) }));
    assert.equal(open.ok, true, text(open));
    assert.equal(readiness(p, id, numberOf, tracker({ closed: allBefore(id).slice(1) })).ok, false);
  }
  // The acceptances wait for what they waited for, and a phase that is taken up again for its gate.
  const gated = loadPlan("gated");
  for (const id of accepted) assert.deepEqual(before(p, p.byId[id]), before(gated, gated.byId[id], "gated"), id);
  assert.ok(before(p, p.byId.B40).includes("B26"));
  assert.ok(before(p, p.byId.B40).every((id) => before(p, p.byId.B52).includes(id)));
  assert.equal(gateOf(p, p.byId.B53), "B40");

  assert.deepEqual(builtFromFreezeProblems(PHASES), []);
  const day = "2027-01-02";
  assert.deepEqual(builtFromFreezeProblems([{ n: 2 }, { n: 3, builtFromFreeze: day }]), []);
  for (const wrong of [{ n: 2, builtFromFreeze: day }, { n: 3, builtFromFreeze: true }, { n: 3, builtFromFreeze: "soon" }]) {
    assert.equal(builtFromFreezeProblems([wrong]).length, 1, JSON.stringify(wrong));
  }
});

test("six blocks of phase 3 join the blocks that they started after, and are finished after them", () => {
  const p = loadPlan("ahead");
  const joined = { B41: ["B14"], B43: ["B32", "B36"], B45: ["B31"], B48: ["B29", "B30"], B49: ["B37"], B50: ["B38"] };
  for (const [id, others] of Object.entries(joined)) {
    for (const other of others) {
      assert.ok(p.byId[id].after.includes(other), `${id} joins ${other}`);
      // It may start while that block is open, whatever it starts after itself.
      assert.ok(!earlier(p, id).has(other), `${id} does not wait for ${other}`);
      // It is not finished before it, in any calendar.
      for (const opts of [...WIDTHS.map((width) => ({ width })), PROFILE, { width: 999 }]) {
        const s = schedule(p, opts);
        assert.ok(s.end[id] > s.end[other], `${JSON.stringify(opts)}: ${id} is finished after ${other}`);
      }
    }
  }
  // No block of phase 3 but these, and B70 and B71 before them, was given another order.
  const starts = Object.fromEntries(p.blocks.filter((b) => b.phase === 3 && !b.accept).map((b) => [b.id, b.deps]));
  assert.deepEqual(starts, { B41: [], B42: ["B08"], B43: [], B44: ["B11", "B34"], B45: ["B11"], B46: ["B11", "B28"], B47: ["B34"], B48: [], B49: ["B20"], B50: [], B51: ["B11"], B70: ["B69"], B71: ["B69"] });
  // The acceptances wait for both sides of each join: B14 stands before B40 by way of B26, the acceptance of its own phase.
  for (const id of ["B40", "B52"]) for (const other of Object.values(joined).flat()) assert.ok(earlier(p, id).has(other), `${id} starts after ${other}`);
  for (const id of Object.keys(joined)) assert.ok(before(p, p.byId.B52).includes(id), `B52 starts after ${id}`);
});
