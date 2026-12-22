// The frames of the stream of a conversation, from the fields that the reader of the client cuts
// (`../../api/stream.ts`).
//
// A frame that moves the place of the stream names its cursor twice, as its `id` and in its data. One of
// a known name that does not is no frame of the contract, and what it held is not known: it ends the
// stream, which then goes on after the last frame that was taken, so that no line is left out in
// silence. A frame of a name that this build does not know is passed over, and its `id` is kept.

import { bodyOf, FieldReader, type Fields, plainFrame } from "../../api/stream.ts";
import type { Frames } from "../../api/generated.ts";

/** One frame of the stream of a conversation. */
export type TranscriptFrame =
  | { kind: "retry"; ms: number }
  | { kind: "alive" }
  | { kind: "appended"; data: Frames["transcript_appended"] }
  | { kind: "reset"; data: Frames["transcript_reset"] }
  | { kind: "caught_up"; data: Frames["transcript_caught_up"] }
  | { kind: "unread"; data: Frames["transcript_unread"] }
  | { kind: "other"; id: string | null };

/** The frame that a set of fields makes, or `null` for one that says nothing. */
export function frameOf(fields: Fields): TranscriptFrame | null {
  const plain = plainFrame(fields);
  if (plain !== null) return plain;
  const placed = <T extends { cursor: string }>(): T => {
    const data = JSON.parse(fields.data.join("\n")) as T;
    if (fields.id === null || fields.id !== data.cursor) throw new Error("a frame of the conversation does not name its cursor");
    return data;
  };
  switch (fields.event) {
    case "transcript_appended":
      return { kind: "appended", data: placed() };
    case "transcript_reset":
      return { kind: "reset", data: placed() };
    case "transcript_caught_up":
      return { kind: "caught_up", data: placed() };
    case "transcript_unread":
      return { kind: "unread", data: JSON.parse(fields.data.join("\n")) as Frames["transcript_unread"] };
    default:
      return fields.event === null && fields.id === null && fields.data.length === 0 ? null : { kind: "other", id: fields.id };
  }
}

/** Reads the frames from the text of a body, chunk by chunk. */
export class TranscriptReader {
  readonly #fields = new FieldReader();

  push(chunk: string): TranscriptFrame[] {
    return this.#fields.push(chunk).flatMap((fields) => frameOf(fields) ?? []);
  }
}

/** The frames of an answer of the stream, as its body comes. */
export function transcriptFrames(answer: Response): AsyncGenerator<TranscriptFrame> {
  return bodyOf(answer, new TranscriptReader());
}
