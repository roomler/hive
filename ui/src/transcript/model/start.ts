// What a part of a row shows: all of it, or its start where it is long and the person did not open it.
//
// The start of a call never hides a field behind the one before it. The fields share the lines and the
// characters of the start of any other text: a long value leaves a line for each field after it, as far as
// there are lines, and the field that says what the call is for, which the page puts first itself, takes two
// at the most. So the command of a call is in sight however long its description is.
//
// Beside a value stands in Hive's own words what it does not show: that it goes on, that it is empty, that it
// was cut before it began. They stand apart from the value (`../list/Fields.vue`), so no value passes for them.

import { type Field, PURPOSE } from "./fields.ts";
import { many, type Part, SHORT_CHARS, SHORT_LINES, shortOf } from "./row.ts";

/** A field as it is drawn. */
export interface Drawn {
  name: string | null;
  text: string;
  /** The fields that stand in the place of the text, or `null`. */
  fields: Drawn[] | null;
  /** What Hive says of the value, or `null`. */
  hint: string | null;
}

/** What is drawn of a part. */
export interface Shows {
  text: string;
  /** The fields that stand in the place of the text, or `null`. */
  fields: Drawn[] | null;
  /** How many fields are left out. */
  hidden: number;
}

/** The most lines and characters that the start takes of what a call is for. */
const PURPOSE_LINES = 2;
const PURPOSE_CHARS = 200;
/** The characters that a field leaves for each one after it that has a line, and the most of a name. */
const KEPT_CHARS = 60;

const hintOf = (field: Field): string | null => (field.cut ? "cut here, before its value" : field.fields === null && field.text === "" ? "empty" : null);

const all = (fields: readonly Field[]): Drawn[] => fields.map((field) => ({ name: field.name, text: field.text, fields: field.fields === null ? null : all(field.fields), hint: hintOf(field) }));

/** All that a part shows. */
export function wholePart({ text: { text }, fields }: Part): Shows {
  return { text, fields: fields === null ? null : all(fields), hidden: 0 };
}

/** How many lines and characters fields take. One that has fields of its own takes a line for its name. */
function size(fields: readonly Field[]): { lines: number; chars: number } {
  let [lines, chars] = [0, 0];
  for (const field of fields) {
    const own = field.fields === null ? { lines: shortOf(field.text).lines, chars: field.text.length } : size(field.fields);
    lines += own.lines + (field.fields === null ? 0 : 1);
    chars += own.chars + (field.name?.length ?? 0);
  }
  return { lines, chars };
}

/** The start of fields in `lines` and `chars`, and what it took of both. `purpose`: whether the first may be the
 * one that says what the call is for. */
function startOf(fields: readonly Field[], lines: number, chars: number, purpose: boolean): { fields: Drawn[]; hidden: number; lines: number; chars: number } {
  const start: Drawn[] = [];
  const left = { lines, chars };
  let hidden = 0;
  for (const [n, field] of fields.entries()) {
    if (left.lines <= 0 || left.chars <= 0) {
      hidden += fields.length - n;
      break;
    }
    const kept = Math.min(fields.length - n - 1, left.lines - 1);
    const first = purpose && n === 0 && field.name === PURPOSE && field.fields === null;
    const mostLines = Math.min(left.lines - kept, first ? PURPOSE_LINES : Infinity);
    const mostChars = Math.min(Math.max(left.chars - kept * KEPT_CHARS, Math.min(left.chars, KEPT_CHARS)), first ? PURPOSE_CHARS : Infinity);
    const name = field.name === null ? null : (shortOf(field.name, 1, Math.min(KEPT_CHARS, mostChars)).start ?? field.name);
    const room = mostChars - (name?.length ?? 0);
    if (field.fields !== null && mostLines > 1 && room > 0) {
      const own = startOf(field.fields, mostLines - 1, room, false);
      start.push({ name, text: "", fields: own.fields, hint: name === field.name ? null : "its name goes on" });
      hidden += own.hidden;
      left.lines -= own.lines + 1;
      left.chars -= own.chars + (name?.length ?? 0);
      continue;
    }
    const own = shortOf(field.text, mostLines, room);
    const text = own.start ?? field.text;
    const goesOn = own.start === null ? null : own.lines > mostLines ? `goes on, ${many(own.lines, "line")} in all` : "goes on";
    start.push({ name, text, fields: null, hint: name === field.name ? (goesOn ?? hintOf(field)) : goesOn === null ? "its name goes on" : "its name and its value go on" });
    left.lines -= Math.min(own.lines, mostLines);
    left.chars -= text.length + (name?.length ?? 0);
  }
  return { fields: start, hidden, lines: lines - left.lines, chars: chars - left.chars };
}

/** The start of a part that is shown short, or `null` where the part is short itself, with how many lines it has
 * in all. */
export function shortPart(part: Part): { start: Shows | null; lines: number } {
  const { text: { text }, fields } = part;
  if (fields === null) {
    const { start, lines } = shortOf(text);
    return { start: start === null ? null : { text: start, fields: null, hidden: 0 }, lines };
  }
  const { lines, chars } = size(fields);
  if (lines <= SHORT_LINES && chars <= SHORT_CHARS) return { start: null, lines };
  const start = startOf(fields, SHORT_LINES, SHORT_CHARS, true);
  return { start: { text, fields: start.fields, hidden: start.hidden }, lines };
}
