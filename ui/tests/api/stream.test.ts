// The frames of the stream, wherever the body is cut and whichever line ends the server writes.

import assert from "node:assert/strict";
import { test } from "node:test";

import { bodyOf, FieldReader, type Frame, FrameReader, framesOf, isStream, plainFrame } from "../../src/api/stream.ts";

const BODY = [
  "retry: 2000",
  "",
  "id: s.1",
  "event: event",
  'data: {"state":"left","cursor":"s.1","again":true,"id":"x"}',
  "",
  ": alive",
  "",
  "id: s.2",
  "event: later_kind",
  "data: {}",
  "",
  "id: s.2",
  "event: reset",
  'data: {"cursor":"s.2","reason":"cursor_unknown"}',
  "",
  "id: s.3",
  "event: caught_up",
  'data: {"cursor":"s.3","narrowed":null}',
  "",
];

const KINDS = ["retry", "event", "alive", "other", "reset", "caught_up"];

function read(chunks: string[]): Frame[] {
  const reader = new FrameReader();
  return chunks.flatMap((chunk) => reader.push(chunk));
}

test("a stream cut anywhere gives the same frames, with every end of line", () => {
  for (const end of ["\n", "\r\n", "\r"]) {
    const text = BODY.join(end) + end;
    const whole = read([text]);
    assert.deepEqual(
      whole.map((frame) => frame.kind),
      KINDS,
    );
    for (let cut = 1; cut < text.length; cut += 1) {
      assert.deepEqual(read([text.slice(0, cut), text.slice(cut)]), whole, `cut at ${cut} with ${JSON.stringify(end)}`);
      // An empty chunk between the two, as between the CR and the LF of one end.
      assert.deepEqual(read([text.slice(0, cut), "", text.slice(cut)]), whole, `cut at ${cut} with an empty chunk, ${JSON.stringify(end)}`);
    }
  }
});

test("a stream cut into single characters gives the same frames", () => {
  for (const end of ["\n", "\r\n", "\r"]) {
    const text = BODY.join(end) + end;
    assert.deepEqual(read([...text]), read([text]), JSON.stringify(end));
  }
});

test("a frame of a name that the build does not know is still a frame, with its id, and its data is not read", () => {
  assert.deepEqual(read(["id: s.9\nevent: later_kind\ndata: {\"any\":1}\n\n"]), [{ kind: "other", id: "s.9", event: "later_kind" }]);
  assert.deepEqual(read(["id: s.9\nevent: later_kind\ndata: no json\n\n"]), [{ kind: "other", id: "s.9", event: "later_kind" }], "data that the page does not read is never parsed");
  assert.deepEqual(read(["event: later_kind\ndata: {}\n\n"]), [{ kind: "other", id: null, event: "later_kind" }]);
  assert.deepEqual(read(["id: s.10\ndata: {}\n\n"]), [{ kind: "other", id: "s.10", event: null }], "a frame with no name is of no kind that the page knows");
  assert.deepEqual(read(["id: s.11\n\n"]), [{ kind: "other", id: "s.11", event: null }], "an id alone is the id of a frame");
  assert.deepEqual(read(["event: event\ndata: {}\n\n"]), [], "a frame of a known kind without its id is passed over");
});

test("the type of the stream is read by type and subtype alone", () => {
  assert.equal(isStream("Text/Event-Stream; charset=utf-8"), true);
  assert.equal(isStream("text/event-stream"), true);
  assert.equal(isStream("application/json"), false);
  assert.equal(isStream(null), false);
});

/** An answer of the stream whose body comes as `chunks`. */
function streamed(chunks: Uint8Array[], contentType = "text/event-stream; charset=utf-8"): Response {
  const body = new ReadableStream<Uint8Array>({
    start(controller) {
      for (const chunk of chunks) controller.enqueue(chunk);
      controller.close();
    },
  });
  return new Response(body, { headers: { "Content-Type": contentType } });
}

test("the frames of a body come whole where a chunk ends inside a character", async () => {
  const text = 'id: s.1\r\nevent: event\r\ndata: {"state":"unread","cursor":"s.1","again":false,"unread":{"id":"u","reason":"é","text":"ü","why":"kind"}}\r\n\r\n';
  const bytes = new TextEncoder().encode(text);
  const accent = bytes.indexOf(0xc3);
  const chunks = [bytes.slice(0, accent + 1), new Uint8Array(0), bytes.slice(accent + 1)];
  const frames: Frame[] = [];
  for await (const frame of framesOf(streamed(chunks))) frames.push(frame);
  assert.equal(frames.length, 1);
  const [frame] = frames;
  assert.ok(frame?.kind === "event" && frame.data.state === "unread");
  assert.equal(frame.data.unread.reason, "é");
  assert.equal(frame.id, "s.1");
});

test("another stream reads the fields of its own frames, and the two frames that both streams have", async () => {
  const text = "retry: 3000\n\n: alive\n\nid: 9.c\nevent: words_came\ndata: {\"a\":\ndata: 1}\n\n";
  const fields = [];
  for await (const one of bodyOf(streamed([new TextEncoder().encode(text)]), new FieldReader())) fields.push(one);
  assert.deepEqual(fields.map(plainFrame), [{ kind: "retry", ms: 3000 }, { kind: "alive" }, null]);
  assert.deepEqual([fields[2]!.id, fields[2]!.event, fields[2]!.data], ["9.c", "words_came", ['{"a":', "1}"]]);
});

test("an answer that is no stream is refused before its body is read", async () => {
  const answer = streamed([], "application/json");
  await assert.rejects(async () => {
    for await (const frame of framesOf(answer)) void frame;
  }, /no stream/);
});
