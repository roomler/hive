// The strip of the generations of an agent, from the tree of ep-7 as the mock answered it and from
// sessions made in the test: a segment per generation as wide as its share of the time, the latest
// twelve drawn and the rest counted, no segment under the least, the shares adding up to a million,
// and the same said in words.

import assert from "node:assert/strict";
import { test } from "node:test";

import type { SessionView } from "../../src/api/generated.ts";
import { SEGMENT_LEAST, sharesOf, STRIP_MOST, stripOf, WHOLE } from "../../src/tabs/graph/model/strip.ts";
import { ep7, seeded } from "./trees.ts";

const MINUTE = 60_000;

/** The agent of ep-7 named `name`, and the tree. */
function agentOf(name: string) {
  const tree = ep7();
  return { tree, agent: tree.agents.find((one) => one.agent.name === name)!.agent.id };
}

/** `count` sessions of one agent made from a session of ep-7, each `minutes[i]` long from 09:00,
 * the last live where `live` is set. */
function sessionsOf(minutes: readonly number[], live: boolean): SessionView[] {
  const { tree, agent } = agentOf("finish");
  const model = tree.sessions.find((one) => one.session.agent === agent)!;
  let at = Date.parse("2030-01-07T09:00:00Z");
  return minutes.map((length, i) => {
    const start = at;
    at += length * MINUTE;
    const end = live && i === minutes.length - 1 ? null : { ...model.session.end!, at: new Date(at).toISOString() };
    return { ...model, session: { ...model.session, id: `s${i + 1}`, generation: i + 1, started_at: new Date(start).toISOString(), end, rotation: i === 0 ? null : "context" } };
  });
}

test("the segments of finish in ep-7 are ten and add up to a million", () => {
  const { tree, agent } = agentOf("finish");
  const strip = stripOf(tree.sessions, agent, tree.run.run.end?.at ?? tree.run.run.started_at)!;
  assert.deepEqual(
    strip.segments.map((one) => one.generation),
    [1, 2, 3, 4, 5, 6, 7, 8, 9, 10],
  );
  assert.equal(
    strip.segments.reduce((sum, one) => sum + one.share, 0),
    WHOLE,
  );
  // Nine sessions of 16 minutes and a last of 17.
  assert.equal(strip.segments[0]!.share, Math.round((16 / 161) * WHOLE));
  assert.ok(strip.segments[9]!.share > strip.segments[0]!.share);
  assert.equal(strip.segments[0]!.rotation, null);
  assert.ok(strip.segments.slice(1).every((one) => one.rotation === "context"));
  assert.ok(strip.segments.every((one) => !one.live));
  assert.equal(strip.left, 0);
  assert.equal(strip.said, "g10 of 10, 9 rotations");
});

test("an agent of one session has no strip", () => {
  const { tree, agent } = agentOf("coordinator");
  assert.equal(stripOf(tree.sessions, agent, tree.run.run.started_at), null);
  assert.equal(stripOf([], agent, tree.run.run.started_at), null);
});

test("a live session spans to the time of the answer, and is marked live", () => {
  const sessions = sessionsOf([30, 0], true);
  const early = stripOf(sessions, sessions[0]!.session.agent, "2030-01-07T09:40:00Z")!;
  const late = stripOf(sessions, sessions[0]!.session.agent, "2030-01-07T10:20:00Z")!;
  assert.deepEqual(
    early.segments.map((one) => one.share),
    [750_000, 250_000],
  );
  assert.deepEqual(
    late.segments.map((one) => one.share),
    [375_000, 625_000],
  );
  assert.deepEqual(
    late.segments.map((one) => one.live),
    [false, true],
  );
  assert.equal(late.said, "g2 of 2, 1 rotation");
});

test("of more generations than the strip holds, the latest are drawn and the rest counted", () => {
  const sessions = sessionsOf(
    Array.from({ length: STRIP_MOST + 3 }, () => 10),
    false,
  );
  const strip = stripOf(sessions, sessions[0]!.session.agent, "2030-01-08T00:00:00Z")!;
  assert.equal(strip.segments.length, STRIP_MOST);
  assert.equal(strip.segments[0]!.generation, 4);
  assert.equal(strip.left, 3);
  assert.equal(strip.said, `g${STRIP_MOST + 3} of ${STRIP_MOST + 3}, ${STRIP_MOST + 2} rotations`);
});

test("no segment is narrower than the least, and the shares are whole and add up to a million", () => {
  const draw = seeded(18);
  for (let round = 0; round < 500; round += 1) {
    const count = 1 + Math.floor(draw() * STRIP_MOST);
    const spans = Array.from({ length: count }, () => (draw() < 0.2 ? 0 : Math.floor(draw() ** 4 * 10 * 3_600_000)));
    const shares = sharesOf(spans);
    assert.equal(shares.length, count);
    assert.equal(
      shares.reduce((sum, one) => sum + one, 0),
      WHOLE,
      `the shares of ${spans.join(", ")}`,
    );
    assert.ok(
      shares.every((one) => Number.isInteger(one) && one >= SEGMENT_LEAST),
      `the shares of ${spans.join(", ")}`,
    );
    // A longer span never has the smaller share.
    for (let i = 0; i < count; i += 1) {
      for (let j = 0; j < count; j += 1) {
        if (spans[i]! > spans[j]!) assert.ok(shares[i]! >= shares[j]! - 1, `the shares of ${spans.join(", ")}`);
      }
    }
  }
});
