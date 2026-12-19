// Tests of the shapes and their diff. Run: node --test tools/canary/*.test.mjs
// No network and no model: the fixtures are invented, and scrubbed as the kit scrubs.
import { test } from "node:test";
import assert from "node:assert/strict";
import fs from "node:fs";
import os from "node:os";
import path from "node:path";
import { fileURLToPath } from "node:url";
import { typeOf, stepsOf, named, namingOf, rulesOf, render, shapesOf, shapesBeside, together, diff, fixtureAt, basesOf, baseOf, compareNight, FOLDERS, CANARY_RUN, SCRIPT_KINDS } from "./shape.mjs";
import { TESTED_FILE, testedOf } from "./release.mjs";

const here = path.dirname(fileURLToPath(import.meta.url));
const checkout = path.join(here, "..", "..");

// The invented adapter of fixtures/shapes: its folders stand for those of the adapter, B12's
// hooks and B13's transcripts and telemetry, and `night` is a fixture of a night that changed
// nothing. Release 0.1.0 recorded a transcript only, and 0.2.0 every surface, with a run of the
// canary that holds all four and a run of B12's that holds the hooks and the status line, recorded
// on a subscription, whose status line holds its limits.
const shapes = path.join(here, "fixtures", "shapes");
const folders = ["hooks", "transcripts", "telemetry"];
const fixtures = (/** @type {string} */ version) => ({ version, by: /** @type {const} */ ("fixtures"), like: null });
const tested = [fixtures("0.1.0"), fixtures("0.2.0")];

/** The fixture of the green night, as a test changes it. */
const night = () => fixtureAt(path.join(shapes, "night"));

/** The lines of a file of a fixture as values, and back. */
const parse = (/** @type {string} */ text) => text.split("\n").filter((line) => line.trim() !== "").map((line) => JSON.parse(line));
const lines = (/** @type {unknown[]} */ values) => values.map((value) => `${JSON.stringify(value)}\n`).join("");

/** A fixture of one file, under rules given as paths and classes. */
const fixture = (/** @type {[string, string][]} */ rules, /** @type {string} */ file, /** @type {unknown[]} */ values) => ({ scrubbed: { scrubbed: 2, rules }, files: { [file]: lines(values) } });

/** Two fixtures read under one naming, as a comparison reads a base and a night. */
const beside = (/** @type {ReturnType<typeof fixture>} */ a, /** @type {ReturnType<typeof fixture>} */ b) => [shapesOf(a, [rulesOf(b.scrubbed)]), shapesOf(b, [rulesOf(a.scrubbed)])];

/** The changes of a fixture of a night against the invented adapter, as the step of the shapes reads them. */
const compared = (/** @type {ReturnType<typeof night>} */ fixture, /** @type {import("./release.mjs").TestedLine[]} */ lines = tested) => {
  const base = baseOf(shapes, lines, folders, [rulesOf(fixture.scrubbed)]);
  return diff(base.shapes, shapesBeside(fixture, base.rules), [...base.expected, ...SCRIPT_KINDS]);
};

/** A folder of the test's own, gone at its end. */
const scratch = (/** @type {import("node:test").TestContext} */ t, /** @type {string} */ name) => {
  const folder = fs.mkdtempSync(path.join(os.tmpdir(), `canary-${name}-`));
  t.after(() => fs.rmSync(folder, { recursive: true, force: true }));
  return folder;
};

/** Writes a fixture into a folder of its own. */
const written = (/** @type {string} */ folder, /** @type {ReturnType<typeof night>} */ fixture) => {
  fs.mkdirSync(folder, { recursive: true });
  fs.writeFileSync(path.join(folder, "scrubbed.json"), JSON.stringify(fixture.scrubbed));
  for (const [file, text] of Object.entries(fixture.files)) fs.writeFileSync(path.join(folder, file), text);
  return folder;
};

// The invented words and names of the test kit, which a fixture holds where the scrubber replaced
// a key or a value (crates/hive-testkit/src/scrub/words.rs).
const invented = () => {
  const words = fs.readFileSync(path.join(checkout, "crates", "hive-testkit", "src", "scrub", "words.rs"), "utf8");
  const listed = (/** @type {RegExp} */ at) => [...(words.match(at)?.[1] ?? "").matchAll(/"([^"]+)"/g)].map((m) => m[1]);
  const all = [...listed(/pub const WORDS: &\[&str\] = &\[([^\]]*)\]/), ...listed(/Sort::Person => &\[([^\]]*)\]/), ...listed(/Sort::Node => &\[([^\]]*)\]/), ...listed(/Sort::Project => &\[([^\]]*)\]/)];
  assert.ok(all.length >= 20, "the words of the kit are read from words.rs");
  return all;
};

/** A record of telemetry in the staged form of the adapter's scrub, of attributes given as key, kind and value. */
const record = (/** @type {[string, string, unknown][]} */ attributes) => ({ attributes: attributes.map(([key, kind, value]) => ({ key, value: { [key.replace(/\./g, "_")]: { [kind]: value } } })) });
const request = (/** @type {object[]} */ records) => ({ resourceLogs: [{ scopeLogs: [{ logRecords: records }] }] });
const AT = "resourceLogs[].scopeLogs[].logRecords[].attributes[]";

test("a value has the type that JSON gives it", () => {
  assert.deepEqual([null, true, 1, "a", [], {}].map(typeOf), ["null", "boolean", "number", "string", "list", "object"]);
});

test("a key is named where a rule names every step from the root to it, and a step * names none", () => {
  const rules = ["input.tool_input.file_path", "content[].text", "input.*.size", "rows[][]", "[].pid"].map(stepsOf);
  assert.deepEqual(stepsOf("rows[][]"), ["rows", "[]", "[]"]);
  assert.deepEqual(stepsOf("[].pid"), ["[]", "pid"]);
  assert.ok(named(rules, ["input"]));
  assert.ok(named(rules, ["input", "tool_input"]));
  assert.ok(named(rules, ["input", "tool_input", "file_path"]));
  assert.ok(named(rules, ["content", "[]", "text"]));
  assert.ok(named(rules, ["[]", "pid"]));
  assert.ok(!named(rules, ["input", "tool_input", "other"]));
  assert.ok(!named(rules, ["input", "*"]));
  assert.ok(!named(rules, ["input", "tool_input", "file_path", "deeper"]));
  assert.ok(!named(rules, ["content", "[]"]), "an item of a list is no key");
  // A `*` names no key, but it fits the invented word that stands for one, so the key below it
  // keeps its name, as the scrubber keeps it.
  assert.ok(named(rules, ["input", "alder", "size"]));
  assert.ok(!named(rules, ["input", "[]", "size"]));
});

test("the fixtures of a comparison name a key only where the rules of every one of them name it, and keep a word only where every one keeps it", () => {
  const old = rulesOf({ scrubbed: 2, rules: [["point", "keep"], ["input.a", "keep"], ["input.tool_name", "tool"]] });
  const grown = rulesOf({ scrubbed: 2, rules: [["point", "keep"], ["input.a", "keep"], ["input.b", "keep"], ["input.tool_name", "tool"], ["input.mode", "keep"]] });
  const naming = namingOf([grown, old]);
  assert.deepEqual([["input", "a"], ["input", "b"]].map((at) => naming.names(at)), [true, false]);
  assert.deepEqual([naming.kept(["point"], "Stop"), naming.kept(["input", "mode"], "plan"), naming.kept(["input", "tool_name"], "Bash"), naming.kept(["input", "tool_name"], "mcp__alder__birch")], ["Stop", null, "Bash", null]);
  assert.equal(namingOf([grown]).names(["input", "b"]), true, "a fixture alone names what its own rules name");
});

test("the diff as a table holds kinds, places and types, and nothing else", () => {
  const table = render([
    { change: "no base", surface: "telemetry", kind: null, place: null, was: null, now: null },
    { change: "new key", surface: "hooks", kind: "PreToolUse Read", place: "input.tool_input.?", was: null, now: ["string"] },
    { change: "changed type", surface: "status-line", kind: "status-line", place: "cost.total_cost_usd", was: ["number"], now: ["string"] },
    { change: "missing kind", surface: "telemetry", kind: "api_request", place: null, was: null, now: null },
  ]);
  assert.match(table, /^\| change \| surface \| kind \| place \| was \| now \|$/m);
  assert.match(table, /^\| no base \| telemetry \|  \|  \|  \|  \|$/m);
  assert.match(table, /\| new key \| hooks \| `PreToolUse Read` \| `input\.tool_input\.\?` \|  \| string \|/);
  assert.equal(table.split("\n").length, 6);
});

test("the shape differ finds a new key, a changed type and a missing event, each seeded into a fixture of the adapter", () => {
  assert.deepEqual(compared(night()), [], "the night as it is changes nothing");
  const seeded = night();
  // A new key: the release answers a command with the id of a task, which the rules of both name.
  seeded.files["hooks.jsonl"] = lines(parse(seeded.files["hooks.jsonl"]).map((line) => (line.point === "PostToolUse" ? { ...line, input: { ...line.input, tool_response: { ...line.input.tool_response, backgroundTaskId: "a0a0" } } } : line)));
  // A changed type: the status line writes the share of the context as a text.
  seeded.files["status-line.jsonl"] = lines(parse(seeded.files["status-line.jsonl"]).map((line) => ({ ...line, context_window: { used_percentage: "3" } })));
  // A missing event: telemetry reports no result of a tool.
  seeded.files["telemetry.jsonl"] = lines(
    parse(seeded.files["telemetry.jsonl"]).map((line) => {
      for (const resource of line.resourceLogs)
        for (const scope of resource.scopeLogs) scope.logRecords = scope.logRecords.filter((/** @type {any} */ r) => r.attributes[0].value.event_name.stringValue !== "tool_result");
      return line;
    }),
  );
  assert.deepEqual(compared(seeded), [
    { change: "new key", surface: "hooks", kind: "PostToolUse Bash", place: "input.tool_response.backgroundTaskId", was: null, now: ["string"] },
    { change: "changed type", surface: "status-line", kind: "status-line", place: "context_window.used_percentage", was: ["number"], now: ["string"] },
    { change: "missing kind", surface: "telemetry", kind: "tool_result", place: null, was: null, now: null },
  ]);
});

test("a key that no rule names is compared by its place and its type, whatever word the scrubber invented for it", () => {
  const rules = /** @type {[string, string][]} */ ([["point", "keep"], ["input.prompt", "text"]]);
  const stop = (/** @type {Record<string, unknown>} */ input) => fixture(rules, "hooks.jsonl", [{ point: "Stop", input: { prompt: "alder", ...input } }]);
  const base = shapesOf(stop({ birch: "cedar dune" }));
  assert.deepEqual([...base.get("hooks Stop")?.places.keys() ?? []], ["point", "input", "input.prompt", "input.?"]);
  assert.deepEqual(diff(base, shapesOf(stop({ moss: "reed" })), []), [], "another invented word is the same key");
  assert.deepEqual(diff(base, shapesOf(stop({ moss: 3 })), []), [{ change: "changed type", surface: "hooks", kind: "Stop", place: "input.?", was: ["string"], now: ["number"] }]);
  assert.deepEqual(diff(base, shapesOf(stop({ moss: "reed", oak: "pine" })), []), [{ change: "more unnamed keys", surface: "hooks", kind: "Stop", place: "input.?", was: ["string"], now: ["string"] }]);
  assert.deepEqual(diff(shapesOf(stop({})), base, []), [{ change: "more unnamed keys", surface: "hooks", kind: "Stop", place: "input.?", was: null, now: ["string"] }], "a key that no rule names where the base held none");
  assert.deepEqual(diff(base, shapesOf(stop({})), []), [], "fewer keys that no rule names is no finding");
});

test("a new key that the rules of both sides name is a new key, whatever unnamed key stands beside it", () => {
  const rules = /** @type {[string, string][]} */ ([["point", "keep"], ["input.a", "keep"], ["input.b", "keep"]]);
  const [base, now] = beside(fixture(rules, "hooks.jsonl", [{ point: "Stop", input: { a: "x", zzz: "w" } }]), fixture(rules, "hooks.jsonl", [{ point: "Stop", input: { a: "x", b: 5, zzz: "w" } }]));
  assert.deepEqual(diff(base, now, []), [{ change: "new key", surface: "hooks", kind: "Stop", place: "input.b", was: null, now: ["number"] }]);
});

test("a key that the night's rules name and the base's did not is compared as unnamed on both sides, by its type and its count", () => {
  const old = /** @type {[string, string][]} */ ([["point", "keep"], ["input.a", "keep"]]);
  const grown = /** @type {[string, string][]} */ ([...old, ["input.b", "keep"], ["input.c", "keep"]]);
  // The base held one key that its rules did not name, a text; the night's rules name `b` and `c`,
  // and `b` is now a number.
  const [base, now] = beside(fixture(old, "hooks.jsonl", [{ point: "Stop", input: { a: "x", zzz: "w" } }]), fixture(grown, "hooks.jsonl", [{ point: "Stop", input: { a: "x", b: 5, c: true } }]));
  assert.deepEqual(diff(base, now, []), [
    { change: "changed type", surface: "hooks", kind: "Stop", place: "input.?", was: ["string"], now: ["boolean", "number"] },
    { change: "more unnamed keys", surface: "hooks", kind: "Stop", place: "input.?", was: ["string"], now: ["boolean", "number"] },
  ]);
  // The base's rules did not name `timeout` or `decision`, and it held nothing at `answer.?`.
  const rules = /** @type {[string, string][]} */ ([["point", "keep"], ["input.prompt", "text"], ["answer.reason", "text"]]);
  const more = /** @type {[string, string][]} */ ([...rules, ["input.timeout.after", "keep"], ["answer.decision", "keep"]]);
  const [was, is] = beside(fixture(rules, "hooks.jsonl", [{ point: "Stop", input: { prompt: "alder", birch: { cedar: 5 } }, answer: { reason: "dune" } }]), fixture(more, "hooks.jsonl", [{ point: "Stop", input: { prompt: "alder", timeout: { after: 5 } }, answer: { reason: "dune", decision: "block" } }]));
  assert.deepEqual(diff(was, is, []), [{ change: "more unnamed keys", surface: "hooks", kind: "Stop", place: "answer.?", was: null, now: ["string"] }]);
});

test("no list of optional keys: a place in every line of the base is missing from a night without it, and the run of the canary holds what the account fills", () => {
  // B12's run, recorded on a subscription, holds the limits of the subscription in every line of
  // its status line; the night, on an API account, holds none.
  const run = fixtureAt(path.join(shapes, "hooks", "release-0.2.0", "a-run"));
  const base = shapesOf(run, [rulesOf(night().scrubbed)], ["status-line"]);
  const now = shapesOf(night(), [rulesOf(run.scrubbed)], ["status-line"]);
  assert.deepEqual(diff(base, now, []), [{ change: "missing key", surface: "status-line", kind: "status-line", place: "rate_limits", was: ["object"], now: null }]);
  // The release holds a run of the canary, on the same account as the night, so the base is that
  // run alone, and nothing is missing.
  assert.deepEqual(basesOf(shapes, tested, folders).get("status-line")?.runs.map((at) => path.basename(at)), [CANARY_RUN]);
  assert.deepEqual(compared(night()).filter((change) => change.surface === "status-line"), []);
});

test("the shapes of the transcript use the kinds of the probe of Hive's importer, type and subtype", () => {
  const rules = /** @type {[string, string][]} */ ([["type", "keep"], ["subtype", "keep"], ["durationMs", "keep"]]);
  const kinds = shapesOf(
    fixture(rules, "transcript.jsonl", [
      { type: "assistant" },
      { type: "user", subtype: null },
      { type: "system", subtype: "turn_duration", durationMs: 5 },
      { type: "system", subtype: "compact_boundary" },
      { type: "file-history-snapshot" },
      { durationMs: 5 },
    ]),
  );
  assert.deepEqual([...kinds.keys()], ["transcript assistant", "transcript user", "transcript system/turn_duration", "transcript system/compact_boundary", "transcript file-history-snapshot", "transcript ?"]);
  // A type that no rule keeps is no kind: its value is an invented word.
  assert.deepEqual([...shapesOf(fixture([["durationMs", "keep"]], "transcript.jsonl", [{ type: "alder" }])).keys()], ["transcript ?"]);
});

test("a kind is read from a value that a rule keeps: the point, a tool without __, and the event of a record of telemetry in the staged form of the adapter's scrub", () => {
  const hooks = shapesOf(
    fixture([["point", "keep"], ["input.tool_name", "tool"]], "hooks.jsonl", [
      { point: "PreToolUse", input: { tool_name: "Bash" } },
      { point: "PreToolUse", input: { tool_name: "mcp__alder__birch" } },
      { point: "Stop", input: {} },
    ]),
  );
  assert.deepEqual([...hooks.keys()], ["hooks PreToolUse Bash", "hooks PreToolUse", "hooks Stop"]);
  // As B13's scrub stages it: the value of each attribute under a key named after the attribute.
  const line = request([record([["event.name", "stringValue", "api_request"], ["cost_usd", "doubleValue", 0.1], ["alder", "stringValue", "birch"]])]);
  const rules = /** @type {[string, string][]} */ ([[`${AT}.key`, "keep"], [`${AT}.value.event_name.stringValue`, "keep"], [`${AT}.value.cost_usd.doubleValue`, "keep"]]);
  const telemetry = shapesOf(fixture(rules, "telemetry.jsonl", [line]));
  const shape = telemetry.get("telemetry api_request");
  assert.ok(shape);
  assert.deepEqual([...shape.places].map(([place, p]) => [place, [...p.types]]), [["event.name", ["stringValue"]], ["cost_usd", ["doubleValue"]], ["alder", ["stringValue"]]]);
  // A rule of the unstaged value names nothing: the canary guesses no other form.
  const unstaged = shapesOf(fixture([[`${AT}.key`, "keep"], [`${AT}.value.stringValue`, "keep"]], "telemetry.jsonl", [line]));
  assert.deepEqual([...unstaged.keys()], ["telemetry ?"]);
  // Where no rule keeps the key of an attribute, it is `?`, and no kind is read from it.
  const unkept = shapesOf(fixture([[`${AT}.value.event_name.stringValue`, "keep"]], "telemetry.jsonl", [line]));
  assert.deepEqual([...unkept.keys()], ["telemetry ?"]);
  assert.deepEqual(unkept.get("telemetry ?")?.places.get("?")?.most, 3);
});

test("a record of telemetry whose attribute is not in the staged form is refused, and its value is not named", () => {
  const rules = /** @type {[string, string][]} */ ([[`${AT}.key`, "keep"], [`${AT}.value.event_name.stringValue`, "keep"]]);
  const plain = request([{ attributes: [{ key: "event.name", value: { stringValue: "hive-planted-file-0001" } }] }]);
  assert.throws(() => shapesOf(fixture(rules, "telemetry.jsonl", [plain])), (/** @type {Error} */ error) => /not in the staged form of the adapter's scrub/.test(error.message) && !error.message.includes("hive-planted"));
  const elsewhere = request([{ attributes: [{ key: "event.name", value: { other_name: { stringValue: "user_prompt" } } }] }]);
  assert.throws(() => shapesOf(fixture(rules, "telemetry.jsonl", [elsewhere])), /staged form/);
});

test("the diff of a fixture that holds planted values and unnamed keys holds no planted value and no invented word", () => {
  const planted = (/** @type {string} */ door, /** @type {number} */ n) => `hive-planted-${door}-${String(n).padStart(4, "0")}`;
  const seeded = night();
  seeded.files["hooks.jsonl"] = lines(
    parse(seeded.files["hooks.jsonl"]).map((line) => ({
      ...line,
      input: { ...line.input, ...(line.input.prompt ? { prompt: planted("prompt", 1) } : {}), oak: planted("file", 2), [planted("file-name", 3)]: { pine: planted("folder-name", 4) } },
      answer: { quartz: "reed", sedge: 1 },
    })),
  );
  seeded.files["transcript.jsonl"] += `${JSON.stringify({ type: "user", message: { role: "user", content: planted("tool-result", 5) }, thorn: { [planted("file-name", 6)]: 1 } })}\n`;
  const changes = compared(seeded);
  assert.ok(changes.length >= 10, "the seeds change the shapes");
  const table = render(changes);
  assert.doesNotMatch(table, /hive-planted-/i);
  for (const word of invented()) assert.doesNotMatch(table, new RegExp(`(^|[^A-Za-z0-9_-])${word}([^A-Za-z0-9_-]|$)`), word);
  assert.match(table, /\| more unnamed keys \| hooks \| `SessionStart` \| `input\.\?` \|/);
  assert.match(table, /\| more unnamed keys \| transcript \| `user` \| `\?` \|/);
});

test("the runs of a release join into one shape, and a place is in every line only where every run holds it so", () => {
  const rules = /** @type {[string, string][]} */ ([["point", "keep"], ["input.prompt", "text"], ["input.reason", "keep"]]);
  const a = shapesOf(fixture(rules, "hooks.jsonl", [{ point: "Stop", input: { prompt: "alder", reason: "x" } }, { point: "Stop", input: { prompt: "birch", reason: 1, cedar: "dune" } }]));
  const b = shapesOf(fixture(rules, "hooks.jsonl", [{ point: "Stop", input: { prompt: "ember", fern: "grove", heath: "inlet" } }]));
  const both = together([a, b]);
  const stop = both.get("hooks Stop");
  assert.equal(stop?.lines, 3);
  assert.deepEqual([...(stop?.places.get("input.reason")?.types ?? [])], ["string", "number"]);
  assert.equal(stop?.places.get("input.reason")?.lines, 2);
  assert.equal(stop?.places.get("input.prompt")?.lines, 3);
  assert.equal(stop?.places.get("input.?")?.most, 2);
  assert.equal(a.get("hooks Stop")?.lines, 2, "the runs are left as they were");
  // A night without the reason misses nothing, since one run of the base lacks it; a night
  // without the prompt misses it, since every run held it in every line.
  const now = (/** @type {Record<string, unknown>} */ input) => shapesOf(fixture(rules, "hooks.jsonl", [{ point: "Stop", input }]));
  assert.deepEqual(diff(both, now({ prompt: "alder" }), []), []);
  assert.deepEqual(diff(both, now({ reason: "x" }), []), [{ change: "missing key", surface: "hooks", kind: "Stop", place: "input.prompt", was: ["string"], now: null }]);
});

test("the base of a surface is the newest tested release that recorded it, of it the run canary alone where it holds one, and else every run", () => {
  const versions = (/** @type {Map<string, { version: string } | null>} */ bases) => Object.fromEntries([...bases].map(([surface, base]) => [surface, base?.version ?? null]));
  assert.deepEqual(versions(basesOf(shapes, [fixtures("0.1.0")], folders)), { hooks: null, "status-line": null, transcript: "0.1.0", telemetry: null });
  const canary = { version: "0.2.5", by: /** @type {const} */ ("canary"), like: "0.2.0" };
  assert.deepEqual(versions(basesOf(shapes, [...tested, canary], folders)), { hooks: "0.2.0", "status-line": "0.2.0", transcript: "0.2.0", telemetry: "0.2.0" });
  const runs = (/** @type {string} */ surface, /** @type {string[]} */ from = folders) => basesOf(shapes, tested, from).get(surface)?.runs.map((run) => path.relative(shapes, run).split(path.sep).join("/"));
  assert.deepEqual(runs("telemetry"), ["hooks/release-0.2.0/canary"], "a run of any folder of the adapter stands for each surface that it holds, and the run of the canary stands alone");
  assert.deepEqual(runs("telemetry", ["telemetry"]), ["telemetry/release-0.2.0/a-run"], "until the release holds a run of the canary, every run of it that holds the surface");
  assert.equal(compareNight(shapes, [...tested, canary], path.join(shapes, "night"), folders).like, "0.2.0", "a line of the canary stands for no fixtures");
  assert.deepEqual(baseOf(shapes, tested, folders).expected.filter((kind) => kind.startsWith("telemetry")), ["telemetry user_prompt", "telemetry api_request", "telemetry tool_result"]);
});

test("a surface that the night recorded and no base holds is a change, so a night with no base is never green", (t) => {
  // On 0.1.0 alone, only the transcript has a base.
  const old = compareNight(shapes, [fixtures("0.1.0")], path.join(shapes, "night"), folders);
  assert.deepEqual(old.bases, { hooks: null, "status-line": null, transcript: "0.1.0", telemetry: null });
  assert.deepEqual(old.changes.filter((change) => change.change === "no base"), ["hooks", "status-line", "telemetry"].map((surface) => ({ change: "no base", surface, kind: null, place: null, was: null, now: null })));
  // A checkout of the test's own, whose adapter holds runs of every surface in each of its folders,
  // none in the layout release-<v>/<run>/: a run straight under the folder, a run under a folder
  // named for a tested release without `release-`, and the files of a run straight in the folder of
  // a tested release, with no run below it. Against it a night has no base for any surface, and
  // says so. The test reads no fixture that a block keeps in this checkout, so a block that adds
  // its recordings there changes nothing of it.
  const root = scratch(t, "no-base");
  for (const at of FOLDERS.map((folder) => path.join(root, ...folder.split("/")))) {
    written(path.join(at, "first-session"), night());
    written(path.join(at, "2.1.347", "a-run"), night());
    written(path.join(at, "release-2.1.347"), night());
  }
  const folder = written(path.join(root, "night"), night());
  const none = compareNight(root, testedOf("2.1.332 fixtures\n2.1.346 fixtures\n2.1.347 fixtures\n"), folder);
  assert.deepEqual(none.bases, { hooks: null, "status-line": null, transcript: null, telemetry: null });
  assert.deepEqual(none.changes.map((change) => [change.change, change.surface]), ["hooks", "status-line", "transcript", "telemetry"].map((surface) => ["no base", surface]));
});

test("a night that lacks a surface of the base, or a point that the canary's script calls, is a change where the base holds no run of the canary", (t) => {
  // B12's base as it will be before the first night of the canary lands: runs, none named canary.
  const root = scratch(t, "root");
  fs.cpSync(path.join(shapes, "hooks", "release-0.2.0", "a-run"), path.join(root, "hooks", "release-0.2.0", "a-run"), { recursive: true });
  const base = baseOf(root, [fixtures("0.2.0")], ["hooks"]);
  assert.deepEqual(base.expected, [], "the base holds no run of the canary");
  // The release no longer calls the status line, and no longer calls PreToolUse or PostToolUse.
  const seeded = night();
  delete seeded.files["status-line.jsonl"];
  delete seeded.files["telemetry.jsonl"];
  delete seeded.files["transcript.jsonl"];
  seeded.files["hooks.jsonl"] = lines(parse(seeded.files["hooks.jsonl"]).filter((line) => line.point !== "PreToolUse" && line.point !== "PostToolUse"));
  const { changes } = compareNight(root, [fixtures("0.2.0")], written(path.join(root, "night"), seeded), ["hooks"]);
  // The run of B12's ran no sub-agent, so the night's point of a sub-agent is a new kind as well.
  assert.deepEqual(changes.map((change) => [change.change, change.surface, change.kind]), [
    ["missing kind", "hooks", "PostToolUse"],
    ["missing kind", "hooks", "PreToolUse"],
    ["new kind", "hooks", "SubagentStop"],
    ["missing surface", "status-line", null],
  ]);
  assert.deepEqual(SCRIPT_KINDS, ["hooks SessionStart", "hooks UserPromptSubmit", "hooks Stop", "hooks PreToolUse", "hooks PostToolUse", "hooks SubagentStop", "hooks SessionEnd", "status-line status-line"]);
});

test("every fixture of the adapter in this checkout reads into shapes, and has no diff against itself", () => {
  const runs = [];
  const walk = (/** @type {string} */ folder) => {
    if (!fs.existsSync(folder)) return;
    if (fs.existsSync(path.join(folder, "scrubbed.json"))) runs.push(folder);
    for (const entry of fs.readdirSync(folder, { withFileTypes: true })) if (entry.isDirectory()) walk(path.join(folder, entry.name));
  };
  for (const folder of FOLDERS) walk(path.join(checkout, folder));
  assert.ok(runs.length > 0, "the adapter has fixtures");
  for (const run of runs) {
    const shapes = shapesOf(fixtureAt(run));
    assert.ok(shapes.size > 0 || !Object.keys(fixtureAt(run).files).length, run);
    assert.deepEqual(diff(shapes, shapes, [...shapes.keys()]), [], run);
  }
});

// The surfaces that no tested release of the adapter has recorded in the layout of the canary,
// `<folder>/release-<v>/<run>/`, each with what it waits for. A night reports each as a change
// `no base` until a fixture gives it one, which takes the surface off this list.
const NO_BASE_YET = {
  transcript: "the one fixture of a transcript, of release 2.1.332, lies in transcripts/first-session, outside the layout",
  telemetry: "the adapter holds no fixture of telemetry",
};

test("every surface but those that wait for a fixture has a base among the fixtures of the tested releases, and the base has no diff against itself", (t) => {
  const file = path.join(checkout, TESTED_FILE);
  if (!fs.existsSync(file)) return t.skip("the tested file of the adapter is B12's, and lands in its name");
  const lines = testedOf(fs.readFileSync(file, "utf8"));
  const bases = basesOf(checkout, lines);
  for (const [surface, base] of bases) {
    if (base === null && Object.hasOwn(NO_BASE_YET, surface)) continue;
    assert.ok(base !== null, `no tested release holds fixtures of ${surface} in the layout <folder>/release-<v>/<run>/, so a night's ${surface} has no base`);
    // Each run of the base reads as a part of the whole, and the run of the canary as all of it.
    for (const run of base.runs) {
      const { changes } = compareNight(checkout, lines, run);
      const own = changes.filter((change) => change.surface === surface);
      assert.deepEqual(path.basename(run) === CANARY_RUN ? own : own.filter((change) => change.change !== "missing kind"), [], run);
    }
  }
});
