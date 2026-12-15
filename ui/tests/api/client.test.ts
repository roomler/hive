// The client of the API, against a sender whose answers the test writes: what every request
// carries, how a target is written, and what an answer that is no success becomes.

import assert from "node:assert/strict";
import { test } from "node:test";

import { Api, type Holder, Refused, type Send, target, Unreached } from "../../src/api/client.ts";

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
