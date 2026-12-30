// What a row of the conversation says of one item: Hive's words about it, and the texts of the
// conversation, apart from each other.
//
// `who`, `notes` and what a part is called are Hive's own words, and nothing that the file holds enters
// them: no name of a tool, no type of a line, no word of a text. Those are parts, which the page draws
// in a box of their own (`../list/Said.vue`). So no text can pass itself off as a line of Hive's.
//
// Who said an item is said as far as the file says it. A prompt whose line does not name its giver is not
// the person's, and one in a worker's file that its agent gave is not either. The line with which the harness says that a
// turn was interrupted names nobody either, and nothing marks it but its words. So a line of nobody named that holds
// those words and nothing else is headed by what it says, and anybody may have written it all the same.
//
// Whatever is not shown is said, with its true length: the end of a text that the server cut, a thought of
// which the harness keeps no words, an image, a line that the server does not know, an item of a kind
// that this page does not know.

import type { CallOutcome, CompactedBy, ImageFormat, LineUnknown, SaidBy, Shown, TranscriptItem } from "../../api/generated.ts";
import { type Field, fieldsOf } from "./fields.ts";

/** How a row is drawn beside its words. The words alone say who it is. */
export type Tone = "person" | "caller" | "agent" | "tool" | "harness" | "unsure";

/** A text of the conversation. */
export interface Part {
  /** What it is, for a reader of the screen: `what was said`. */
  of: string;
  text: Shown;
  /** Its fields, where it is what a tool was given and reads as such. The page draws them in place of the text. */
  fields: Field[] | null;
  /** Whether it is shown short until the person opens it, where it is long. */
  folds: boolean;
  /** Whether it is drawn in letters of one width, as the output of a tool. */
  mono: boolean;
}

export interface Row {
  who: string;
  tone: Tone;
  /** A name that stands beside who it is, in a box of its own: the tool of a call or of its result. */
  name: Part | null;
  parts: Part[];
  /** What Hive says of what is not shown. */
  notes: string[];
}

const SAID: Record<string, { who: string; tone: Tone }> = {
  person: { who: "You", tone: "person" },
  agent: { who: "The agent", tone: "agent" },
  tool: { who: "A tool", tone: "tool" },
  harness: { who: "The harness", tone: "harness" },
  caller: { who: "The agent that started this worker", tone: "caller" },
  unstated: { who: "A prompt that does not say who gave it", tone: "unsure" },
} satisfies Record<Exclude<SaidBy, "other">, { who: string; tone: Tone }>;

/** The words of the harness for a turn that was interrupted: the whole of its line. */
const INTERRUPTED = ["[Request interrupted by user]", "[Request interrupted by user for tool use]"];

const isInterrupt = (by: string, text: Shown): boolean => by === "unstated" && !text.cut && INTERRUPTED.includes(text.text);

const FORMATS: Record<string, string> = { png: "PNG", jpeg: "JPEG", gif: "GIF", webp: "WebP" } satisfies Record<Exclude<ImageFormat, "other">, string>;

const COMPACTED: Record<string, string> = {
  auto: "The harness made the context shorter, as it filled",
  manual: "The harness made the context shorter, as it was asked to",
} satisfies Record<Exclude<CompactedBy, "other">, string>;

const UNKNOWN: Record<string, string> = {
  form: "Something of a form that this build of Hive does not know",
  no_json: "A line that does not read",
  too_long: "A line that is longer than Hive reads",
} satisfies Record<Exclude<LineUnknown, "other">, string>;

/** What a tool gave back, by how its call ended. */
const GAVE: Record<string, string> = {
  ok: "What a tool gave back",
  failed: "What a tool gave back: it failed",
  refused: "What a tool gave back: it was refused and never ran",
  interrupted: "What a tool gave back: it was cut off",
} satisfies Record<Exclude<CallOutcome, "other">, string>;

/** The words of a table for a name of the API, or `other` for one of a later revision. */
function of<T>(table: Record<string, T>, name: string, other: T): T {
  return Object.hasOwn(table, name) ? table[name]! : other;
}

/** A whole number with a comma at each thousand: `48,213`. */
export function counted(count: number): string {
  return String(count).replace(/\B(?=(\d{3})+$)/g, ",");
}

/** `one` byte, line or value, or so many of them. */
export function many(count: number, one: string): string {
  return `${counted(count)} ${one}${count === 1 ? "" : "s"}`;
}

/** The row of an item. `tool` is the name of the tool whose result it is, where its call is held. */
export function rowOf(item: TranscriptItem, tool: Shown | null): Row {
  const { content } = item;
  const { who, tone } = of(SAID, item.by, { who: "Somebody whom this page does not know", tone: "unsure" as Tone });
  const part = (text: Shown, of: string, folds: boolean, mono = false): Part => ({ of, text, fields: null, folds, mono });
  const row = (said: string, parts: Part[], notes: string[] = [], name: Part | null = null): Row => ({
    who: said,
    tone,
    name,
    parts,
    notes: [...notes, ...parts.flatMap(leftOut)],
  });
  switch (content.kind) {
    case "words":
      // What a person or an agent says is there to be read. What the harness adds stands short.
      return row(isInterrupt(item.by, content.text) ? "The turn was interrupted, as the line says" : who, [part(content.text, "what was said", item.by === "harness" || item.by === "other")]);
    case "thinking":
      if (content.text == null) return row(`${who}, thinking`, [], ["The harness keeps no words of this thought."]);
      return row(`${who}, thinking`, [part(content.text, "the thought", true)]);
    case "call":
      return row(`${who} calls a tool`, [{ ...part(content.input, "what the tool was given", true, true), fields: fieldsOf(content.input.text, content.input.cut) }], leftOut(part(content.tool, "", false)), part(content.tool, "the tool", true, true));
    case "result":
      return row(of(GAVE, content.outcome, "What a tool gave back: how it ended is not known"), [part(content.text, "what the tool gave back", true, true)], [], tool === null ? null : part(tool, "the tool", true, true));
    case "image":
      return row(`${who}, with an image`, [], [`It is ${of(FORMATS, content.format, "of a format that Hive does not know")}, ${many(content.bytes, "byte")} in the file. Hive does not show it.`]);
    case "compaction":
      return row(
        of(COMPACTED, content.trigger, "The harness made the context shorter"),
        content.text == null ? [] : [part(content.text, "what the session goes on with", true)],
        content.text == null ? ["This line does not hold what the session goes on with."] : [],
      );
    case "unknown":
      return {
        ...row(of(UNKNOWN, content.why, "Something that Hive does not show"), [], [`It is ${many(content.bytes, "byte")} long. Hive shows no word of it.`], content.shape == null ? null : part(whole(content.shape), "the type that it names", true, true)),
        tone: "unsure",
      };
    default:
      return { ...row("Something of a kind that this page does not know", [], ["Load the page again after an update of Hive."]), tone: "unsure" };
  }
}

/** A text that is shown whole. */
function whole(text: string): Shown {
  return { text, bytes: text.length, cut: false, masked: 0 };
}

/** What is said of a text that is not the whole of what the file holds. */
function leftOut({ text }: Part): string[] {
  const said: string[] = [];
  if (text.cut) said.push(`Hive gives the first ${counted(bytesOf(text.text))} of ${many(text.bytes, "byte")}. The rest stands in the file of the harness.`);
  if (text.masked > 0) said.push(`${many(text.masked, "value")} of the vault ${text.masked === 1 ? "stands as its handle" : "stand as their handles"}.`);
  return said;
}

const utf8 = new TextEncoder();

/** How long a text is in UTF-8, as the API counts it. */
export function bytesOf(text: string): number {
  return utf8.encode(text).length;
}

/** The most lines, and the most characters, of a text that stands short. */
export const SHORT_LINES = 6;
export const SHORT_CHARS = 600;

/** A text that is short, or the start of one that is not, with how many lines it has in all. */
export interface Short {
  /** The start, or `null` where the text is short itself. */
  start: string | null;
  lines: number;
}

/** The start of a text that is shown short: its first lines, and of a long line its first characters. */
export function shortOf(text: string, mostLines = SHORT_LINES, mostChars = SHORT_CHARS): Short {
  const body = text.endsWith("\n") ? text.slice(0, -1) : text;
  let lines = 1;
  let end = body.length;
  for (let at = body.indexOf("\n"); at !== -1; at = body.indexOf("\n", at + 1)) {
    if (lines === mostLines) end = at;
    lines += 1;
  }
  if (end > mostChars) {
    if (mostChars <= 0) return { start: "", lines };
    const last = body.charCodeAt(mostChars - 1);
    // A character of two halves is never cut in two.
    end = last >= 0xd800 && last < 0xdc00 ? mostChars - 1 : mostChars;
  }
  // A CR right before the LF is a part of the end of the line, which the start leaves out.
  if (body[end] === "\n" && body[end - 1] === "\r") end -= 1;
  return { start: end < body.length ? body.slice(0, end) : null, lines };
}
