// Hive's side: the door, the client and its proof, the pages of the log, and a request from its event.

import { test } from "node:test";
import assert from "node:assert/strict";
import fs from "node:fs";
import os from "node:os";
import path from "node:path";
import { API_FILE, CODES, COMPLETED, NotAnswered, PAGE, client, doorOf, homeOf, requestOf, sideOf } from "./hive.mjs";
import { KEY, TOKEN, standIn } from "./standin.mjs";

/** A temporary home that the test removes. */
function withHome(f) {
  const home = fs.mkdtempSync(path.join(os.tmpdir(), "recount-home-"));
  return Promise.resolve(f(home)).finally(() => fs.rmSync(home, { recursive: true, force: true }));
}

/** An event of a request, as the log holds it. */
const completed = (id, harness, more = {}) => ({
  id,
  at: "2030-01-09T10:00:00.000Z",
  source: "transcript_import",
  agent: "agent-a",
  session: "session-a",
  kind: COMPLETED,
  data: { harness_id: harness, model: "fake-model", tokens: { input: 1, output: 2, cache_read: 3, cache_write: [{ lifetime: 300000, tokens: 4 }] }, billing: { conditions: [{ name: "speed", setting: "standard" }], uses: [] } },
  ...more,
});

test("the_home_is_hive_home_or_dot_hive_in_the_user_s_folder", () => {
  assert.equal(homeOf({ HIVE_HOME: "/srv/invented" }, "/home/invented", path.posix), "/srv/invented");
  assert.equal(homeOf({}, "/home/invented", path.posix), "/home/invented/.hive");
  assert.equal(homeOf({ HIVE_HOME: "" }, "C:\\Users\\invented", path.win32), "C:\\Users\\invented\\.hive");
});

test("the_door_is_taken_only_from_a_plain_file_of_the_user_and_never_a_link", () =>
  withHome((home) => {
    const file = path.join(home, API_FILE);
    const own = { uid: null };
    assert.equal(doorOf(home, own), null, "no file");
    fs.writeFileSync(file, JSON.stringify({ api: 1, port: 47011, token: TOKEN, proof: KEY }));
    assert.deepEqual(doorOf(home, own), { port: 47011, token: TOKEN, proof: KEY });
    // On a system with file modes, a file of another user, or one that others may write, is none.
    const stat = fs.statSync(file);
    assert.equal(doorOf(home, { uid: stat.uid + 1 }), null);
    if (process.platform !== "win32") {
      assert.ok(doorOf(home, { uid: stat.uid }));
      fs.chmodSync(file, 0o622);
      assert.equal(doorOf(home, { uid: stat.uid }), null);
      fs.chmodSync(file, 0o600);
    }
    // A file that does not read as a door is none.
    for (const wrong of [{ port: 0, token: TOKEN, proof: KEY }, { port: 47011, token: "", proof: KEY }, { port: 47011, token: TOKEN, proof: "ABC" }]) {
      fs.writeFileSync(file, JSON.stringify(wrong));
      assert.equal(doorOf(home, own), null, JSON.stringify(wrong));
    }
    // A link is none, wherever it leads, where the system lets the test make one.
    const real = path.join(home, "real.json");
    fs.writeFileSync(real, JSON.stringify({ api: 1, port: 47011, token: TOKEN, proof: KEY }));
    fs.rmSync(file);
    try {
      fs.symlinkSync(real, file);
    } catch {
      return;
    }
    assert.equal(doorOf(home, own), null);
  }));

test("every_request_goes_to_loopback_with_the_token_a_fresh_nonce_and_takes_only_a_proven_answer", async () => {
  const server = await standIn((route) => (route === "/v1/installation" ? { body: { build: "0.0.0" } } : undefined));
  try {
    const get = client({ port: server.port, token: TOKEN, proof: KEY });
    assert.deepEqual(await get("/v1/installation"), { build: "0.0.0" });
    await get("/v1/installation");
    const [first, second] = server.asked;
    assert.equal(first.headers.host, `127.0.0.1:${server.port}`);
    assert.equal(first.headers.authorization, `Bearer ${TOKEN}`);
    assert.match(String(first.headers["hive-nonce"]), /^[0-9a-f]{32}$/);
    assert.notEqual(first.headers["hive-nonce"], second.headers["hive-nonce"]);
    // An answer that is no success says its status.
    await assert.rejects(get("/v1/nothing"), (error) => error instanceof NotAnswered && error.status === 404);
  } finally {
    await server.close();
  }
  // A server that does not know the key of the file is not the daemon of the home.
  const other = await standIn(() => ({ body: {} }), { key: "f".repeat(64) });
  try {
    await assert.rejects(client({ port: other.port, token: TOKEN, proof: KEY })("/v1/installation"), /no proof of the daemon/);
  } finally {
    await other.close();
  }
});

test("the_events_are_read_page_by_page_to_the_end_each_id_at_its_last_change", async () => {
  const pages = [
    { items: [{ state: "read", cursor: "c1", again: false, event: completed("e1", "r1") }, { state: "read", cursor: "c2", again: false, event: completed("e2", "r2") }], next: "c2" },
    { items: [{ state: "unread", cursor: "c3", again: false, unread: {} }, { state: "read", cursor: "c4", again: true, event: completed("e1", "r1", { agent: "agent-b" }) }], next: "c4" },
    { items: [{ state: "left", cursor: "c5", again: true, id: "e2" }, { state: "read", cursor: "c6", again: false, event: { id: "e3", kind: COMPLETED, data: {} } }], next: null },
  ];
  const tree = { run: { run: { id: "11111111-2222-4333-8444-555555555555", name: "invented-run", end: null } }, agents: [], sessions: [] };
  const server = await standIn((route, query) => {
    if (route === "/v1/runs") return { body: { items: [{ run: tree.run.run }] } };
    if (route === `/v1/runs/${tree.run.run.id}/tree`) return { body: { item: tree } };
    if (route === "/v1/cost") return { body: { rows: [], total: {} } };
    if (route === "/v1/installation") return { body: { build: "0.0.0" } };
    if (route === "/v1/events") return { body: pages[{ undefined: 0, c2: 1, c4: 2 }[query.after]] };
    return undefined;
  });
  try {
    const side = await sideOf(client({ port: server.port, token: TOKEN, proof: KEY }), "invented-run");
    assert.deepEqual(
      side.requests.map((r) => [r.event, r.id, r.agent]),
      [["e1", "r1", "agent-b"]],
    );
    assert.equal(side.unread, 2, "the unread item, and the event that reads as no request");
    assert.equal(side.build, "0.0.0");
    const events = server.asked.filter((a) => a.route === "/v1/events");
    assert.deepEqual(
      events.map((a) => a.query.after ?? null),
      [null, "c2", "c4"],
    );
    assert.ok(events.every((a) => a.query.run === tree.run.run.id && a.query.kind === COMPLETED && a.query.limit === String(PAGE)));
    assert.deepEqual(server.asked.find((a) => a.route === "/v1/cost").query, { run: tree.run.run.id, by: "agent,model" });
  } finally {
    await server.close();
  }
});

test("a_page_of_the_log_without_items_is_refused_and_never_read_as_an_empty_page", async () => {
  const tree = { run: { run: { id: "11111111-2222-4333-8444-555555555555", name: "invented-run", end: null } }, agents: [], sessions: [] };
  const server = await standIn((route) => {
    if (route === `/v1/runs/${tree.run.run.id}/tree`) return { body: { item: tree } };
    if (route === "/v1/cost") return { body: { rows: [], total: {} } };
    if (route === "/v1/installation") return { body: { build: "0.0.0" } };
    if (route === "/v1/events") return { body: { next: null } };
    return undefined;
  });
  try {
    await assert.rejects(sideOf(client({ port: server.port, token: TOKEN, proof: KEY }), tree.run.run.id), (error) => error instanceof NotAnswered && error.route === "/v1/events" && error.why === "the page holds no items");
  } finally {
    await server.close();
  }
});

test("a_refusal_is_said_by_a_code_that_the_api_document_names_or_as_unknown", async () => {
  // Each code that is said is one of `ErrorCode` of the document.
  const document = JSON.parse(fs.readFileSync(new URL("../../crates/hive-api/openapi.json", import.meta.url), "utf8"));
  const named = new Set(document.components.schemas.ErrorCode.oneOf.map((/** @type {{ const: string }} */ one) => one.const));
  for (const code of CODES) assert.ok(named.has(code), code);
  const answers = {
    "/v1/a": { status: 404, body: { error: "not_found", message: "No such thing." } },
    "/v1/b": { status: 400, body: { error: "invented-code", message: "invented" } },
    "/v1/c": { status: 404, body: { code: "not_found" } },
    "/v1/d": { status: 500, body: "invented text" },
  };
  const server = await standIn((route) => answers[route]);
  try {
    const get = client({ port: server.port, token: TOKEN, proof: KEY });
    const why = (route) => get(route).then(() => "answered", (error) => error.why);
    assert.equal(await why("/v1/a"), "answered 404 not_found");
    assert.equal(await why("/v1/b"), "answered 400 unknown");
    assert.equal(await why("/v1/c"), "answered 404 unknown", "the code is the member error of the body, as the document gives it");
    assert.equal(await why("/v1/d"), "answered 500 unknown");
  } finally {
    await server.close();
  }
});

test("an_event_that_is_no_request_reads_as_none", () => {
  const r = requestOf(completed("e1", "r1"));
  assert.deepEqual(r && [r.id, r.tokens, r.conditions, r.uses, r.usesUnreported], ["r1", { input: 1, output: 2, cacheRead: 3, cacheWrite: { 300000: 4 } }, [{ name: "speed", setting: "standard" }], {}, false]);
  const unreported = completed("e2", "r2");
  unreported.data.billing = { conditions: [], uses: [{ unit: "web_search_requests", count: 2 }], uses_unreported: true };
  assert.deepEqual(requestOf(unreported) && [requestOf(unreported).uses, requestOf(unreported).usesUnreported], [{ web_search_requests: 2 }, true]);
  assert.equal(requestOf({ ...completed("e3", "r3"), kind: "model_request.failed" }), null);
  const bad = completed("e4", "r4");
  bad.data.tokens.input = -1;
  assert.equal(requestOf(bad), null);
  assert.equal(requestOf(null), null);
});
