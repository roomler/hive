// What each frame of the stream marks stale: the table of `src/shell/live/marks.ts`, row by row.

import assert from "node:assert/strict";
import { test } from "node:test";

import type { Frame } from "../../src/api/stream.ts";
import { all, any, join, markOf, type Mark, none } from "../../src/shell/live/marks.ts";

/** A frame `event` whose item is `item`, of which the marks read the state and the run alone. */
function event(id: string, item: Record<string, unknown>): Frame {
  return { kind: "event", id, data: { cursor: id, again: false, ...item } } as unknown as Frame;
}

function plain(mark: Mark): { all: boolean; lists: boolean; runs: string[] } {
  return { all: mark.all, lists: mark.lists, runs: [...mark.runs].sort() };
}

test("an event that the build read, of a run, marks the lists and the tree of that run", () => {
  const mark = markOf(none(), event("s.1", { state: "read", stored_version: 1, event: { run: "r1", kind: "turn" } }));
  assert.deepEqual(plain(mark), { all: false, lists: true, runs: ["r1"] });
});

test("an event that the build read, of no run, marks the lists", () => {
  for (const run of [null, undefined]) {
    const mark = markOf(none(), event("s.1", { state: "read", stored_version: 1, event: { run, kind: "node.joined" } }));
    assert.deepEqual(plain(mark), { all: false, lists: true, runs: [] }, String(run));
  }
});

test("an event kept unread, of a later state, or that left the narrowing marks the lists alone", () => {
  for (const item of [
    { state: "unread", unread: { id: "u", reason: "a later kind", text: "{}", why: "kind", run: "r2" } },
    { state: "left", again: true, id: "e1" },
    { state: "other" },
    { state: "of_a_later_revision", run: "r3" },
  ]) {
    assert.deepEqual(plain(markOf(none(), event("s.2", item))), { all: false, lists: true, runs: [] }, item.state);
  }
});

test("a reset marks everything, whatever was marked before", () => {
  const before: Mark = { all: false, lists: true, runs: new Set(["r1"]) };
  const mark = markOf(before, { kind: "reset", id: "s.3", data: { cursor: "s.3", reason: "cursor_unknown" } });
  assert.equal(mark.all, true);
  assert.equal(mark.lists, true);
});

test("retry, caught_up, a comment and a frame of an unknown kind without an id mark nothing", () => {
  const frames: Frame[] = [
    { kind: "retry", ms: 2000 },
    { kind: "caught_up", id: "s.4", data: { cursor: "s.4", narrowed: null } },
    { kind: "alive" },
    { kind: "other", id: null, event: "later_kind" },
  ];
  for (const frame of frames) assert.equal(any(markOf(none(), frame)), false, frame.kind);
});

test("a frame of a kind that the build does not know, with an id, marks every list: the log changed (B16, D33)", () => {
  assert.deepEqual(plain(markOf(none(), { kind: "other", id: "s.5", event: "compacted" })), { all: false, lists: true, runs: [] });
  const before: Mark = { all: false, lists: false, runs: new Set(["r1"]) };
  assert.deepEqual(plain(markOf(before, { kind: "other", id: "s.6", event: null })), { all: false, lists: true, runs: ["r1"] });
});

test("a mark of the inbox alone marks something, no frame gives it, and a join keeps it", () => {
  const inbox = { ...none(), inbox: true };
  assert.ok(any(inbox));
  assert.deepEqual(join(inbox, none()), inbox);
  assert.deepEqual(join({ ...none(), lists: true }, inbox), { ...none(), lists: true, inbox: true });
  assert.ok(!("inbox" in join(none(), none())));
});

test("marks join without losing a run, and every mark marks something but none", () => {
  const joined = join({ all: false, lists: true, runs: new Set(["r1"]) }, { all: false, lists: false, runs: new Set(["r2", "r1"]) });
  assert.deepEqual(plain(joined), { all: false, lists: true, runs: ["r1", "r2"] });
  assert.equal(join(none(), all()).all, true);
  assert.equal(any(none()), false);
  assert.equal(any(all()), true);
  assert.equal(any({ all: false, lists: false, runs: new Set(["r1"]) }), true);
});
