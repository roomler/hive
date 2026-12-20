// The transcripts, the files of a run, and the recount of the invented run in `fixtures/projects/`.
// Every transcript here is invented: the lines are written by the test, and the one recorded
// transcript is the adapter's scrubbed fixture, read as data.

import { test } from "node:test";
import assert from "node:assert/strict";
import fs from "node:fs";
import os from "node:os";
import path from "node:path";
import { fileURLToPath } from "node:url";
import { add, nothing, recount } from "./recount.mjs";
import { ENDING, WORKERS, WORKER_START, filesOf, findSessions, projectsOf, readAll, readText } from "./files.mjs";
import { readFile } from "./transcript.mjs";
import { UNKNOWN, readTable } from "./prices.mjs";
import { PER_MICRO } from "./money.mjs";

const HERE = path.dirname(fileURLToPath(import.meta.url));
const EXPECTED = JSON.parse(fs.readFileSync(path.join(HERE, "fixtures/projects/expected.json"), "utf8"));
const KIT = readTable(fs.readFileSync(path.join(HERE, "fixtures/kit-prices.toml"), "utf8"), "kit-prices.toml");
const SHIPPED = readTable(fs.readFileSync(path.join(HERE, "../../crates/hive-registry/src/kinds/prices/shipped.toml"), "utf8"), "shipped.toml");
const RECORDED = path.join(HERE, "../../crates/hive-claude/fixtures/transcripts");

const FIVE = String(5 * 60_000);
const HOUR = String(60 * 60_000);
const NAMES = new Set(["speed", "service_tier"]);
const T0 = "2030-01-09T10:00:00.000Z";

/**
 * An invented assistant line of a request.
 * @param {Record<string, any>} [given]
 */
function assistant({ request = "req-1", message = "msg-1", model = "fake-model", usage = {}, time = T0, session = "sess-b", ...rest } = {}) {
  return JSON.stringify({
    type: "assistant",
    sessionId: session,
    ...(time === null ? {} : { timestamp: time }),
    ...(request === null ? {} : { requestId: request }),
    ...rest,
    message: {
      id: message,
      role: "assistant",
      model,
      content: [{ type: "text", text: "invented" }],
      usage: { input_tokens: 10, output_tokens: 5, cache_read_input_tokens: 0, cache_creation_input_tokens: 0, ...usage },
    },
  });
}

/** An invented line of the person. */
const user = (time = T0) => JSON.stringify({ type: "user", sessionId: "sess-b", timestamp: time, message: { role: "user", content: "invented" } });

/** Lines as a file, each with its end. */
const file = (...lines) => lines.map((line) => `${line}\n`).join("");

/** A folder of its own for one test, removed after it. */
function scratch(t) {
  const dir = fs.mkdtempSync(path.join(os.tmpdir(), "recount-"));
  t.after(() => fs.rmSync(dir, { recursive: true, force: true }));
  return dir;
}

/** Writes a file and the folders above it. */
function put(at, text = file(user())) {
  fs.mkdirSync(path.dirname(at), { recursive: true });
  fs.writeFileSync(at, text);
  return at;
}

/** A link to a file or a folder, or false where the system gives no right to make one. */
function link(target, at, kind) {
  try {
    fs.symlinkSync(target, at, kind);
    return true;
  } catch (error) {
    if (error.code === "EPERM" || error.code === "EACCES") return false;
    throw error;
  }
}

test("nothing_is_amounts_of_zero", () => {
  const none = nothing();
  assert.equal(none.requests, 0);
  assert.equal(none.micros, 0n);
  assert.deepEqual(none.tokens.cacheWrite, {});
  add(none, { tokens: { input: 1, output: 2, cacheRead: 3, cacheWrite: { [FIVE]: 4 } }, uses: { web_search_requests: 1 } }, { known: false, why: "no_price", cls: null });
  assert.deepEqual([none.requests, none.unpriced, none.unknown, none.micros, none.tokens.cacheWrite], [1, 1, { no_price: 1 }, 0n, { [FIVE]: 4 }]);
});

test("the_fixture_names_its_files_as_the_harness_does", () => {
  for (const name of Object.keys(EXPECTED.files)) {
    assert.ok(name.endsWith(ENDING), name);
    if (name.includes("/")) assert.ok(name.includes(`/${WORKERS}/${WORKER_START}`), name);
  }
});

test("a_request_over_several_lines_counts_once_with_the_usage_of_its_last_line", () => {
  const read = readFile(
    file(
      user(),
      assistant({ usage: { output_tokens: 1 } }),
      assistant({ usage: { output_tokens: 7 }, time: "2030-01-09T10:00:03.000Z" }),
      assistant({ request: "req-2", message: "msg-2", time: "2030-01-09T10:00:09.000Z" }),
      // A line with no `requestId` is its request by `message.id`.
      assistant({ request: null, message: "msg-3", time: "2030-01-09T10:00:10.000Z" }),
      assistant({ request: null, message: "msg-3", time: "2030-01-09T10:00:11.000Z", usage: { output_tokens: 9 } }),
    ),
    "invented.jsonl",
    NAMES,
  );
  assert.deepEqual(
    read.requests.map((r) => [r.id, r.lines, r.tokens.output, r.at]),
    [
      ["req-1", 2, 7, Date.parse(T0)],
      ["req-2", 1, 5, Date.parse("2030-01-09T10:00:09.000Z")],
      ["msg-3", 2, 9, Date.parse("2030-01-09T10:00:10.000Z")],
    ],
  );
  assert.equal(read.counts.requestLines, 5);
  assert.deepEqual(read.of, { session: "sess-b", worker: null, first: Date.parse(T0), last: Date.parse("2030-01-09T10:00:11.000Z") });
  const run = recount([{ file: { path: "invented.jsonl", kind: "session", session: "sess-b", worker: null }, text: file(assistant({ usage: { output_tokens: 1 } }), assistant({ usage: { output_tokens: 7 } })) }], KIT);
  assert.equal(run.total.requests, 1);
  assert.equal(run.total.tokens.output, 7);
  // 10 input at $1 and 7 output at $5 per million: 45 micro-dollars.
  assert.equal(run.total.micros, 45n);
});

test("a_request_whose_lines_give_its_two_ids_apart_counts_once", () => {
  // The request id on one line and only the message id on another, in either order: one request,
  // named by its request id.
  for (const lines of [
    [assistant({ request: "req-1", message: "msg-1", usage: { output_tokens: 1 } }), assistant({ request: null, message: "msg-1", usage: { output_tokens: 7 } })],
    [assistant({ request: null, message: "msg-1", usage: { output_tokens: 1 } }), assistant({ request: "req-1", message: "msg-1", usage: { output_tokens: 7 } })],
  ]) {
    const read = readFile(file(...lines), "invented.jsonl", NAMES);
    assert.deepEqual(
      read.requests.map((r) => [r.id, r.message, r.lines, r.tokens.output]),
      [["req-1", "msg-1", 2, 7]],
    );
  }
  // Two requests that name one message id each by a request id of its own stay two.
  const two = readFile(file(assistant({ request: "req-1", message: "msg-1" }), assistant({ request: "req-2", message: "msg-1" })), "invented.jsonl", NAMES);
  assert.deepEqual(two.requests.map((r) => r.id), ["req-1", "req-2"]);
  // Across files the same holds, in either order: the later file's line of the one id is a duplicate.
  const at = (s) => `2030-01-09T10:00:0${s}.000Z`;
  const one = (path, ...lines) => ({ file: { path, kind: "session", session: "sess-b", worker: null }, text: file(...lines) });
  for (const [a, b] of [
    [{ request: "req-1", message: "msg-1" }, { request: null, message: "msg-1" }],
    [{ request: null, message: "msg-1" }, { request: "req-1", message: "msg-1" }],
  ]) {
    const run = recount([one("b.jsonl", assistant({ ...b, time: at(2) }), assistant({ request: "req-2", message: "msg-2", time: at(3) })), one("a.jsonl", assistant({ ...a, time: at(1) }))], KIT);
    assert.deepEqual(run.requests.map((r) => [r.id, r.file]), [
      [a.request ?? a.message, "a.jsonl"],
      ["req-2", "b.jsonl"],
    ]);
    assert.equal(run.setAside.duplicates, 1);
  }
});

test("lines_of_one_request_that_state_different_usage_are_counted", () => {
  const read = readFile(
    file(
      assistant({ request: "same" }),
      assistant({ request: "same" }),
      assistant({ request: "same" }),
      assistant({ request: "tokens", usage: { output_tokens: 1 } }),
      assistant({ request: "tokens", usage: { output_tokens: 2 } }),
      assistant({ request: "back", usage: { output_tokens: 1 } }),
      assistant({ request: "back", usage: { output_tokens: 2 } }),
      assistant({ request: "back", usage: { output_tokens: 1 } }),
      assistant({ request: "speed", usage: { speed: "standard" } }),
      assistant({ request: "speed", usage: { speed: "fast" } }),
    ),
    "invented.jsonl",
    NAMES,
  );
  assert.deepEqual(
    read.requests.map((r) => [r.id, r.lines, r.linesDiffer]),
    [
      ["same", 3, false],
      ["tokens", 2, true],
      ["back", 3, true],
      ["speed", 2, true],
    ],
  );
  assert.deepEqual(read.requests[3].conditions, { speed: "fast" });
});

test("a_synthetic_line_and_an_error_line_are_set_aside_and_counted", () => {
  const text = file(
    assistant({ request: "real" }),
    assistant({ request: null, message: "syn-1", model: "<synthetic>" }),
    assistant({ request: null, message: "syn-2", model: "<another made line>" }),
    assistant({ request: "err-1", model: "<synthetic>", isApiErrorMessage: true }),
    assistant({ request: "err-2", model: "fake-model", isApiErrorMessage: true }),
  );
  const read = readFile(text, "invented.jsonl", NAMES);
  assert.deepEqual(read.requests.map((r) => r.id), ["real"]);
  assert.deepEqual([read.counts.synthetic, read.counts.errors], [2, 2]);
  const run = recount([{ file: { path: "invented.jsonl", kind: "session", session: "sess-b", worker: null }, text }], KIT);
  assert.deepEqual([run.total.requests, run.setAside.synthetic, run.setAside.errors], [1, 2, 2]);
});

test("a_line_that_copies_another_session_is_set_aside_by_its_request", () => {
  const fork = file(
    assistant({ request: "old-1", session: "sess-f", requestSessionId: "sess-o" }),
    assistant({ request: "old-1", session: "sess-f", requestSessionId: "sess-o" }),
    assistant({ request: "old-2", session: "sess-f", requestSessionId: "sess-o" }),
    assistant({ request: "new-1", session: "sess-f", requestSessionId: "sess-f", time: "2030-01-09T11:00:00.000Z" }),
  );
  const read = readFile(fork, "sess-f.jsonl", NAMES);
  assert.deepEqual(read.copied, ["old-1", "old-2"]);
  assert.equal(read.counts.copied, 3);
  assert.deepEqual(read.requests.map((r) => r.id), ["new-1"]);
  // The session that made the copied requests counts them, and the fork does not again.
  const own = file(assistant({ request: "old-1", session: "sess-o", time: "2030-01-09T12:00:00.000Z" }));
  const run = recount(
    [
      { file: { path: "sess-f.jsonl", kind: "session", session: "sess-f", worker: null }, text: fork },
      { file: { path: "sess-o.jsonl", kind: "session", session: "sess-o", worker: null }, text: own },
    ],
    KIT,
  );
  assert.deepEqual(run.requests.map((r) => [r.id, r.file]), [
    ["new-1", "sess-f.jsonl"],
    ["old-1", "sess-o.jsonl"],
  ]);
  assert.deepEqual(run.setAside.copied, ["old-1", "old-2"]);
  assert.equal(run.setAside.duplicates, 0);
});

test("cache_writes_are_split_by_lifetime_and_a_total_without_a_split_is_five_minutes", () => {
  const split = (five, hour) => ({ ephemeral_5m_input_tokens: five, ephemeral_1h_input_tokens: hour });
  const read = readFile(
    file(
      assistant({ request: "split", usage: { cache_creation_input_tokens: 300, cache_creation: split(100, 200) } }),
      assistant({ request: "total", usage: { cache_creation_input_tokens: 500 } }),
      assistant({ request: "both", usage: { cache_creation_input_tokens: 999, cache_creation: split(100, 200) } }),
      assistant({ request: "only-split", usage: { cache_creation_input_tokens: undefined, cache_creation: split(0, 40) } }),
    ),
    "invented.jsonl",
    NAMES,
  );
  assert.deepEqual(
    read.requests.map((r) => [r.id, r.tokens.cacheWrite, r.splitDiffers]),
    [
      ["split", { [FIVE]: 100, [HOUR]: 200 }, false],
      ["total", { [FIVE]: 500 }, false],
      ["both", { [FIVE]: 100, [HOUR]: 200 }, true],
      ["only-split", { [HOUR]: 40 }, false],
    ],
  );
  // The kit prices five minutes alone, so a write of an hour has no price.
  const run = recount([{ file: { path: "invented.jsonl", kind: "session", session: "sess-b", worker: null }, text: file(assistant({ usage: { cache_creation_input_tokens: 40, cache_creation: split(0, 40) } })) }], KIT);
  assert.deepEqual(run.priced.get("req-1"), { known: false, why: "no_price", cls: `cache_write:${HOUR}` });
});

test("iterations_that_differ_from_the_usage_are_counted_and_the_usage_is_taken", () => {
  const iteration = (input, output) => ({ type: "message", input_tokens: input, output_tokens: output, cache_read_input_tokens: 0, cache_creation_input_tokens: 0 });
  const read = readFile(
    file(
      assistant({ request: "agree", usage: { input_tokens: 10, output_tokens: 5, iterations: [iteration(10, 5)] } }),
      assistant({ request: "two", usage: { input_tokens: 30, output_tokens: 8, iterations: [iteration(10, 5), iteration(20, 3)] } }),
      assistant({ request: "differ", usage: { input_tokens: 10, output_tokens: 5, iterations: [iteration(10, 6)] } }),
      assistant({ request: "unread", usage: { iterations: ["no iteration"] } }),
      assistant({ request: "none", usage: { iterations: [] } }),
    ),
    "invented.jsonl",
    NAMES,
  );
  assert.deepEqual(
    read.requests.map((r) => [r.id, r.iterationsDiffer, r.tokens.output]),
    [
      ["agree", false, 5],
      ["two", false, 8],
      ["differ", true, 5],
      ["unread", true, 5],
      ["none", false, 5],
    ],
  );
});

test("a_last_line_without_its_end_waits_and_a_line_ending_in_cr_lf_reads", (t) => {
  const crlf = `${user()}\r\n${assistant({ request: "req-1" })}\r\n${assistant({ request: "req-2" }).slice(0, 40)}`;
  const read = readFile(crlf, "invented.jsonl", NAMES);
  assert.deepEqual(read.requests.map((r) => r.id), ["req-1"]);
  assert.deepEqual([read.counts.lines, read.counts.partial, read.counts.notJson], [2, 1, 0]);
  // A whole last line without its end waits too: it may still grow.
  assert.equal(readFile(assistant(), "invented.jsonl", NAMES).requests.length, 0);
  assert.equal(readFile(`${assistant()}\r`, "invented.jsonl", NAMES).counts.partial, 1);

  // A harness that holds the file open and appends to it is not stopped, and what it has not ended
  // waits. The file is read through a second handle while the first is open for appending.
  const at = put(path.join(scratch(t), "sess-b.jsonl"), file(assistant({ request: "req-1" })));
  const writer = fs.openSync(at, "a");
  try {
    const rest = assistant({ request: "req-2" });
    fs.writeSync(writer, rest.slice(0, 30));
    const during = readFile(readText(at), at, NAMES);
    assert.deepEqual([during.requests.length, during.counts.partial], [1, 1]);
    fs.writeSync(writer, `${rest.slice(30)}\n`);
    const after = readFile(readText(at), at, NAMES);
    assert.deepEqual([after.requests.length, after.counts.partial], [2, 0]);
  } finally {
    fs.closeSync(writer);
  }
});

test("every_type_of_line_is_counted_and_nothing_is_dropped_without_a_count", () => {
  const lines = [
    user(),
    JSON.stringify({ type: "system", sessionId: "sess-b", timestamp: T0 }),
    JSON.stringify({ type: "an-invented-type" }),
    JSON.stringify({ sessionId: "sess-b" }),
    "not json",
    "[1, 2]",
    "",
    "   ",
    JSON.stringify({ type: "assistant", sessionId: "sess-b", timestamp: T0, message: { model: "fake-model", content: [] } }),
    assistant({ request: null, message: null }),
    assistant({ request: "no-time", time: null }),
    assistant({ request: "bad", usage: { input_tokens: "10" } }),
    assistant({ request: "negative", usage: { output_tokens: -1 } }),
    assistant({ request: null, message: "syn", model: "<synthetic>" }),
    assistant({ request: "err", isApiErrorMessage: true }),
    assistant({ request: "copy", requestSessionId: "sess-o" }),
    // A condition that the table names and that holds no text is never taken for one that is absent.
    assistant({ request: "list-speed", usage: { speed: ["fast"] } }),
    assistant({ request: "number-tier", usage: { service_tier: 5 } }),
    // Uses that are neither an object nor null are never taken for no uses.
    assistant({ request: "array-uses", usage: { server_tool_use: [{ web_search_requests: 1 }] } }),
    assistant({ request: "req-1" }),
    assistant({ request: "req-1" }),
  ];
  const read = readFile(file(...lines), "invented.jsonl", NAMES);
  const c = read.counts;
  assert.equal(c.blank, 2);
  assert.equal(c.lines, lines.length - 2);
  assert.equal(Object.values(c.byType).reduce((a, b) => a + b, 0) + c.notJson, c.lines);
  assert.deepEqual(c.byType, { user: 1, system: 1, "an-invented-type": 1, "": 1, assistant: 13 });
  assert.equal(c.notJson, 2);
  assert.deepEqual(
    [c.withoutUsage, c.withoutId, c.withoutTime, c.badUsage, c.badCondition, c.badUses, c.synthetic, c.errors, c.copied, c.requestLines],
    [1, 1, 1, 2, 2, 1, 1, 1, 1, 2],
  );
  assert.equal(c.withoutUsage + c.withoutId + c.withoutTime + c.badUsage + c.badCondition + c.badUses + c.synthetic + c.errors + c.copied + c.requestLines, c.byType.assistant);
  assert.deepEqual(
    read.requests.map((r) => r.id),
    ["req-1"],
  );
  // A run sums what each file set aside.
  const run = recount([{ file: { path: "invented.jsonl", kind: "session", session: "sess-b", worker: null }, text: file(...lines) }], { ...KIT, conditionNames: NAMES });
  assert.deepEqual(run.setAside, { copied: ["copy"], duplicates: 0, synthetic: 1, errors: 1, notJson: 2, partial: 0, withoutUsage: 1, withoutId: 1, withoutTime: 1, badUsage: 2, badCondition: 2, badUses: 1 });
});

test("the_files_of_a_session_are_its_own_and_its_workers_and_no_other", (t) => {
  const project = path.join(scratch(t), "projects", "-work-invented");
  const session = put(path.join(project, "sess-c.jsonl"));
  const workers = path.join(project, "sess-c", WORKERS);
  put(path.join(workers, "agent-w2.jsonl"));
  put(path.join(workers, "agent-w1.jsonl"));
  put(path.join(workers, "agent-.jsonl"));
  put(path.join(workers, "other-w3.jsonl"));
  put(path.join(workers, "nested", "agent-w4.jsonl"));
  put(path.join(project, "sess-c", "tool-results", "agent-w5.jsonl"));
  put(path.join(project, "sess-c", "agent-w6.jsonl"));
  put(path.join(project, "sess-d.jsonl"));
  put(path.join(project, "sess-d", WORKERS, "agent-w9.jsonl"));
  assert.deepEqual(
    filesOf(session).map((f) => [path.relative(project, f.path).split(path.sep).join("/"), f.kind, f.session, f.worker]),
    [
      ["sess-c.jsonl", "session", "sess-c", null],
      ["sess-c/subagents/agent-w1.jsonl", "worker", "sess-c", "w1"],
      ["sess-c/subagents/agent-w2.jsonl", "worker", "sess-c", "w2"],
    ],
  );
  const lone = put(path.join(project, "sess-e.jsonl"));
  assert.deepEqual(filesOf(lone).map((f) => f.kind), ["session"]);
  assert.throws(() => filesOf(path.join(project, "sess-x.jsonl")), /plain file/);
});

test("a_link_and_a_file_of_another_ending_are_not_followed", (t) => {
  const root = scratch(t);
  const projects = path.join(root, "projects");
  const project = path.join(projects, "-work-invented");
  const outside = path.join(root, "outside");
  const elsewhere = put(path.join(outside, "elsewhere.jsonl"));
  put(path.join(outside, WORKERS, "agent-far.jsonl"));
  const session = put(path.join(project, "sess-g.jsonl"));
  const workers = path.join(project, "sess-g", WORKERS);
  put(path.join(workers, "agent-w1.jsonl"));
  put(path.join(workers, "agent-w2.json"));
  put(path.join(workers, "agent-w3.jsonl.bak"));
  put(path.join(project, "sess-h.json"));

  // Files of another ending are not taken, as a worker or as a session.
  assert.deepEqual(filesOf(session).map((f) => f.worker), [null, "w1"]);
  assert.deepEqual(findSessions(projects, ["sess-h"]), { found: [], missing: ["sess-h"], twice: [] });
  assert.throws(() => filesOf(path.join(project, "sess-h.json")), /ends in \.jsonl/);

  // A folder of workers that is a junction or a link is not followed. A junction needs no right.
  const joined = path.join(project, "sess-j");
  put(path.join(project, "sess-j.jsonl"));
  fs.mkdirSync(joined);
  assert.ok(link(path.join(outside, WORKERS), path.join(joined, WORKERS), "junction"));
  assert.deepEqual(filesOf(path.join(project, "sess-j.jsonl")).map((f) => f.kind), ["session"]);

  // A folder of a project that is a junction or a link is not searched.
  put(path.join(outside, "sess-k.jsonl"));
  assert.ok(link(outside, path.join(projects, "-work-linked"), "junction"));
  assert.deepEqual(findSessions(projects, ["sess-k"]), { found: [], missing: ["sess-k"], twice: [] });

  // A file that is a link is not taken where the system lets a test make one.
  if (link(elsewhere, path.join(workers, "agent-w4.jsonl"), "file") && link(elsewhere, path.join(project, "sess-l.jsonl"), "file")) {
    assert.deepEqual(filesOf(session).map((f) => f.worker), [null, "w1"]);
    assert.deepEqual(findSessions(projects, ["sess-l"]).missing, ["sess-l"]);
    assert.throws(() => filesOf(path.join(project, "sess-l.jsonl")), /no link/);
    assert.throws(() => readText(path.join(project, "sess-l.jsonl")), /no link/);
  } else t.diagnostic("this system gives the test no right to make a link to a file; the junctions above are held");
});

test("a_session_found_twice_or_not_at_all_is_said", (t) => {
  const projects = path.join(scratch(t), "projects");
  // The names of the folders of projects as each system gives them; the recount never derives one.
  for (const slug of ["C--work-invented", "-work-invented", "-Users-invented-work"]) put(path.join(projects, slug, "sess-1.jsonl"));
  put(path.join(projects, "-work-invented", "sess-2.jsonl"));
  put(path.join(projects, "-work-invented", "..jsonl"));
  const found = findSessions(projects, ["sess-2", "sess-1", "sess-3", "sess-2", "../-work-invented/sess-2", "."]);
  assert.deepEqual(found, {
    found: [path.join(projects, "-work-invented", "sess-2.jsonl")],
    missing: ["sess-3", "../-work-invented/sess-2", "."],
    twice: ["sess-1"],
  });
  assert.deepEqual(findSessions(path.join(projects, "absent"), ["sess-2"]), { found: [], missing: ["sess-2"], twice: [] });

  // The folder of the projects on each system: the configuration folder, or `.claude` in the home.
  assert.equal(projectsOf({}, "C:\\Users\\invented", path.win32), "C:\\Users\\invented\\.claude\\projects");
  assert.equal(projectsOf({ CLAUDE_CONFIG_DIR: "D:\\invented\\config" }, "C:\\Users\\invented", path.win32), "D:\\invented\\config\\projects");
  assert.equal(projectsOf({}, "/home/invented", path.posix), "/home/invented/.claude/projects");
  assert.equal(projectsOf({}, "/Users/invented", path.posix), "/Users/invented/.claude/projects");
  assert.equal(projectsOf({ CLAUDE_CONFIG_DIR: "/opt/invented" }, "/home/invented", path.posix), "/opt/invented/projects");
  assert.equal(projectsOf({ CLAUDE_CONFIG_DIR: "" }, "/home/invented", path.posix), "/home/invented/.claude/projects");
});

test("a_request_in_two_files_counts_once_in_the_earlier_file", () => {
  const later = { file: { path: "later.jsonl", kind: "session", session: "sess-b", worker: null }, text: file(user("2030-01-09T10:00:00.000Z"), assistant({ request: "both", time: "2030-01-09T10:00:05.000Z" }), assistant({ request: "own" })) };
  const earlier = { file: { path: "earlier.jsonl", kind: "worker", session: "sess-b", worker: "w1" }, text: file(user("2030-01-09T09:00:00.000Z"), assistant({ request: "both", time: "2030-01-09T11:00:00.000Z" })) };
  const run = recount([later, earlier], KIT);
  assert.deepEqual(run.files.map((f) => [f.file.path, f.amounts.requests]), [
    ["earlier.jsonl", 1],
    ["later.jsonl", 1],
  ]);
  assert.deepEqual(run.requests.map((r) => [r.id, r.file]), [
    ["both", "earlier.jsonl"],
    ["own", "later.jsonl"],
  ]);
  assert.equal(run.setAside.duplicates, 1);
  assert.equal(run.total.requests, 2);
});

test("the_invented_run_recounts_to_its_expected_totals", () => {
  const projects = path.join(HERE, "fixtures", "projects");
  const found = findSessions(projects, ["sess-a"]);
  assert.deepEqual([found.missing, found.twice], [[], []]);
  const project = path.dirname(found.found[0]);
  const run = recount(readAll(filesOf(found.found[0])), KIT);
  assert.equal(run.total.requests, EXPECTED.requests);
  assert.equal(run.setAside.synthetic, EXPECTED.set_aside.synthetic);
  assert.deepEqual(run.setAside.copied, EXPECTED.set_aside.copied);
  assert.deepEqual(
    Object.fromEntries(run.files.map((f) => [path.relative(project, f.file.path).split(path.sep).join("/"), { requests: f.amounts.requests, micros: Number(f.amounts.micros) }])),
    EXPECTED.files,
  );
  const tokens = run.total.tokens;
  assert.deepEqual({ input: tokens.input, output: tokens.output, cache_read: tokens.cacheRead, cache_write: tokens.cacheWrite }, EXPECTED.tokens);
  assert.deepEqual(Object.fromEntries(Object.entries(run.total.byClass).map(([cls, part]) => [cls, Number(part / PER_MICRO)])), EXPECTED.by_class_micros);
  assert.equal(run.total.micros, BigInt(EXPECTED.micros));
  assert.deepEqual([...run.byModel.keys()], ["fake-model"]);
  assert.equal(run.total.unpriced, 0);
});

test("a_recorded_transcript_of_the_adapter_recounts_without_an_unknown_shape", () => {
  const recorded = fs
    .readdirSync(RECORDED, { recursive: true })
    .map(String)
    .filter((name) => name.endsWith(`transcript${ENDING}`))
    .sort();
  assert.ok(recorded.length > 0);
  for (const name of recorded) {
    const text = fs.readFileSync(path.join(RECORDED, name), "utf8");
    const read = readFile(text, name, SHIPPED.conditionNames);
    const c = read.counts;
    assert.ok(read.requests.length > 0, name);
    assert.deepEqual([c.notJson, c.partial, c.withoutId, c.withoutTime, c.badUsage], [0, 0, 0, 0, 0], name);
    assert.equal(Object.values(c.byType).reduce((a, b) => a + b, 0), c.lines, name);
    assert.equal(c.withoutUsage + c.synthetic + c.errors + c.copied + c.requestLines, c.byType.assistant ?? 0, name);
    for (const request of read.requests) {
      assert.ok(SHIPPED.models.has(request.model), `${name}: ${request.model}`);
      assert.deepEqual([request.linesDiffer, request.iterationsDiffer, request.splitDiffers], [false, false, false], `${name}: ${request.id}`);
    }
    const run = recount([{ file: { path: name, kind: "session", session: read.of.session ?? "", worker: null }, text }], SHIPPED);
    assert.equal(run.total.requests, read.requests.length, name);
    for (const priced of run.priced.values()) if (!priced.known) assert.ok(UNKNOWN.includes(priced.why), name);
  }
});

test("a_transcript_is_read_for_the_conditions_that_the_table_names_and_no_other_field", () => {
  const usage = { input_tokens: 10, output_tokens: 1, service_tier: "standard", speed: "standard", inference_geo: "elsewhere", fallback_credit: "none" };
  const line = JSON.stringify({ type: "assistant", timestamp: "2030-01-09T12:00:00.000Z", sessionId: "sess-a", requestId: "req-1", message: { model: "claude-haiku-5-5", usage } });
  const [request] = readFile(`${line}\n`, "sess-a.jsonl", SHIPPED.conditionNames).requests;
  assert.deepEqual(request.conditions, { inference_geo: "elsewhere", service_tier: "standard", speed: "standard" });
  // A setting that the table neither prices nor names neutral makes the cost of the request unknown.
  const run = recount([{ file: { path: "sess-a.jsonl", kind: "session", session: "sess-a", worker: null }, text: `${line}\n` }], SHIPPED);
  assert.deepEqual(run.priced.get("req-1"), { known: false, why: "unknown_condition", cls: "input" });
});

test("a_condition_that_the_api_documents_as_nullable_given_as_null_reads_as_the_default", () => {
  const line = (request, more) => JSON.stringify({ type: "assistant", timestamp: "2030-01-09T12:00:00.000Z", sessionId: "sess-a", requestId: request, message: { model: "claude-haiku-5-5", usage: { input_tokens: 10, output_tokens: 1, ...more } } });
  const text = file(
    line("req-plain", {}),
    line("req-tier", { service_tier: null }),
    line("req-speed", { speed: null }),
    line("req-geo", { inference_geo: null }),
    line("req-all", { service_tier: null, speed: null, inference_geo: null }),
    // A setting of the wrong type is still no text, and is set aside and counted.
    line("req-number", { service_tier: 5 }),
    line("req-list", { speed: ["fast"] }),
  );
  const read = readFile(text, "sess-a.jsonl", SHIPPED.conditionNames);
  assert.deepEqual(
    read.requests.map((r) => [r.id, r.conditions]),
    [
      ["req-plain", {}],
      ["req-tier", {}],
      ["req-speed", {}],
      ["req-geo", {}],
      ["req-all", {}],
    ],
  );
  assert.equal(read.counts.badCondition, 2);
  const run = recount([{ file: { path: "sess-a.jsonl", kind: "session", session: "sess-a", worker: null }, text }], SHIPPED);
  const plain = /** @type {{ known: boolean, micros: bigint }} */ (run.priced.get("req-plain"));
  assert.equal(plain.known, true);
  for (const id of ["req-tier", "req-speed", "req-geo", "req-all"]) assert.deepEqual(run.priced.get(id), plain, id);
  assert.deepEqual([run.total.requests, run.total.unpriced, run.total.micros], [5, 0, 5n * plain.micros]);
  assert.equal(run.setAside.badCondition, 2);
  // A name that a person's table adds, which the API does not document as nullable, given as null is
  // still set aside: only the API's word makes a null the default.
  const own = readFile(file(line("req-own", { fallback_credit: null })), "sess-a.jsonl", new Set(["fallback_credit"]));
  assert.deepEqual([own.requests.length, own.counts.badCondition], [0, 1]);
});

test("a_count_of_a_use_given_as_null_is_a_use_that_nobody_counted", () => {
  const usage = { input_tokens: 10, output_tokens: 1, server_tool_use: { web_search_requests: null, web_fetch_requests: 0 } };
  const line = JSON.stringify({ type: "assistant", timestamp: "2030-01-09T12:00:00.000Z", sessionId: "sess-a", requestId: "req-1", message: { model: "fake-model", usage } });
  const run = recount([{ file: { path: "sess-a.jsonl", kind: "session", session: "sess-a", worker: null }, text: `${line}\n` }], KIT);
  assert.deepEqual([run.requests[0].usesUnreported, run.requests[0].uses], [true, {}]);
  assert.deepEqual(run.priced.get("req-1"), { known: false, why: "uses_unreported", cls: null });
  assert.equal(run.total.unpriced, 1);
});

test("uses_that_the_api_documents_as_nullable_given_as_null_read_as_absent", () => {
  const line = (request, more) => JSON.stringify({ type: "assistant", timestamp: "2030-01-09T12:00:00.000Z", sessionId: "sess-a", requestId: request, message: { model: "claude-haiku-5-5", usage: { input_tokens: 1000, output_tokens: 100, ...more } } });
  const text = file(
    line("req-absent", {}),
    line("req-null", { server_tool_use: null }),
    line("req-counted", { server_tool_use: { web_search_requests: 2, web_fetch_requests: 0 } }),
    // A null count inside the uses is a use that nobody counted, and no known cost rests on it.
    line("req-null-count", { server_tool_use: { web_search_requests: null } }),
  );
  const read = readFile(text, "sess-a.jsonl", SHIPPED.conditionNames);
  assert.deepEqual(
    read.requests.map((r) => [r.id, r.uses, r.usesUnreported]),
    [
      ["req-absent", {}, false],
      ["req-null", {}, false],
      ["req-counted", { web_search_requests: 2 }, false],
      ["req-null-count", {}, true],
    ],
  );
  assert.deepEqual([read.counts.badUses, read.counts.badUsage, read.counts.requestLines], [0, 0, 4]);
  const run = recount([{ file: { path: "sess-a.jsonl", kind: "session", session: "sess-a", worker: null }, text }], SHIPPED);
  // A thousand tokens in and a hundred out of the shipped Haiku, at ten and fifty cents a million: 150
  // micro-dollars.
  const absent = run.priced.get("req-absent");
  assert.deepEqual(absent && [absent.known, absent.known && absent.micros], [true, 150n]);
  // Given as null, the uses are the field left out: the same price, with no fee of a search or a fetch.
  assert.deepEqual(run.priced.get("req-null"), absent);
  // Two searches at ten dollars a thousand add 20,000 micro-dollars.
  const counted = run.priced.get("req-counted");
  assert.deepEqual(counted && [counted.known, counted.known && counted.micros], [true, 20_150n]);
  assert.deepEqual(run.priced.get("req-null-count"), { known: false, why: "uses_unreported", cls: null });
  assert.deepEqual([run.total.requests, run.total.unpriced, run.total.micros], [4, 1, 150n + 150n + 20_150n]);
  // A request whose lines give the uses once as null and once not at all states one usage.
  const both = recount([{ file: { path: "sess-a.jsonl", kind: "session", session: "sess-a", worker: null }, text: file(line("req-1", { server_tool_use: null }), line("req-1", {})) }], SHIPPED);
  assert.deepEqual([both.requests[0].linesDiffer, both.requests[0].usesUnreported, both.total.unpriced], [false, false, 0]);
});

test("the_recount_keeps_the_versions_folders_and_branches_that_its_lines_name", () => {
  const line = (more) => JSON.stringify({ type: "user", timestamp: "2030-01-09T12:00:00.000Z", sessionId: "sess-a", ...more });
  const text = [line({ version: "9.9.9", cwd: "/work/invented", gitBranch: "invented-branch" }), line({ version: "9.9.8", cwd: "/work/invented" })].map((l) => `${l}\n`).join("");
  const run = recount([{ file: { path: "sess-a.jsonl", kind: "session", session: "sess-a", worker: null }, text }], KIT);
  assert.deepEqual(run.seen, { versions: ["9.9.8", "9.9.9"], folders: ["/work/invented"], branches: ["invented-branch"] });
});
