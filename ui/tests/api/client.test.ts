// The client of the API, against a sender whose answers the test writes: what every request
// carries, how a target is written, what an answer that is no success becomes, and how a command is
// sent.

import assert from "node:assert/strict";
import { readFileSync } from "node:fs";
import { test } from "node:test";

import { browserId, commandId } from "../../src/api/command.ts";
import { Api, type Holder, Refused, type Send, target, Unreached } from "../../src/api/client.ts";
import type { LaunchBody, PromptBody } from "../../src/api/generated.ts";
import { Press } from "../../src/api/press.ts";

interface Sent {
  target: string;
  init: RequestInit;
}

function answer(status: number, body: unknown): Response {
  return new Response(JSON.stringify(body), { status, headers: { "Content-Type": "application/json" } });
}

/** A client whose every request is recorded and answered by `reply`. */
function client(reply: (target: string) => Response, token: string | null = "t1"): { api: Api; sent: Sent[]; refused: string[] } {
  const sent: Sent[] = [];
  const refused: string[] = [];
  const holder: Holder = { token: () => token, refused: (gone) => refused.push(gone) };
  const send: Send = async (target, init) => {
    sent.push({ target, init });
    return reply(target);
  };
  return { api: new Api(send, holder), sent, refused };
}

test("every request names no cookie, takes no cache, follows no redirect and names no referrer", async () => {
  const { api, sent } = client((target) => (target === "/v1/open" ? answer(200, { token: "t2" }) : answer(200, {})));
  await api.get("installation.get");
  await api.open("c1");
  await api.live({}, "s.9", new AbortController().signal);
  assert.equal(sent.length, 3);
  for (const { init } of sent) {
    assert.equal(init.credentials, "omit");
    assert.equal(init.cache, "no-store");
    assert.equal(init.redirect, "error");
    assert.equal(init.referrerPolicy, "no-referrer");
  }
});

test("the credential goes in Authorization alone, and the request that redeems a code carries none", async () => {
  const { api, sent } = client((target) => (target === "/v1/open" ? answer(200, { token: "t2" }) : answer(200, {})));
  await api.get("runs.tree", { values: { run: "r1" } });
  assert.equal(new Headers(sent[0]!.init.headers).get("Authorization"), "Bearer t1");
  assert.ok(!sent[0]!.target.includes("t1"), "the credential is in no address");
  assert.equal(await api.open("c1"), "t2");
  const redeem = sent[1]!;
  assert.equal(redeem.target, "/v1/open");
  assert.equal(redeem.init.method, "POST");
  assert.equal(new Headers(redeem.init.headers).get("Authorization"), null);
  assert.equal(redeem.init.body, JSON.stringify({ code: "c1" }), "the code is in the body of the one request that redeems it");
});

test("the stream of a conversation is asked as that of the events is, with the id of the last frame on a reconnect", async () => {
  const { api, sent } = client(() => answer(200, {}));
  const { signal } = new AbortController();
  await api.stream("transcripts.live", { values: { session: "s 1" }, query: { agent: "a1", after: "9.c" } }, null, signal);
  await api.stream("transcripts.live", { values: { session: "s 1" }, query: { agent: "a1" } }, "12.d", signal);
  assert.deepEqual(sent.map((one) => one.target), ["/v1/transcripts/s%201/live?agent=a1&after=9.c", "/v1/transcripts/s%201/live?agent=a1"]);
  assert.deepEqual(sent.map((one) => new Headers(one.init.headers).get("Last-Event-ID")), [null, "12.d"]);
  assert.ok(sent.every((one) => new Headers(one.init.headers).get("Authorization") === "Bearer t1" && one.init.signal === signal));
});

test("a reconnect of the stream names the id of the last frame taken", async () => {
  const { api, sent } = client(() => answer(200, {}));
  const signal = new AbortController().signal;
  await api.live({ after: "s.1" }, null, signal);
  await api.live({}, "s.7", signal);
  assert.equal(sent[0]!.target, "/v1/events/live?after=s.1");
  assert.equal(new Headers(sent[0]!.init.headers).get("Last-Event-ID"), null);
  assert.equal(new Headers(sent[1]!.init.headers).get("Last-Event-ID"), "s.7");
  assert.equal(sent[1]!.init.signal, signal);
});

test("a target fills the path and writes each list as one parameter of values each once", () => {
  assert.equal(target("/v1/runs/{run}/tree", { run: "a b/c" }), "/v1/runs/a%20b%2Fc/tree");
  assert.equal(target("/v1/cost", {}, { by: ["project", "day", "project"], project: ["p1", "p2"], ended: true }), "/v1/cost?by=project,day&project=p1,p2&ended=true");
  assert.equal(target("/v1/runs", {}, { limit: 50, next: undefined, name: null }), "/v1/runs?limit=50");
  assert.equal(target("/v1/runs", {}, { name: "a&b=c" }), "/v1/runs?name=a%26b%3Dc");
  assert.throws(() => target("/v1/runs/{run}/tree"), /needs run/);
});

test("an answer that is no success is Refused with its problem, and a refused credential is told to the holder", async () => {
  const problem = { error: "token_refused", message: "refused" };
  const { api, refused } = client(() => answer(401, problem));
  const error = await api.get("installation.get").catch((caught: unknown) => caught);
  assert.ok(error instanceof Refused);
  assert.equal(error.status, 401);
  assert.deepEqual(error.problem, problem);
  assert.equal(error.ended, true);
  assert.deepEqual(refused, ["t1"]);
});

test("a refusal that is not of the credential leaves it alone", async () => {
  for (const [status, error] of [
    [401, "code_refused"],
    [503, "busy"],
    [400, "bad_parameter"],
  ] as const) {
    const { api, refused } = client(() => answer(status, { error, message: "no" }));
    const caught = await api.get("runs.list").catch((caught: unknown) => caught);
    assert.ok(caught instanceof Refused && !caught.ended, error);
    assert.deepEqual(refused, [], error);
  }
  const { api, refused } = client(() => new Response("not json", { status: 502 }));
  const caught = await api.get("runs.list").catch((caught: unknown) => caught);
  assert.ok(caught instanceof Refused && caught.problem === null && !caught.ended);
  assert.deepEqual(refused, []);
});

test("a request that does not reach the daemon, or whose answer does not read, is Unreached", async () => {
  const thrown: Send = async () => {
    throw new TypeError("network");
  };
  const holder: Holder = { token: () => "t1" };
  await assert.rejects(new Api(thrown, holder).get("installation.get"), Unreached);
  const { api } = client(() => new Response("{", { status: 200 }));
  await assert.rejects(api.get("installation.get"), Unreached);
});

/** The form of the id of a command: the contract's `COMMAND_PATTERN`, and the variant of a UUID, which
 * the pattern leaves open. */
const ID = /^[0-9a-f]{8}-[0-9a-f]{4}-7[0-9a-f]{3}-[89ab][0-9a-f]{3}-[0-9a-f]{12}$/;

/** What the daemon answers to a command that it took. */
const TAKEN = { command: "c", event: "e", cursor: "m1.ab.9" };

/** The id of the command that a request carries. */
function idOf(sent: Sent): string | null {
  return new Headers(sent.init.headers).get("Hive-Command");
}

test("a command is a POST with the credential and an id of its own, and a 202 reads as what the daemon took", async () => {
  const { api, sent } = client(() => answer(202, TAKEN));
  assert.deepEqual(await api.command(new Press("a control of a test"), "sessions.stop", { session: "s1" }), TAKEN);
  await api.command(new Press("a control of a test"), "inbox.defer", { item: "i1" }, { until: "2030-01-04T11:00:00.000Z" });
  const [stop, defer] = sent;
  assert.ok(stop !== undefined && defer !== undefined && sent.length === 2);
  assert.equal(stop.target, "/v1/sessions/s1/stop");
  assert.equal(stop.init.method, "POST");
  assert.equal(stop.init.credentials, "omit");
  assert.equal(new Headers(stop.init.headers).get("Authorization"), "Bearer t1");
  assert.equal(stop.init.body, undefined, "a command with no body sends none");
  assert.equal(defer.target, "/v1/inbox/i1/defer");
  assert.equal(defer.init.body, JSON.stringify({ until: "2030-01-04T11:00:00.000Z" }));
  assert.equal(new Headers(defer.init.headers).get("Content-Type"), "application/json");
  assert.match(idOf(stop) ?? "", ID);
  assert.match(idOf(defer) ?? "", ID);
  assert.notEqual(idOf(stop), idOf(defer), "two commands share an id");
});

/** The request of the example of a route, as the contract is held to it. */
function example(route: string): { method: string; target: string; body: unknown } {
  return JSON.parse(readFileSync(new URL(`../../../crates/hive-testkit/src/mock_api/examples/${route}.json`, import.meta.url), "utf8")).request;
}

test("a launch, a prompt and the event that a launch became are asked as the examples of the contract ask them", async () => {
  const { api, sent } = client(() => answer(202, TAKEN));
  const [launch, prompt, event] = [example("sessions.launch"), example("sessions.prompt"), example("events.get")];
  const id = (target: string, after: string): string => target.slice(target.indexOf(after) + after.length).split("/")[0]!;
  await api.command(new Press("a control of a test"), "sessions.launch", {}, launch.body as LaunchBody);
  await api.command(new Press("a control of a test"), "sessions.prompt", { session: id(prompt.target, "/v1/sessions/") }, prompt.body as PromptBody);
  await api.get("events.get", { values: { event: id(event.target, "/v1/events/") } });
  assert.deepEqual(
    sent.map(({ target, init }) => ({ method: init.method, target, body: init.body === undefined ? null : JSON.parse(String(init.body)) })),
    [launch, prompt, event].map(({ method, target, body }) => ({ method, target, body: body ?? null })),
  );
  assert.ok(idOf(sent[0]!) !== idOf(sent[1]!) && ID.test(idOf(sent[0]!) ?? "") && idOf(sent[2]!) === null, "each command has an id of its own, and a read has none");
});

test("one press sends one command: a second one is thrown before anything is sent", async () => {
  const { api, sent } = client(() => answer(202, TAKEN));
  const press = new Press("a control of a test");
  await api.command(press, "sessions.stop", { session: "s1" });
  await assert.rejects(api.command(press, "sessions.stop", { session: "s2" }), /the press on "a control of a test" sent a command before/);
  assert.deepEqual(sent.map((one) => one.target), ["/v1/sessions/s1/stop"]);
  const late = new Press("a control of a test");
  late.end();
  await assert.rejects(api.command(late, "sessions.stop", { session: "s3" }), /its turn is over/);
  assert.equal(sent.length, 1);
});

test("a conflict and a refusal of a command are Refused with their problem, and are not sent again", async () => {
  for (const [status, error] of [
    [409, "command_conflict"],
    [422, "command_refused"],
    [501, "not_built"],
  ] as const) {
    const { api, sent } = client(() => answer(status, { error, message: "no" }));
    const caught = await api.command(new Press("a control of a test"), "sessions.interrupt", { session: "s1" }).catch((caught: unknown) => caught);
    assert.ok(caught instanceof Refused, error);
    assert.equal(caught.status, status);
    assert.equal(caught.problem?.error, error);
    assert.equal(caught.again, false, "no send before it");
    assert.equal(sent.length, 1, error);
  }
});

test("a command whose answer did not come is sent once more under its id, and twice at most", async () => {
  /** What becomes of each send: no connection, an answer cut in its middle, a 404, or a 202. */
  const sends = async (...ends: ("broke" | "cut" | "gone" | "taken")[]): Promise<{ sent: Sent[]; came: unknown }> => {
    const sent: Sent[] = [];
    const send: Send = async (target, init) => {
      sent.push({ target, init });
      const end = ends[sent.length - 1];
      if (end === "broke") throw new TypeError("network");
      if (end === "gone") return answer(404, { error: "not_found", message: "no such session" });
      return end === "cut" ? new Response("{", { status: 202 }) : answer(202, TAKEN);
    };
    const came = await new Api(send, { token: () => "t1" }).command(new Press("a control of a test"), "inbox.defer", { item: "i1" }, { until: "2030-01-04T11:00:00.000Z" }).catch((caught: unknown) => caught);
    return { sent, came };
  };
  for (const first of ["broke", "cut"] as const) {
    const { sent, came } = await sends(first, "taken");
    assert.deepEqual(came, TAKEN, first);
    assert.equal(sent.length, 2, first);
    const [one, again] = sent.map((each) => ({ id: idOf(each), method: each.init.method, target: each.target, body: each.init.body }));
    assert.match(one!.id ?? "", ID);
    assert.equal(one!.body, JSON.stringify({ until: "2030-01-04T11:00:00.000Z" }));
    assert.deepEqual(again, one, "the second send is the same command, with its path and its body");
  }
  for (const first of ["broke", "cut"] as const) {
    const { sent, came } = await sends(first, "gone", "taken");
    assert.ok(came instanceof Refused, first);
    assert.deepEqual([came.status, came.problem?.error, came.message, came.again], [404, "not_found", "no such session", true], "the first send may have been taken");
    assert.equal(sent.length, 2, first);
  }
  const { sent, came } = await sends("broke", "broke", "taken");
  assert.ok(came instanceof Unreached);
  assert.equal(sent.length, 2);
});

test("a command that the page gave up while its first send hung is sent no second time, and a late answer of it still comes", async () => {
  for (const [end, sends] of [["broke", 1], ["cut", 1], ["taken", 1], ["broke and not given up", 2]] as const) {
    const sent: Sent[] = [];
    let ends = (): void => {};
    const send: Send = (target, init) => {
      sent.push({ target, init });
      if (sent.length > 1) return Promise.resolve(answer(202, TAKEN));
      return new Promise((done, breaks) => {
        ends = () => (end === "taken" ? done(answer(202, TAKEN)) : end === "cut" ? done(new Response("{", { status: 202 })) : breaks(new TypeError("network")));
      });
    };
    const press = new Press("a control of a test");
    const came = new Api(send, { token: () => "t1" }).command(press, "sessions.stop", { session: "s1" }).catch((caught: unknown) => caught);
    if (sends === 1) press.giveUp();
    assert.equal(sent.length, 1, "it is not broken off");
    ends();
    if (end === "broke" || end === "cut") assert.ok((await came) instanceof Unreached, end);
    else assert.deepEqual(await came, TAKEN, end);
    assert.equal(sent.length, sends, end);
  }
});

test("the id of a command is a UUID of version 7 of its time and its random bytes", () => {
  assert.equal(commandId(0x019af4638f9b, new Uint8Array(10).fill(0xff)), "019af463-8f9b-7fff-bfff-ffffffffffff");
  assert.equal(commandId(1, new Uint8Array(10)), "00000000-0001-7000-8000-000000000000");
  assert.throws(() => commandId(1, new Uint8Array(9)), /random bytes/);
  const ids = new Set(Array.from({ length: 100 }, browserId));
  assert.equal(ids.size, 100);
  for (const id of ids) assert.match(id, ID);
});
