// The frames of the live stream, read from the body of its answer as it comes.
//
// The API has two streams, that of the events and that of a conversation, whose frames have names of
// their own. `FieldReader` cuts the text of either into the fields of its frames, and `bodyOf` reads the
// body of an answer through it. What is a frame of the events is said here, and what is one of a
// conversation where the page reads it (`../transcript/`).
//
// A line ends at LF, at CRLF or at CR alone, also where a chunk of the body ends between the CR
// and the LF of one end. A frame ends at an empty line. A frame holds `id`, `event`, `retry` and
// `data` fields, and a line that starts with `:` is a comment. A frame of a name that this build
// does not know is still a frame: it comes as `other` with its `id`, and its data is not read. The
// store takes its `id` as the last one, since the contract names the id of the last frame taken,
// whatever its kind, and one with an `id` marks every list stale (B16, D33). The `Content-Type` of
// the answer is compared by type and subtype, in any case, and its parameters are passed over.

import type { Frames } from "./generated.ts";

/** The content type of the stream. */
export const CONTENT_TYPE = "text/event-stream";

/** One frame that the page takes. */
export type Frame =
  | { kind: "retry"; ms: number }
  | { kind: "event"; id: string; data: Frames["event"] }
  | { kind: "reset"; id: string; data: Frames["reset"] }
  | { kind: "caught_up"; id: string; data: Frames["caught_up"] }
  /** A frame of a name that this build does not know, `event`, with its `id` where it has one. */
  | { kind: "other"; id: string | null; event: string | null }
  | { kind: "alive" };

/** Whether a `Content-Type` is the type of the stream. */
export function isStream(contentType: string | null): boolean {
  if (contentType === null) return false;
  return contentType.split(";")[0]!.trim().toLowerCase() === CONTENT_TYPE;
}

/** The fields of one frame as they came. `comment` is whether a comment stood in it. */
export interface Fields {
  id: string | null;
  event: string | null;
  retry: string | null;
  data: string[];
  comment: boolean;
}

function empty(): Fields {
  return { id: null, event: null, retry: null, data: [], comment: false };
}

/** Reads the fields of frames from the text of a body, chunk by chunk. */
export class FieldReader {
  #rest = "";
  #endedWithCr = false;
  #fields: Fields = empty();

  /** The fields of each frame that ends in `chunk`, with what came before it. */
  push(chunk: string): Fields[] {
    // An empty chunk, as a body may bring or a character cut between two chunks gives, says
    // nothing, and leaves a CR at the end of the chunk before waiting for its LF.
    if (chunk === "") return [];
    let text = chunk;
    if (this.#endedWithCr && text.startsWith("\n")) text = text.slice(1);
    this.#endedWithCr = text.endsWith("\r");
    const lines = (this.#rest + text).split(/\r\n|\r|\n/);
    this.#rest = lines.pop() ?? "";
    const frames: Fields[] = [];
    for (const line of lines) {
      const fields = this.#line(line);
      if (fields !== null) frames.push(fields);
    }
    return frames;
  }

  /** The fields of the frame that `line` ends, or `null` where it ends none. */
  #line(line: string): Fields | null {
    if (line === "") {
      const fields = this.#fields;
      this.#fields = empty();
      return fields;
    }
    if (line.startsWith(":")) {
      this.#fields.comment = true;
      return null;
    }
    const colon = line.indexOf(":");
    const name = colon < 0 ? line : line.slice(0, colon);
    const value = colon < 0 ? "" : line.slice(colon + 1).replace(/^ /, "");
    if (name === "data") this.#fields.data.push(value);
    else if (name === "id" || name === "event" || name === "retry") this.#fields[name] = value;
    return null;
  }
}

/** The frames that both streams have, `retry` and the comment that shows the connection to live, or
 * `null` where the fields make neither. */
export function plainFrame(fields: Fields): { kind: "retry"; ms: number } | { kind: "alive" } | null {
  if (fields.event !== null || fields.data.length > 0) return null;
  if (fields.retry !== null && /^[0-9]+$/.test(fields.retry)) return { kind: "retry", ms: Number(fields.retry) };
  return fields.id === null && fields.comment ? { kind: "alive" } : null;
}

/** Reads frames of the events from the text of a body, chunk by chunk. */
export class FrameReader {
  readonly #fields = new FieldReader();

  /** The frames that end in `chunk`, with what came before it. */
  push(chunk: string): Frame[] {
    return this.#fields.push(chunk).flatMap((fields) => frameOf(fields) ?? []);
  }
}

/** The frame that a set of fields makes, or `null` for one that the page passes over. */
function frameOf(fields: Fields): Frame | null {
  const plain = plainFrame(fields);
  if (plain !== null) return plain;
  if (fields.event === null && fields.data.length === 0 && fields.id === null) return null;
  const known = fields.event === "event" || fields.event === "reset" || fields.event === "caught_up";
  if (!known) return { kind: "other", id: fields.id, event: fields.event };
  if (fields.id === null) return null;
  const data = JSON.parse(fields.data.join("\n")) as unknown;
  switch (fields.event) {
    case "event":
      return { kind: "event", id: fields.id, data: data as Frames["event"] };
    case "reset":
      return { kind: "reset", id: fields.id, data: data as Frames["reset"] };
    default:
      return { kind: "caught_up", id: fields.id, data: data as Frames["caught_up"] };
  }
}

/** The frames of an answer of the stream of events, as its body comes. */
export function framesOf(answer: Response): AsyncGenerator<Frame> {
  return bodyOf(answer, new FrameReader());
}

/** What `frames` makes of the text of an answer of a stream, as its body comes. */
export async function* bodyOf<F>(answer: Response, frames: { push(chunk: string): F[] }): AsyncGenerator<F> {
  if (!isStream(answer.headers.get("Content-Type")) || answer.body === null) {
    throw new Error("the answer is no stream");
  }
  const decoder = new TextDecoder();
  // A reader, and not `for await`: not every engine iterates a stream.
  const body = answer.body.getReader();
  try {
    for (;;) {
      const { done, value } = await body.read();
      if (done) return;
      yield* frames.push(decoder.decode(value, { stream: true }));
    }
  } finally {
    body.releaseLock();
  }
}
