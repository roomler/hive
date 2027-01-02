// Tests of the verdict, the tickets and the raise. Run: node --test tools/canary/*.test.mjs
// No network: the forge is a stand-in that records what it was asked.
import { test } from "node:test";
import assert from "node:assert/strict";
import { spawnSync } from "node:child_process";
import fs from "node:fs";
import os from "node:os";
import path from "node:path";
import { fileURLToPath, pathToFileURL } from "node:url";
import { verdict, MARKERS, LABEL, OUT, RAISE, keepTickets, ticketsOf, raisePatch, readNight, reportStep, shapesStep, ghForge, artifactOf, comparisonOf, providerTicketOf, shapeRows, standingOf } from "./report.mjs";
import { checkOf } from "./hive.mjs";
import { HEADERS_HELPER } from "./record.mjs";
import { COMPARISON } from "./smoke.mjs";
import { raised, TESTED_FILE } from "./release.mjs";
import { baseOf, diff, fixtureAt, rulesOf, shapesBeside, render, SCRIPT_KINDS } from "./shape.mjs";
import { endIfRunning, runs } from "./fixtures/kill.mjs";
import { FORGE_LIMIT_MS } from "../ci/scope.mjs";

const here = path.dirname(fileURLToPath(import.meta.url));
const shapes = path.join(here, "fixtures", "shapes");

/** @type {import("./report.mjs").Night} */
const green = {
  release: "2.1.348",
  system: "linux",
  standing: "new",
  ending: { ended: "script", step: null, awaited: null, code: 0 },
  changes: [],
  check: { passed: true, unknown: [] },
  cost: { statusLine: 41_000, hive: 40_500, unpriced: false, elsewhere: 0, requests: 9 },
  like: "2.1.347",
  calls: { ran: 24, failed: [] },
};

/** @type {import("./report.mjs").Run} */
const run = { release: "2.1.348", standing: "new", night: "2030-01-07", link: "https://example.invalid/runs/1", tested: null };

/** A folder of the test's own, gone at its end. */
const scratch = (/** @type {import("node:test").TestContext} */ t, /** @type {string} */ name) => {
  const folder = fs.mkdtempSync(path.join(os.tmpdir(), `canary-${name}-`));
  t.after(() => fs.rmSync(folder, { recursive: true, force: true }));
  return folder;
};

/**
 * A forge that records what it was asked and keeps its tickets in memory. A ticket given without a
 * title has none.
 * @param {{ number: number, body: string, title?: string }[]} [open]
 */
const standIn = (open = []) => {
  /** @type {any[][]} */
  const calls = [];
  const tickets = new Map(open.map((t) => [t.number, { title: "", ...t, open: true }]));
  let next = 100;
  /** @type {import("./report.mjs").Forge} */
  const forge = {
    async open(label) {
      calls.push(["open", label]);
      return [...tickets.values()].filter((t) => t.open).map(({ number, title, body }) => ({ number, title, body }));
    },
    async create(title, body, label) {
      const number = next++;
      calls.push(["create", number, title, body, label]);
      tickets.set(number, { number, title, body, open: true });
      return number;
    },
    async edit(number, title, body) {
      calls.push(["edit", number, body, title]);
      const ticket = tickets.get(number);
      if (ticket) Object.assign(ticket, { title, body });
    },
    async comment(number, body) {
      calls.push(["comment", number, body]);
    },
    async close(number, body) {
      calls.push(["close", number, body]);
      const ticket = tickets.get(number);
      if (ticket) ticket.open = false;
    },
  };
  return { forge, calls, tickets };
};

/** The lines of a file of a fixture as values, and back. */
const parse = (/** @type {string} */ text) => text.split("\n").filter((line) => line.trim() !== "").map((line) => JSON.parse(line));
const lines = (/** @type {unknown[]} */ values) => values.map((value) => `${JSON.stringify(value)}\n`).join("");

/** The night of the invented adapter, altered: a new key, a changed type and a missing event. */
const altered = () => {
  const night = fixtureAt(path.join(shapes, "night"));
  night.files["hooks.jsonl"] = lines(parse(night.files["hooks.jsonl"]).map((line) => (line.point === "PostToolUse" ? { ...line, input: { ...line.input, tool_response: { ...line.input.tool_response, backgroundTaskId: "a0a0" } } } : line)));
  night.files["status-line.jsonl"] = lines(parse(night.files["status-line.jsonl"]).map((line) => ({ ...line, context_window: { used_percentage: "3" } })));
  night.files["telemetry.jsonl"] = lines(
    parse(night.files["telemetry.jsonl"]).map((line) => {
      for (const resource of line.resourceLogs) for (const scope of resource.scopeLogs) scope.logRecords = scope.logRecords.filter((/** @type {any} */ r) => r.attributes[0].value.event_name.stringValue !== "tool_result");
      return line;
    }),
  );
  return night;
};

test("a night has one verdict, the worst that it found", () => {
  assert.equal(verdict(green), "green");
  assert.equal(verdict({ ...green, changes: [{ change: "new kind", surface: "hooks", kind: "Elicitation", place: null, was: null, now: null }] }), "shapes");
  assert.equal(verdict({ ...green, changes: null }), "shapes", "a scrub that made no fixture leaves the shapes unknown");
  const unbased = { ...green, changes: [{ change: /** @type {const} */ ("no base"), surface: "telemetry", kind: null, place: null, was: null, now: null }] };
  assert.equal(verdict(unbased), "shapes", "a surface that no base holds is no green night");
  assert.equal(ticketsOf(new Map([["linux", unbased]]), run).get("raise"), undefined, "and proposes no raise");
  assert.match(ticketsOf(new Map([["linux", unbased]]), run).get("shapes")?.body ?? "", /\| no base \| telemetry \|/, "its ticket names the surface");
  assert.equal(verdict({ ...green, check: { passed: false, unknown: [{ shape: "system/compact", count: 1 }] } }), "hive");
  assert.equal(verdict({ ...green, cost: { ...green.cost, elsewhere: 1 } }), "smoke");
  assert.equal(verdict({ ...green, cost: { ...green.cost, unpriced: true } }), "smoke");
  const uncounted = { ...green, cost: { ...green.cost, requests: 0 } };
  assert.equal(verdict(uncounted), "smoke", "money without a request is the harness's own figure, and no measurement of Hive's");
  assert.match(ticketsOf(new Map([["linux", uncounted]]), run).get("smoke")?.body ?? "", /It counted no request of the session, so what it filed is the harness's own figure\./);
  assert.equal(verdict({ ...green, cost: { ...green.cost, requests: 9 } }), "green");
  assert.equal(verdict({ ...green, ending: { ended: "cap", step: "sub-agent", awaited: "Stop", code: null } }), "cap");
  const capped = (/** @type {number} */ requests) => ticketsOf(new Map([["linux", { ...green, cost: { ...green.cost, requests }, ending: { ended: /** @type {const} */ ("cap"), step: "sub-agent", awaited: "Stop", code: 1 } }]]), run).get("cap")?.body ?? "";
  assert.match(capped(0), /Hive counted no request of the session\./, "the ticket of the cap says that Hive measured nothing");
  assert.doesNotMatch(capped(9), /counted no request/);
  assert.equal(verdict({ ...green, ending: { ended: "still", step: "read", awaited: "Stop", code: null } }), "broken");
  const both = { ...green, changes: [{ change: /** @type {const} */ ("new kind"), surface: "hooks", kind: "Elicitation", place: null, was: null, now: null }], check: { passed: false, unknown: [] } };
  assert.equal(verdict(both), "hive", "the shapes and Hive's check both failed, and Hive's check is the worse");
  assert.equal(verdict({ ...both, cost: { ...green.cost, unpriced: true } }), "smoke");
});

test("each kind of finding has its own marker, so that a night finds its one ticket", () => {
  const markers = Object.values(MARKERS);
  assert.equal(new Set(markers).size, markers.length);
  for (const marker of markers) assert.match(marker, /^<!-- canary: [a-z]+ -->$/);
});

test("an altered fixture opens one ticket with its diff", async () => {
  const night0 = altered();
  const base = baseOf(shapes, [{ version: "0.1.0", by: "fixtures", like: null }, { version: "0.2.0", by: "fixtures", like: null }], ["hooks", "transcripts", "telemetry"], [rulesOf(night0.scrubbed)]);
  const changes = diff(base.shapes, shapesBeside(night0, base.rules), [...base.expected, ...SCRIPT_KINDS]);
  /** @type {import("./report.mjs").Night} */
  const night = { ...green, release: "0.3.0", changes, like: base.like, bases: base.bases };
  assert.equal(verdict(night), "shapes");
  const { forge, calls } = standIn();
  const done = await keepTickets(forge, ticketsOf(new Map([["linux", night]]), { ...run, release: "0.3.0" }), "2030-01-07");
  assert.deepEqual(done, ["shapes: opened #100"]);
  const created = calls.filter((call) => call[0] === "create");
  assert.equal(created.length, 1);
  const [, , title, body, label] = created[0];
  assert.equal(label, LABEL);
  assert.match(title, /shapes of Claude Code 0\.3\.0 differ/);
  assert.ok(body.startsWith(`${MARKERS.shapes}\n`));
  for (const row of [
    "| new key | hooks | `PostToolUse Bash` | `input.tool_response.backgroundTaskId` |  | string |",
    "| changed type | status-line | `status-line` | `context_window.used_percentage` | number | string |",
    "| missing kind | telemetry | `tool_result` |  |  |  |",
  ])
    assert.ok(body.includes(row), row);
  assert.equal(body.split("\n").filter((line) => line.startsWith("| ") && !line.startsWith("| change ")).length, 3, "the table holds the three rows and no other");
  assert.ok(body.includes(render(changes)));
  assert.match(body, /artifact `canary-linux` of the run/);
  assert.match(body, /The base: hooks 0\.2\.0, status-line 0\.2\.0, transcript 0\.2\.0 and telemetry 0\.2\.0\./);
  assert.match(body, /\[the run\]\(https:\/\/example\.invalid\/runs\/1\)/);
  // The other kinds were measured and found clean: they close tickets, and none is open.
  assert.deepEqual(calls.filter((call) => call[0] !== "open" && call[0] !== "create"), []);
});

test("a second night with the same finding updates the ticket and adds a comment, and opens none", async () => {
  const shaped = { ...green, changes: [{ change: /** @type {const} */ ("new kind"), surface: "hooks", kind: "Elicitation", place: null, was: null, now: null }] };
  const { forge, calls, tickets } = standIn([{ number: 7, body: "A ticket of a person that names the canary in its text.\n<!-- canary: shapes -->" }]);
  await keepTickets(forge, ticketsOf(new Map([["linux", shaped]]), run), "2030-01-07");
  const second = ticketsOf(new Map([["linux", { ...shaped, changes: [...shaped.changes, { change: /** @type {const} */ ("new kind"), surface: "hooks", kind: "Setup", place: null, was: null, now: null }] }]]), { ...run, night: "2030-01-08" });
  const done = await keepTickets(forge, second, "2030-01-08");
  assert.deepEqual(done, ["shapes: updated #100"]);
  assert.equal(calls.filter((call) => call[0] === "create").length, 1, "the first night opened the one ticket, and a ticket whose first line is no marker is none of the canary's");
  const edit = calls.find((call) => call[0] === "edit");
  assert.equal(edit?.[1], 100);
  assert.match(edit?.[2], /`Setup`/);
  assert.match(edit?.[2], /The night of 2030-01-08/);
  assert.deepEqual(calls.filter((call) => call[0] === "comment").map((call) => [call[1], call[2]]), [[100, "The night of 2030-01-08 found it again, with other rows. The text above is that night's."]]);
  assert.equal(tickets.get(7)?.open, true);
  // A third night that finds the same rows says so.
  await keepTickets(forge, ticketsOf(new Map([["linux", { ...shaped, changes: [...shaped.changes, { change: /** @type {const} */ ("new kind"), surface: "hooks", kind: "Setup", place: null, was: null, now: null }] }]]), { ...run, night: "2030-01-09" }), "2030-01-09");
  assert.equal(calls.filter((call) => call[0] === "comment").at(-1)?.[2], "The night of 2030-01-09 found it again, as it was.");
});

test("a ticket that a later night updates on another release takes that night's title, and its comment says so", async () => {
  const first = ticketsOf(new Map([["linux", green]]), { ...run, tested: "2.1.347 fixtures\n" });
  const { forge, calls, tickets } = standIn();
  await keepTickets(forge, first, "2030-01-07", { release: "2.1.348", systems: ["linux"] });
  assert.match(tickets.get(100)?.title ?? "", /Claude Code 2\.1\.348 is green/);
  const later = ticketsOf(new Map([["linux", { ...green, release: "2.1.349" }]]), { ...run, release: "2.1.349", night: "2030-01-08", tested: "2.1.347 fixtures\n" });
  await keepTickets(forge, later, "2030-01-08", { release: "2.1.349", systems: ["linux"] });
  const edit = calls.find((call) => call[0] === "edit");
  assert.match(edit?.[3], /Claude Code 2\.1\.349 is green/, "the title names the release of the patch");
  assert.match(tickets.get(100)?.title ?? "", /2\.1\.349/);
  assert.match(edit?.[2], /`2\.1\.349 canary 2\.1\.347`/);
  assert.equal(calls.filter((call) => call[0] === "comment").at(-1)?.[2], "The night of 2030-01-08 found it on another release, so the title and the text above are that night's.");
});

test("a ticket names the systems that found it, and a night closes it only where it ran every one of them", async () => {
  const shaped = { ...green, changes: [{ change: /** @type {const} */ ("new kind"), surface: "hooks", kind: "Elicitation", place: null, was: null, now: null }] };
  const sunday = new Map([["linux", green], ["windows", { ...shaped, system: "windows" }], ["macos", { ...green, system: "macos" }]]);
  const { forge, calls, tickets } = standIn();
  const all = { release: "2.1.348", systems: ["linux", "windows", "macos"] };
  assert.deepEqual(await keepTickets(forge, ticketsOf(sunday, run), "2030-01-06", all), ["shapes: opened #100"]);
  assert.deepEqual(standingOf(tickets.get(100)?.body ?? ""), { release: "2.1.348", systems: ["windows"] });
  // Monday runs Linux alone, which is green: it speaks for no finding of Windows, and while the
  // ticket names the release, it proposes no raise.
  const monday = ticketsOf(new Map([["linux", green]]), { ...run, night: "2030-01-07" });
  assert.ok(monday.get("raise"), "Linux alone is green");
  const done = await keepTickets(forge, monday, "2030-01-07", { release: "2.1.348", systems: ["linux"] });
  assert.deepEqual(done, ["shapes: left #100, which names windows, not run tonight", "raise: held back, since #100 names 2.1.348"]);
  assert.equal(tickets.get(100)?.open, true);
  assert.equal(calls.filter((call) => call[0] === "create").length, 1);
  // A Monday that finds it on Linux keeps Windows on the ticket.
  const found = await keepTickets(forge, ticketsOf(new Map([["linux", shaped]]), { ...run, night: "2030-01-08" }), "2030-01-08", { release: "2.1.348", systems: ["linux"] });
  assert.deepEqual(found, ["shapes: updated #100"]);
  assert.deepEqual(standingOf(tickets.get(100)?.body ?? "")?.systems, ["linux", "windows"]);
  // The next Sunday runs every system, finds nothing, and closes it.
  const clean = await keepTickets(forge, ticketsOf(new Map([["linux", green], ["windows", { ...green, system: "windows" }], ["macos", { ...green, system: "macos" }]]), { ...run, night: "2030-01-13" }), "2030-01-13", all);
  assert.deepEqual(clean, ["shapes: closed #100", "raise: opened #101"]);
});

test("a ticket that a later release finds again on one system names that system alone, and a night of the same release keeps the others", async () => {
  const shaped = { ...green, changes: [{ change: /** @type {const} */ ("new kind"), surface: "hooks", kind: "Elicitation", place: null, was: null, now: null }] };
  const { forge, tickets } = standIn();
  const sunday = new Map([["linux", shaped], ["windows", { ...shaped, system: "windows" }], ["macos", { ...green, system: "macos" }]]);
  await keepTickets(forge, ticketsOf(sunday, run), "2030-01-06", { release: "2.1.348", systems: ["linux", "windows", "macos"] });
  assert.deepEqual(standingOf(tickets.get(100)?.body ?? ""), { release: "2.1.348", systems: ["linux", "windows"] });
  // Monday runs a later release on Linux alone, and finds it again: Windows ran no 2.1.349.
  const later = { ...run, release: "2.1.349", night: "2030-01-07" };
  const monday = await keepTickets(forge, ticketsOf(new Map([["linux", { ...shaped, release: "2.1.349" }]]), later), "2030-01-07", { release: "2.1.349", systems: ["linux"] });
  assert.deepEqual(monday, ["shapes: updated #100"]);
  assert.deepEqual(standingOf(tickets.get(100)?.body ?? ""), { release: "2.1.349", systems: ["linux"] }, "the ticket names the system that found it on its release alone");
  // Tuesday runs the same release on Windows alone, and finds it there too: Linux stays named.
  const tuesday = { ...later, night: "2030-01-08" };
  await keepTickets(forge, ticketsOf(new Map([["windows", { ...shaped, system: "windows", release: "2.1.349" }]]), tuesday), "2030-01-08", { release: "2.1.349", systems: ["windows"] });
  assert.deepEqual(standingOf(tickets.get(100)?.body ?? ""), { release: "2.1.349", systems: ["linux", "windows"] });
});

test("a cost that Hive did not give stays null, and its ticket says that Hive gave no figure", () => {
  const silent = { ...green, cost: { ...green.cost, hive: null } };
  assert.equal(verdict(silent), "smoke", "a night without Hive's figure is no green night");
  const smoke = ticketsOf(new Map([["linux", silent]]), run).get("smoke")?.body ?? "";
  assert.match(smoke, /### linux\n\nHive gave no figure/);
  assert.doesNotMatch(smoke, /Hive filed/);
  const capped = { ...silent, ending: { ended: /** @type {const} */ ("cap"), step: "read", awaited: "Stop", code: null } };
  const cap = ticketsOf(new Map([["linux", capped]]), run).get("cap")?.body ?? "";
  assert.match(cap, /The cost by the status line was 41000 micro-dollars, and Hive gave no figure\./);
  assert.doesNotMatch(cap, /by Hive null|by Hive 0/);
  // A figure of nothing is Hive's figure: it filed nothing.
  assert.match(ticketsOf(new Map([["linux", { ...green, cost: { ...green.cost, hive: 0 } }]]), run).get("smoke")?.body ?? "", /Hive filed 0 micro-dollars under the project `hive`/);
});

test("the title of the smoke says that Hive gave no figure where it gave none, and claims nothing of the project there", async () => {
  const silent = { ...green, cost: { ...green.cost, hive: null } };
  const misfiled = { ...green, system: "windows", cost: { ...green.cost, elsewhere: 2_000 } };
  const titleOf = (/** @type {Map<string, import("./report.mjs").Night>} */ nights) => ticketsOf(nights, run).get("smoke")?.title ?? "";
  assert.equal(titleOf(new Map([["linux", silent]])), "The canary: Hive gave no figure for the cost of a session of Claude Code 2.1.348");
  assert.equal(titleOf(new Map([["windows", misfiled]])), "The canary: Hive did not file the cost of a session of Claude Code 2.1.348 whole and priced under the project hive");
  for (const cost of [{ hive: 0 }, { unpriced: true }]) assert.match(titleOf(new Map([["linux", { ...green, cost: { ...green.cost, ...cost } }]])), /did not file the cost .* whole and priced under the project hive$/, JSON.stringify(cost));
  assert.equal(titleOf(new Map([["linux", silent], ["windows", misfiled]])), "The canary: Hive gave no figure for the cost of a session of Claude Code 2.1.348, or did not file it whole and priced under the project hive");
  // A night of the same release whose title changes with what Hive gave says so, and names no other release.
  const { forge, calls, tickets } = standIn();
  await keepTickets(forge, ticketsOf(new Map([["windows", misfiled]]), run), "2030-01-07", { release: "2.1.348", systems: ["windows"] });
  await keepTickets(forge, ticketsOf(new Map([["windows", { ...silent, system: "windows" }]]), { ...run, night: "2030-01-08" }), "2030-01-08", { release: "2.1.348", systems: ["windows"] });
  assert.equal(tickets.get(100)?.title, "The canary: Hive gave no figure for the cost of a session of Claude Code 2.1.348");
  assert.equal(calls.filter((call) => call[0] === "comment").at(-1)?.[2], "The night of 2030-01-08 found it again, with another title and other rows. The title and the text above are that night's.");
});

test("a night where a command of Hive's at a hook or at the status line failed is a finding of hive, and its ticket lists them", () => {
  const failed = { ...green, calls: { ran: 24, failed: [{ at: "PreToolUse", code: 0, parsed: false, count: 2 }, { at: "status line", code: null, parsed: true, count: 1 }, { at: "Stop", code: 101, parsed: true, count: 1 }, { at: "Stop", code: null, parsed: false, count: 1, loose: /** @type {const} */ (true) }] } };
  assert.equal(verdict(failed), "hive", "though Hive's check of the transcript passed and the cost was filed");
  assert.equal(verdict({ ...green, calls: null }), "hive", "a night that recorded no call measured nothing of them");
  const body = ticketsOf(new Map([["linux", failed]]), run).get("hive")?.body ?? "";
  assert.match(body, /Hive's check of the transcript passed\./);
  assert.match(body, /Of the 24 calls of Hive's commands that the recorder noted, each at a hook or at the status line, and of its helper of the headers only where it was let go, these failed:\n\n- `PreToolUse`: ended with 0, and answered with no JSON: 2\n- status line: did not start, or was ended: 1\n- `Stop`: ended with 101: 1\n- `Stop`: did not end even when the recorder ended it by force, and was let go: 1/);
  assert.ok(!body.includes("did not run its script"), "a session that ran its script says nothing of a cut");
});

test("a command of Hive's that the recorder let go is named in every night that has one, whatever else made the night red", () => {
  const loose = { at: HEADERS_HELPER, code: null, parsed: false, count: 1, loose: /** @type {const} */ (true) };
  const capped = { ...green, ending: { ended: /** @type {const} */ ("cap"), step: "read", awaited: "PostToolUse", code: 1 }, calls: { ran: 9, failed: [loose] } };
  assert.equal(verdict(capped), "cap", "the cap is the worse finding of the night");
  const tickets = ticketsOf(new Map([["linux", capped]]), run);
  assert.match(tickets.get("cap")?.body ?? "", /### linux\n\nThe session ended by `cap`/, "the night keeps the ticket of the cap");
  const body = tickets.get("hive")?.body ?? "";
  assert.match(body, /^<!-- canary: hive -->\n<!-- canary: on 2\.1\.348 by linux -->\n/, "the night opens or updates the ticket of hive too");
  assert.match(body, /### linux\n\nThe session ended by `cap` at the step `read`, waiting for the point `PostToolUse` of the hooks, with the code 1\. The session did not run its script, and the recorder let a command of Hive's go, which may have run on after it\.\n\n/);
  assert.match(body, /these failed:\n\n- the helper of the headers of telemetry: did not end even when the recorder ended it by force, and was let go: 1\n/);
  // A night broken at a bound names it as well; one with no command let go measures nothing of Hive's.
  const bound = { ...capped, ending: { ended: /** @type {const} */ ("bound"), step: "read", awaited: "Stop", code: 1 }, calls: { ran: 9, failed: [{ ...loose, at: "Stop" }] } };
  assert.equal(verdict(bound), "broken");
  assert.match(ticketsOf(new Map([["linux", bound]]), run).get("hive")?.body ?? "", /- `Stop`: did not end even when the recorder ended it by force, and was let go: 1\n/);
  const failedOnly = { ...capped, calls: { ran: 9, failed: [{ at: "Stop", code: 1, parsed: true, count: 1 }] } };
  assert.equal(ticketsOf(new Map([["linux", failedOnly]]), run).has("hive"), false, "a capped night without a command let go leaves the ticket of hive as it is");
  assert.equal(ticketsOf(new Map([["linux", { ...capped, calls: null }]]), run).has("hive"), false);
});

test("what Hive's check prints reaches a ticket only as a shape of the one form that the canary writes, and any other is counted as a shape of another form", () => {
  const printed = "unknown  x` @someone [a link](https://example.invalid/x) `y 2.1.348 3\nunknown  system/a_new_note  2.1.348  4\nunknown  /home/dev/alder/notes.txt  2.1.348  2\nno line  1\n";
  const check = checkOf(printed, 1);
  assert.deepEqual(check.unknown, [{ shape: "a shape of another form", count: 5 }, { shape: "system/a_new_note", count: 4 }, { shape: "no line", count: 1 }]);
  const body = ticketsOf(new Map([["linux", { ...green, check }]]), run).get("hive")?.body ?? "";
  assert.match(body, /- a shape of another form: 5\n- `system\/a_new_note`: 4\n- no line: 1/);
  for (const text of ["@someone", "[a link](", "example.invalid/x", "/home/dev"]) assert.ok(!body.includes(text), text);
  // The report holds the form again, whatever a night's file says.
  assert.equal(shapeRows([{ shape: "x` @someone [a link](https://example.invalid/x) `y", count: 3 }, { shape: "a shape of another form", count: 2 }]), "- a shape of another form: 5");
});

test("a green night closes the open tickets of its kinds with a comment", async () => {
  const open = [
    { number: 7, body: `${MARKERS.shapes}\nThe shapes.` },
    { number: 8, body: `${MARKERS.hive}\nHive.` },
    { number: 9, body: `${MARKERS.provider}\nThe provider, which the job provider keeps.` },
    { number: 10, body: `${MARKERS.broken}\nBroken.` },
  ];
  const { forge, calls, tickets } = standIn(open);
  const done = await keepTickets(forge, ticketsOf(new Map([["linux", { ...green, standing: "tested" }], ["windows", { ...green, system: "windows", standing: "tested" }]]), { ...run, standing: "tested" }), "2030-01-07");
  assert.deepEqual(done, ["broken: closed #10", "hive: closed #8", "shapes: closed #7"]);
  for (const number of [7, 8, 10]) assert.equal(tickets.get(number)?.open, false);
  assert.equal(tickets.get(9)?.open, true, "a kind that the night does not measure stays as it is");
  assert.deepEqual(calls.filter((call) => call[0] === "close").map((call) => call[2]), Array(3).fill("The night of 2030-01-07 found no finding of this kind, and closes the ticket."));
  // A session that broke measured nothing of what it recorded: the tickets of the shapes and of
  // Hive stay open, and the night opens the one of a broken session.
  const again = standIn(open);
  const broke = await keepTickets(again.forge, ticketsOf(new Map([["linux", { ...green, ending: { ended: "still", step: "read", awaited: "Stop", code: null } }], ["windows", null]]), run), "2030-01-07");
  assert.deepEqual(broke, ["broken: updated #10"]);
  const body = again.calls.find((call) => call[0] === "edit")?.[2];
  assert.match(body, /### linux\n\nThe session ended by `still` at the step `read`, waiting for the point `Stop` of the hooks\./);
  assert.match(body, /### windows\n\nThe session left no night/);
});

test("a green night on a new release proposes the raise as a patch that git applies to the tested file of the main branch", async (t) => {
  const apply = (/** @type {string} */ before, /** @type {string} */ version, /** @type {string} */ like) => {
    const root = scratch(t, "raise");
    const git = (/** @type {string[]} */ ...args) => spawnSync("git", ["-c", "core.autocrlf=false", ...args], { cwd: root, encoding: "utf8", timeout: 60_000, killSignal: "SIGKILL" });
    assert.equal(git("init", "-q").status, 0);
    const file = path.join(root, ...TESTED_FILE.split("/"));
    fs.mkdirSync(path.dirname(file), { recursive: true });
    fs.writeFileSync(file, before);
    fs.writeFileSync(path.join(root, "tested.patch"), raisePatch(before, version, like));
    const applied = git("apply", "tested.patch");
    assert.equal(applied.status, 0, applied.stderr);
    assert.equal(fs.readFileSync(file, "utf8"), raised(before, version, like));
  };
  apply("# The releases of Claude Code that the adapter was tested against.\n2.1.332 fixtures\n2.1.346 fixtures\n2.1.347 fixtures\n", "2.1.348", "2.1.347");
  apply("2.1.346 fixtures\n2.1.347 fixtures", "2.1.348", "2.1.347");
  apply("2.1.347 fixtures\n", "2.1.348", "2.1.347");
  apply("2.1.346 fixtures\r\n2.1.347 fixtures\r\n2.1.348 canary 2.1.347\r\n", "2.1.349", "2.1.347");
  assert.equal(raisePatch("2.1.347 fixtures\n", "2.1.348", "2.1.347"), `diff --git a/${TESTED_FILE} b/${TESTED_FILE}\n--- a/${TESTED_FILE}\n+++ b/${TESTED_FILE}\n@@ -1,1 +1,2 @@\n 2.1.347 fixtures\n+2.1.348 canary 2.1.347\n`);

  // The report writes the patch where canary.yml keeps it, and the ticket raise names it.
  const checkout = scratch(t, "checkout");
  fs.mkdirSync(path.join(checkout, path.dirname(TESTED_FILE)), { recursive: true });
  fs.writeFileSync(path.join(checkout, TESTED_FILE), "2.1.346 fixtures\n2.1.347 fixtures\n");
  const folder = scratch(t, "night");
  fs.mkdirSync(path.join(folder, artifactOf("linux")));
  fs.writeFileSync(path.join(folder, artifactOf("linux"), "night.json"), JSON.stringify(green));
  const env = { MATRIX: JSON.stringify([{ system: "linux", runner: "ubuntu-24.04" }]), RELEASE: "2.1.348", STANDING: "new", GITHUB_SERVER_URL: "https://example.invalid", GITHUB_REPOSITORY: "owner/name", GITHUB_RUN_ID: "1" };
  const { forge, calls } = standIn([{ number: 5, body: `${MARKERS.shapes}\nThe shapes.` }]);
  /** @type {string[]} */
  const printed = [];
  assert.equal(await reportStep(folder, env, { root: checkout, night: "2030-01-07", forge, print: (line) => printed.push(line) }), 0);
  const patch = fs.readFileSync(path.join(folder, RAISE.folder, RAISE.file), "utf8");
  assert.equal(patch, raisePatch("2.1.346 fixtures\n2.1.347 fixtures\n", "2.1.348", "2.1.347"));
  const created = calls.filter((call) => call[0] === "create");
  assert.equal(created.length, 1);
  assert.ok(created[0][3].startsWith(`${MARKERS.raise}\n`));
  assert.match(created[0][3], /`tested\.patch`, which adds the line `2\.1\.348 canary 2\.1\.347` to `crates\/hive-claude\/src\/versions\/tested\.txt`/);
  assert.match(created[0][3], /\[the run\]\(https:\/\/example\.invalid\/owner\/name\/actions\/runs\/1\)/);
  assert.deepEqual(printed, ["linux: green", "the raise: raise/tested.patch adds 2.1.348 canary 2.1.347", "shapes: closed #5", "raise: opened #100"]);
  // Once the tested file names the release, a green night closes the ticket raise and proposes
  // nothing.
  const later = scratch(t, "later");
  fs.cpSync(path.join(folder, artifactOf("linux")), path.join(later, artifactOf("linux")), { recursive: true });
  const after = standIn([{ number: 100, body: created[0][3] }]);
  await reportStep(later, { ...env, STANDING: "tested" }, { root: checkout, night: "2030-01-08", forge: after.forge, print: () => {} });
  assert.deepEqual(after.calls.filter((call) => call[0] === "close").map((call) => call[1]), [100]);
  assert.ok(!fs.existsSync(path.join(later, RAISE.folder)));
});

test("a still screen's ticket names the point that the session waited for, and where to look", () => {
  const still = { ...green, ending: { ended: /** @type {const} */ ("still"), step: "read", awaited: "Stop", code: 1 } };
  const body = ticketsOf(new Map([["linux", still]]), run).get("broken")?.body ?? "";
  assert.match(body, /ended by `still` at the step `read`, waiting for the point `Stop` of the hooks, with the code 1\./);
  assert.match(body, /a question that the canary does not know, or a point of the hooks that never came/);
  assert.match(body, /the hook of that point did not run or did not record, so the hooks are where to look/);
});

test("the ticket of a session that broke names its screen by its kind and by the program's own words", () => {
  const broken = (/** @type {import("./session.mjs").Seen | undefined} */ screen) => ticketsOf(new Map([["linux", { ...green, ending: { ended: /** @type {const} */ ("bound"), step: "start", awaited: "SessionStart", code: 1, screen } }]]), run).get("broken")?.body ?? "";
  const unknown = broken({ kind: "list", name: null, words: ["A question of the program", "Go `on`", "Stop"] });
  assert.match(unknown, /The screen showed a list of answers with a pointer at one; `SCREENS` of `session\.mjs` does not know it\./);
  assert.ok(unknown.includes("\n\n```text\nA question of the program\nGo 'on'\nStop\n```\n"), "its words, in a block that they cannot end");
  assert.match(broken({ kind: "list", name: "trust", words: [] }), /it is the known screen `trust`, which did not take the answer, did not show it, or showed a row that the canary does not know\. .*, and there is none\./);
  assert.match(broken({ kind: "field", name: null, words: ["Invalid API key now"] }), /The screen showed the field in which a prompt is typed; the harness had asked its questions, and waited or answered there\./);
  assert.match(broken(undefined), /The screen showed nothing\./);
  const keyed = ticketsOf(new Map([["linux", { ...green, ending: { ended: /** @type {const} */ ("key"), step: "end", awaited: null, code: 0 } }]]), run).get("broken")?.body ?? "";
  assert.match(keyed, /The session ended by `key` at the step `end`/);
  assert.doesNotMatch(keyed, /The screen/, "nobody looked at the screen of a session in which the key was found");
  assert.equal(unknown.split("\n", 1)[0], MARKERS.broken, "the marker of the one ticket of its kind, which each night updates");
});

test("a request that the provider refused has a ticket of its own, with the kind and what to do, and is no session that did not run its script", async () => {
  const refused = (/** @type {string | null} */ refusal) => ({ ...green, ending: { ended: /** @type {const} */ ("refused"), step: "read", awaited: "Stop", code: 1, refusal } });
  assert.equal(verdict(refused("billing_error")), "refused");
  const ticket = ticketsOf(new Map([["linux", refused("billing_error")]]), run).get("refused");
  assert.equal(ticket?.title, "The canary: a request of a session of Claude Code 2.1.348 was refused or failed");
  assert.match(ticket?.body ?? "", /^<!-- canary: refused -->\n<!-- canary: on 2\.1\.348 by linux -->\n[^]*### linux\n\nThe provider refused the request: billing_error\. The account of the canary's key has no credit left: add credit to it\. The session ended there, at the step `read`, so the rest of its script was not run, and the night says nothing of the harness or of Hive\.\n/);
  assert.match(ticketsOf(new Map([["linux", refused(null)]]), run).get("refused")?.body ?? "", /The request failed: a kind that the canary does not know\. The session/);
  // It says nothing of the other kinds, so their tickets stay as they are, that of a broken session and that of the cap with them.
  const open = [{ number: 4, body: `${MARKERS.cap}\nThe cap.` }, { number: 5, body: `${MARKERS.broken}\nBroken.` }, { number: 6, body: `${MARKERS.refused}\nRefused.` }, { number: 7, body: `${MARKERS.shapes}\nThe shapes.` }];
  const night = standIn(open);
  assert.deepEqual(await keepTickets(night.forge, ticketsOf(new Map([["linux", refused("rate_limit")]]), run), "2030-01-07"), ["refused: updated #6"]);
  // A session that ran closes them, and one that broke before a request was answered does not.
  const ran = standIn(open);
  const closed = await keepTickets(ran.forge, ticketsOf(new Map([["linux", { ...green, standing: "tested" }]]), { ...run, standing: "tested" }), "2030-01-07");
  for (const one of ["refused: closed #6", "cap: closed #4"]) assert.ok(closed.includes(one), one);
  const broke = standIn(open);
  assert.deepEqual(await keepTickets(broke.forge, ticketsOf(new Map([["linux", { ...green, ending: { ended: "still", step: "read", awaited: "Stop", code: 1 } }]]), run), "2030-01-07"), ["broken: updated #5"]);
});

test("a night with one broken or refused system beside green ones leaves the tickets of the other findings open", async () => {
  const kinds = /** @type {const} */ (["broken", "refused", "cap", "hive", "shapes"]);
  const open = kinds.map((kind, index) => ({ number: index + 1, body: `${MARKERS[kind]}\nThe ticket.` }));
  const ended = (/** @type {Partial<import("./session.mjs").Ending>} */ how) => ({ ...green, system: "windows", ending: { ended: /** @type {const} */ ("still"), step: "read", awaited: "Stop", code: 1, ...how } });
  for (const [kind, night] of /** @type {const} */ ([["broken", ended({})], ["broken", null], ["refused", ended({ ended: "refused", refusal: "rate_limit" })]])) {
    for (const order of [["linux", "windows", "macos"], ["windows", "linux", "macos"]]) {
      const { forge, tickets } = standIn(open);
      const sessions = new Map(order.map((system) => [system, system === "windows" ? night : { ...green, system }]));
      const done = await keepTickets(forge, ticketsOf(sessions, run), "2030-01-06", { release: "2.1.348", systems: order });
      assert.deepEqual(done, [`${kind}: updated #${kinds.indexOf(kind) + 1}`], `${kind}, ${order}`);
      assert.deepEqual([...tickets.values()].filter((ticket) => !ticket.open), [], "no ticket is closed");
    }
  }
});

test("a re-run of a night measures nothing: it keeps no ticket, proposes no raise, and says so", async (t) => {
  const rerun = { ...green, ending: { ended: /** @type {const} */ ("re-run"), step: null, awaited: null, code: null }, changes: null, check: { passed: false, unknown: [] }, cost: { statusLine: null, hive: 0, unpriced: false, elsewhere: 0 } };
  assert.equal(verdict(rerun), "re-run");
  assert.deepEqual([...ticketsOf(new Map([["linux", rerun]]), run)], [], "no kind is found, and none is closed");
  const checkout = scratch(t, "checkout");
  fs.mkdirSync(path.join(checkout, path.dirname(TESTED_FILE)), { recursive: true });
  fs.writeFileSync(path.join(checkout, TESTED_FILE), "2.1.347 fixtures\n");
  const folder = scratch(t, "night");
  fs.mkdirSync(path.join(folder, artifactOf("linux")));
  fs.writeFileSync(path.join(folder, artifactOf("linux"), "night.json"), JSON.stringify(rerun));
  const env = { MATRIX: JSON.stringify([{ system: "linux", runner: "ubuntu-24.04" }]), RELEASE: "2.1.348", STANDING: "new", GITHUB_SERVER_URL: "https://example.invalid", GITHUB_REPOSITORY: "owner/name", GITHUB_RUN_ID: "1" };
  const { forge, calls } = standIn([{ number: 5, body: `${MARKERS.broken}\nBroken.` }, { number: 6, body: `${MARKERS.shapes}\nThe shapes.` }]);
  /** @type {string[]} */
  const printed = [];
  assert.equal(await reportStep(folder, env, { root: checkout, night: "2030-01-07", forge, print: (line) => printed.push(line) }), 0);
  assert.deepEqual(printed, ["linux: re-run, no session"]);
  assert.deepEqual(calls.filter((call) => call[0] !== "open"), [], "the tickets stay as they are");
  assert.equal(fs.existsSync(path.join(folder, RAISE.folder)), false);
});

test("the report reads only the folder out of each session, and a file of another name there is refused", (t) => {
  const folder = scratch(t, "out");
  const out = path.join(folder, artifactOf("linux"));
  fs.mkdirSync(path.join(out, "fixture"), { recursive: true });
  fs.writeFileSync(path.join(out, "night.json"), JSON.stringify(green));
  for (const name of ["session.json", "scrub.json", "cost.json"]) fs.writeFileSync(path.join(out, name), "{}");
  fs.writeFileSync(path.join(out, "diff.md"), "");
  fs.mkdirSync(path.join(folder, "canary-provider"));
  fs.writeFileSync(path.join(folder, "canary-provider", COMPARISON), "{}");
  const nights = readNight(folder, ["linux", "windows"]);
  assert.deepEqual([...nights.keys()], ["linux", "windows"]);
  assert.deepEqual(nights.get("linux"), green);
  assert.equal(nights.get("windows"), null, "a session without an artifact left no night");
  assert.deepEqual(OUT, ["session.json", "night.json", "diff.md", "cost.json", "scrub.json", "fixture", "hive-commands.txt", "hive-daemon.txt"]);
  for (const name of ["recording", "hooks.jsonl", "bench.json", "profile", "transcripts"]) {
    fs.writeFileSync(path.join(out, name), "");
    assert.throws(() => readNight(folder, ["linux"]), new RegExp(`holds "${name.replace(".", "\\.")}": the report reads only out/`), name);
    fs.rmSync(path.join(out, name));
  }
  fs.writeFileSync(path.join(folder, "canary-provider", "runs"), "");
  assert.throws(() => readNight(folder, ["linux"]), /canary-provider holds "runs", and the job provider keeps comparison\.json alone/);
  fs.rmSync(path.join(folder, "canary-provider", "runs"));
  fs.mkdirSync(path.join(folder, "bench"));
  assert.throws(() => readNight(folder, ["linux"]), /"bench", which is no artifact of a session/);
  fs.rmSync(path.join(folder, "bench"), { recursive: true });
  fs.writeFileSync(path.join(out, "night.json"), JSON.stringify({ ...green, system: "macos" }));
  assert.throws(() => readNight(folder, ["linux"]), /holds the night of "macos"/);
});

test("the step of the shapes leaves the night in out/ beside what the session and the scrub left there, and nothing of the recording", (t) => {
  // A checkout whose adapter is the invented one of fixtures/shapes, in the adapter's folders.
  const checkout = scratch(t, "checkout");
  for (const [from, to] of [["hooks", "hooks"], ["transcripts", "transcripts"], ["telemetry", "telemetry"]]) fs.cpSync(path.join(shapes, from), path.join(checkout, "crates", "hive-claude", "fixtures", to), { recursive: true });
  fs.mkdirSync(path.join(checkout, path.dirname(TESTED_FILE)), { recursive: true });
  fs.writeFileSync(path.join(checkout, TESTED_FILE), "0.1.0 fixtures\n0.2.0 fixtures\n");
  const root = scratch(t, "bench");
  const bench = /** @type {import("./bench.mjs").Bench} */ (Object.fromEntries(["workspace", "profile", "home", "hive", "harness", "recording", "out", "fixture"].map((name) => [name, path.join(root, name)])));
  bench.root = root;
  fs.mkdirSync(bench.recording);
  fs.writeFileSync(path.join(bench.recording, "hooks.jsonl"), "what the harness wrote, values and all\n");
  // What the steps of the session and of the scrub leave in out/, as lane A writes it.
  fs.mkdirSync(bench.out);
  const session = { release: "0.3.0", system: "linux", day: "2030-01-07", ending: green.ending, statusLine: 41_000, check: green.check, cost: { money: 40_500, unpriced: false, elsewhere: 0, requests: 9 }, calls: green.calls };
  const totals = { money: 40_500, input: 1_000, output: 200, cacheRead: 30_000, cacheWrite: 5_000 };
  fs.writeFileSync(path.join(bench.out, "session.json"), JSON.stringify(session));
  fs.writeFileSync(path.join(bench.out, "cost.json"), JSON.stringify(totals));
  fs.writeFileSync(path.join(bench.out, "scrub.json"), JSON.stringify({ passed: true }));
  fs.cpSync(path.join(shapes, "night"), path.join(bench.out, "fixture"), { recursive: true });
  /** @type {string[]} */
  const printed = [];
  const step = { bench, installed: { release: "0.3.0", system: "linux" }, standing: "new", root: checkout, print: (/** @type {string} */ line) => printed.push(line) };
  assert.equal(shapesStep(step), 0);
  assert.deepEqual(printed, ["linux: green, 0 changes of shape"]);
  assert.deepEqual(fs.readdirSync(bench.out).sort(), ["cost.json", "diff.md", "fixture", "night.json", "scrub.json", "session.json"]);
  assert.ok(fs.readdirSync(bench.out).every((name) => OUT.includes(name)));
  // The report reads what the steps left, as the artifact of the session.
  const night = scratch(t, "night");
  fs.cpSync(bench.out, path.join(night, artifactOf("linux")), { recursive: true });
  const read = readNight(night, ["linux"]).get("linux");
  assert.deepEqual(read, { release: "0.3.0", system: "linux", standing: "new", ending: green.ending, changes: [], scrub: null, check: green.check, cost: green.cost, calls: green.calls, like: "0.2.0", bases: { hooks: "0.2.0", "status-line": "0.2.0", transcript: "0.2.0", telemetry: "0.2.0" } });
  // A scrub that failed leaves no fixture, and the night's changes are unknown, with why.
  fs.rmSync(path.join(bench.out, "fixture"), { recursive: true });
  fs.rmSync(path.join(bench.out, "diff.md"));
  fs.writeFileSync(path.join(bench.out, "scrub.json"), JSON.stringify({ passed: false, why: "the adapter's test ended with 101" }));
  shapesStep(step);
  const failed = JSON.parse(fs.readFileSync(path.join(bench.out, "night.json"), "utf8"));
  assert.deepEqual([failed.changes, failed.scrub, verdict(failed)], [null, "the adapter's test ended with 101", "shapes"]);
  assert.ok(!fs.existsSync(path.join(bench.out, "diff.md")));
  // A session whose Hive did not answer: its check did not pass, and its cost stays null, which is
  // the smoke's finding, whether session.json leaves it out or names it null.
  for (const none of [undefined, null]) {
    fs.writeFileSync(path.join(bench.out, "session.json"), JSON.stringify({ ...session, check: none, cost: none }));
    shapesStep(step);
    const unanswered = JSON.parse(fs.readFileSync(path.join(bench.out, "night.json"), "utf8"));
    assert.deepEqual([unanswered.check, unanswered.cost, verdict(unanswered)], [{ passed: false, unknown: [] }, { statusLine: 41_000, hive: null, unpriced: false, elsewhere: 0, requests: null }, "smoke"]);
  }
  // Without session.json, there is no night.
  fs.rmSync(path.join(bench.out, "session.json"));
  assert.throws(() => shapesStep(step), /no out\/session\.json/);
});

test("the comparison with the provider keeps the ticket provider: a newest day that does not agree opens it, one that agrees closes it, and a skip leaves it", async (t) => {
  /** @type {import("./smoke.mjs").Comparison} */
  const off = { day: "2030-01-08", agrees: false, rows: [{ total: "money", hive: 40_500, provider: 49_986, agrees: false }, { total: "input", hive: 1_377, provider: 1_377, agrees: true }] };
  const on = { ...off, day: "2030-01-07", agrees: true, rows: [{ total: "money", hive: 39_274, provider: 39_274, agrees: true }] };
  /** @type {import("./smoke.mjs").Smoke} */
  const smoke = { skipped: null, failed: false, days: [on, off], uncovered: ["2030-01-09"], last: "2030-01-08", streak: 0 };
  const found = providerTicketOf(smoke, run);
  assert.ok(found);
  assert.equal(found.title, "The canary: Hive's totals of its sessions differ from the provider's report");
  assert.ok(found.body.startsWith(`${MARKERS.provider}\n`));
  assert.match(found.body, /The newest day compared, 2030-01-08, does not agree within two in a hundred/);
  assert.match(found.body, /\| 2030-01-08 \| money \| 40500 \| 49986 \|/);
  assert.doesNotMatch(found.body, /\| input \|/, "a total that agrees is no line of the table");
  assert.match(found.body, /does not cover 2030-01-09 yet/);
  assert.match(found.body, /Nights in a row that agree: 0 of 7/);
  assert.equal(providerTicketOf({ ...smoke, days: [off, { ...on, day: "2030-01-09" }], streak: 1 }, run), null, "a newest day that agrees closes the ticket");
  assert.equal(providerTicketOf({ ...smoke, skipped: "no variable" }, run), undefined);
  assert.equal(providerTicketOf({ ...smoke, days: [] }, run), undefined, "a night that compared no day says nothing of the ticket");
  assert.equal(providerTicketOf(null, run), undefined);
  assert.match(providerTicketOf({ ...smoke, failed: true, days: [] }, run)?.body ?? "", /The job `provider` failed before it compared a day/);
  // The report keeps the ticket from the artifact of the comparison, beside those of the sessions.
  const folder = scratch(t, "provider");
  fs.mkdirSync(path.join(folder, artifactOf("linux")));
  fs.writeFileSync(path.join(folder, artifactOf("linux"), "night.json"), JSON.stringify({ ...green, release: "2.1.348" }));
  fs.mkdirSync(path.join(folder, "canary-provider"));
  fs.writeFileSync(path.join(folder, "canary-provider", COMPARISON), JSON.stringify(smoke));
  assert.deepEqual(comparisonOf(folder), smoke);
  const env = { RELEASE: "2.1.348", STANDING: "tested", MATRIX: JSON.stringify([{ system: "linux" }]), GITHUB_REPOSITORY: "owner/name" };
  const first = standIn();
  await reportStep(folder, env, { root: scratch(t, "root"), night: "2030-01-10", forge: first.forge, print: () => {} });
  const opened = first.calls.filter((call) => call[0] === "create");
  assert.deepEqual(opened.map((call) => call[2]), ["The canary: Hive's totals of its sessions differ from the provider's report"]);
  // A night whose comparison skipped leaves the ticket open, and the sessions' kinds close nothing that is not open.
  fs.writeFileSync(path.join(folder, "canary-provider", COMPARISON), JSON.stringify({ ...smoke, skipped: "no variable", days: [] }));
  const second = standIn([{ number: 100, body: opened[0][3] }]);
  await reportStep(folder, env, { root: scratch(t, "root"), night: "2030-01-11", forge: second.forge, print: () => {} });
  assert.deepEqual(second.calls.filter((call) => call[0] !== "open"), []);
  // A night whose newest day agrees closes it.
  fs.writeFileSync(path.join(folder, "canary-provider", COMPARISON), JSON.stringify({ ...smoke, days: [off, { ...on, day: "2030-01-09" }], streak: 1 }));
  const third = standIn([{ number: 100, body: opened[0][3] }]);
  await reportStep(folder, env, { root: scratch(t, "root"), night: "2030-01-12", forge: third.forge, print: () => {} });
  assert.deepEqual(third.calls.filter((call) => call[0] === "close").map((call) => call[1]), [100]);
});
test("every call of gh names the repository, carries the timeout of the scripts of CI, and takes a text on its input", async () => {
  /** @type {[string[], string | undefined][]} */
  const asked = [];
  const gh = (/** @type {string[]} */ args, /** @type {string | undefined} */ input) => {
    asked.push([args, input]);
    if (args[0] === "issue" && args[1] === "list") return JSON.stringify([{ number: 3, title: "A title", body: `${MARKERS.cap}\nx` }]);
    if (args[0] === "issue" && args[1] === "create") return "https://example.invalid/owner/name/issues/12\n";
    return "";
  };
  const forge = ghForge("owner/name", gh);
  assert.deepEqual(await forge.open(LABEL), [{ number: 3, title: "A title", body: `${MARKERS.cap}\nx` }]);
  assert.ok(asked[0][0].join(" ").includes("--json number,title,body"));
  assert.equal(await forge.create("A title", "A body", LABEL), 12);
  await forge.edit(12, "Another title", "Another body");
  assert.ok(asked.some(([args, input]) => args.join(" ") === "issue edit 12 --repo owner/name --title Another title --body-file -" && input === "Another body"), "an update edits the title too");
  await forge.comment(12, "A comment");
  await forge.close(3, "Closed");
  for (const [args] of asked) assert.deepEqual(args.slice(args.indexOf("--repo"), args.indexOf("--repo") + 2), ["--repo", "owner/name"], args.join(" "));
  assert.ok(asked.some(([args]) => args.join(" ") === `label create ${LABEL} --repo owner/name --description A finding of the harness canary (block B24) --color c5def5 --force`), "the job creates the label where it is missing");
  for (const [args, input] of asked) if (args.includes("--body-file")) assert.ok(input !== undefined && !args.includes(input), args.join(" "));
  assert.throws(() => ghForge("no repository"), /owner/);
  assert.equal(FORGE_LIMIT_MS, 60_000);
  const source = fs.readFileSync(path.join(here, "report.mjs"), "utf8");
  assert.match(source, /\(\{ program = "gh", before = \[\], limit = FORGE_LIMIT_MS \} = \{\}\) =>/, "gh, with the bound of the scripts of CI, where a test gives no other");
  assert.match(source, /execFileSync\(program, \[\.\.\.before, \.\.\.args\], \{[^{}]*\btimeout: limit\b[^{}]*\bkillSignal: "SIGKILL"[^{}]*\}\)/);
  assert.match(source, /export function ghForge\(repository, gh = ghRunner\(\)\)/);
  assert.equal((source.match(/execFileSync\(/g) ?? []).length, 1, "gh runs in one place");
});

test("a gh that ignores SIGTERM is ended by SIGKILL at its bound, and the forge fails there and holds up nothing", (t) => {
  const temporary = scratch(t, "gh");
  const pidFile = path.join(temporary, "gh.pid");
  // A stand-in of gh that ignores SIGTERM and never ends, once it has written its own process, by its id and its start.
  const gh = path.join(temporary, "gh.mjs");
  fs.writeFileSync(gh, ['import fs from "node:fs";', `import { startOf } from ${JSON.stringify(pathToFileURL(path.join(here, "fixtures", "stand-in", "start.mjs")).href)};`, 'process.on("SIGTERM", () => {});', "fs.writeFileSync(`${process.env.STAND_IN_GH_PID}.new`, JSON.stringify({ id: process.pid, start: startOf(process.pid) }));", "fs.renameSync(`${process.env.STAND_IN_GH_PID}.new`, process.env.STAND_IN_GH_PID);", "setInterval(() => {}, 1_000);", ""].join("\n"));
  // gh runs under a process of its own, so that a bound that does not hold fails the test at the
  // test's own bound, and holds up no runner of the tests.
  const driver = path.join(temporary, "driver.mjs");
  fs.writeFileSync(driver, [`import { ghForge, ghRunner } from ${JSON.stringify(pathToFileURL(path.join(here, "report.mjs")).href)};`, 'const forge = ghForge("an-owner/a-name", ghRunner({ program: process.execPath, before: [process.argv[2]], limit: Number(process.argv[3]) }));', "try {", `  await forge.open(${JSON.stringify(LABEL)});`, '  process.stdout.write("it answered within its bound\\n");', "} catch (error) {", "  process.stdout.write(`${error.code}\\n`);", "}", ""].join("\n"));
  // A bound that passes before a loaded machine has started the stand-in, and the stand-in its
  // handler of SIGTERM, tells nothing: the test goes again with a longer one.
  /** @type {ReturnType<typeof spawnSync> | undefined} */
  let ran;
  /** @type {import("./fixtures/kill.mjs").One | undefined} */
  let one;
  for (const limit of [5_000, 20_000, 60_000]) {
    fs.rmSync(pidFile, { force: true });
    ran = spawnSync(process.execPath, [driver, gh, String(limit)], { env: { ...process.env, STAND_IN_GH_PID: pidFile }, encoding: "utf8", timeout: limit + 60_000, killSignal: "SIGKILL", windowsHide: true });
    one = fs.existsSync(pidFile) ? JSON.parse(fs.readFileSync(pidFile, "utf8")) : undefined;
    if (one !== undefined || ran.error !== undefined) break;
  }
  ran = /** @type {ReturnType<typeof spawnSync>} */ (ran);
  try {
    assert.equal(ran.error, undefined, "gh was ended at its bound, so the report went on");
    assert.ok(one !== undefined, "the stand-in of gh had started, and ignored SIGTERM");
    assert.equal(ran.stdout, "ETIMEDOUT\n", "and the forge failed on gh's bound");
    assert.equal(runs(one), false, "nothing of it runs on");
    one = undefined;
  } finally {
    if (one !== undefined) endIfRunning(one);
  }
});
