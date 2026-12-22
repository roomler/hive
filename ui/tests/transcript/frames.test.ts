// The frames of the stream of a conversation, as the module of the contract writes them.

import assert from "node:assert/strict";
import { test } from "node:test";

import { TranscriptReader } from "../../src/transcript/read/frames.ts";

const read = (text: string) => new TranscriptReader().push(text);

test("each frame of the contract is read by its name", () => {
  const text = [
    "retry: 2000\n\n",
    'id: 120.a\nevent: transcript_appended\ndata: {"cursor":"120.a","items":[],"passed":2}\n\n',
    ": alive\n\n",
    'id: 7.b\nevent: transcript_reset\ndata: {"reason":"replaced","cursor":"7.b"}\n\n',
    'id: 8.b\nevent: transcript_caught_up\ndata: {"cursor":"8.b"}\n\n',
    'event: transcript_unread\ndata: {"why":"gone","says":"The harness removed it."}\n\n',
  ].join("");
  assert.deepEqual(read(text), [
    { kind: "retry", ms: 2000 },
    { kind: "appended", data: { cursor: "120.a", items: [], passed: 2 } },
    { kind: "alive" },
    { kind: "reset", data: { reason: "replaced", cursor: "7.b" } },
    { kind: "caught_up", data: { cursor: "8.b" } },
    { kind: "unread", data: { why: "gone", says: "The harness removed it." } },
  ]);
});

test("a frame of a later revision is passed over with its id, and its data is not read", () => {
  assert.deepEqual(read("id: 9.c\nevent: transcript_later\ndata: no json\n\n"), [{ kind: "other", id: "9.c" }]);
  assert.deepEqual(read("id: 9.c\nevent: event\ndata: {}\n\n"), [{ kind: "other", id: "9.c" }], "an event is no frame of a conversation");
  assert.deepEqual(read("\n"), []);
});

test("a frame that does not name its cursor twice ends the stream, and is never passed over in silence", () => {
  for (const wrong of ['id: 1.a\nevent: transcript_appended\ndata: {"cursor":"2.a","items":[],"passed":0}\n\n', 'event: transcript_caught_up\ndata: {"cursor":"2.a"}\n\n', "id: 1.a\nevent: transcript_reset\ndata: {}\n\n"]) {
    assert.throws(() => read(wrong), /does not name its cursor/, wrong);
  }
  assert.throws(() => read("id: 1.a\nevent: transcript_appended\ndata: {\n\n"), SyntaxError);
});
