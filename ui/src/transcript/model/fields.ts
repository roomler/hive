// What a tool was given, as its fields: the API gives the JSON as the harness wrote it, in which a command of
// twenty lines is one line with `\n` in it. The page draws each field with its name, and a text as its lines.
//
// The JSON is an agent's, and the page adds nothing to it and leaves nothing out:
//
// - The fields stand in the order of the text, and a name that comes twice stands twice. The field
//   `description` alone goes first, since it says what the call is for.
// - A name stands as it is written, with its escapes. A text stands as what it says, and what it hides is
//   shown when it is drawn (`./readable.ts`), so an escape in the JSON hides no more than the character does.
// - A value within a value is a field of its own, one level further in. Below `DEEPEST` it stands as its JSON.
// - What a value is of is not said: `5` and `"5"`, and a list and an object whose names are its numbers, stand
//   alike. The harness and the tool read the JSON, and the person reads what it says.
// - A text that the server cut is read up to its end, and a field that was cut before its value began says so.
//   What the page then says of its length is of the JSON.
//
// A text that does not read as JSON, that names no field, or that has more than `MOST` of them, has no fields,
// and stands as it is.

/** One field, or a value within one. */
export interface Field {
  /** Its name as the JSON writes it, the number of a value in a list, from 1, or `null` where the whole input
   * is one text. */
  name: string | null;
  /** What it says, or its JSON where it is a list or an object. */
  text: string;
  /** The fields of a list or an object that has any, or `null`. */
  fields: Field[] | null;
  /** Whether the text ended before the value began. */
  cut: boolean;
}

/** The most fields that are drawn as such. */
export const MOST = 400;
/** The name of the field that says what a call is for. */
export const PURPOSE = "description";
/** The level at which a list or an object stands as its JSON. */
export const DEEPEST = 4;

/** Says that the text does not read, and not that it ended too early. */
class Wrong extends Error {}

/** Reads the fields of a JSON that may end anywhere. Each step says whether the value was whole. */
class Reader {
  #count = 0;
  readonly #text: string;
  #at = 0;

  constructor(text: string) {
    this.#text = text;
  }

  /** Reads the whole text. */
  all(): Field[] {
    this.#space();
    const first = this.#text[this.#at];
    const fields: Field[] = [];
    if (first === '"') this.#said(fields, null);
    else if (first === "{" || first === "[") this.#within(first, 0, fields);
    else throw new Wrong();
    return fields;
  }

  #add(to: Field[], name: string | null, text: string, cut = false): Field {
    if (this.#count === MOST) throw new Wrong();
    this.#count += 1;
    const field = { name, text, fields: null, cut };
    to.push(field);
    return field;
  }

  /** Reads a string as the value of a field. */
  #said(to: Field[], name: string | null): boolean {
    const { text, whole } = this.#string();
    this.#add(to, name, text, !whole && text === "");
    return whole;
  }

  #space(): void {
    while (this.#at < this.#text.length && " \t\r\n".includes(this.#text[this.#at]!)) this.#at += 1;
  }

  /** The next character that is no white space, or `undefined` at the end of the text. */
  #next(): string | undefined {
    this.#space();
    return this.#text[this.#at++];
  }

  /** Reads an object or a list, whose values at `level` are added to `to`. */
  #within(opens: string, level: number, to: Field[]): boolean {
    const closes = opens === "{" ? "}" : "]";
    this.#at += 1;
    this.#space();
    if (this.#text[this.#at] === closes) {
      this.#at += 1;
      return true;
    }
    for (let place = 1; ; place += 1) {
      this.#space();
      if (this.#at >= this.#text.length) return false;
      let name = String(place);
      if (opens === "{") {
        if (this.#text[this.#at] !== '"') throw new Wrong();
        const from = this.#at + 1;
        const { whole } = this.#string();
        name = this.#text.slice(from, whole ? this.#at - 1 : this.#at);
        const colon = whole ? this.#next() : undefined;
        if (colon !== undefined && colon !== ":") throw new Wrong();
        this.#space();
        if (this.#at >= this.#text.length) {
          this.#add(to, name, "", true);
          return false;
        }
      }
      if (!this.#value(name, level, to)) return false;
      const after = this.#next();
      if (after === undefined) return false;
      if (after === closes) return true;
      if (after !== ",") throw new Wrong();
    }
  }

  /** Reads the value of the field `name`. */
  #value(name: string, level: number, to: Field[]): boolean {
    const from = this.#at;
    const first = this.#text[from]!;
    if (first === '"') return this.#said(to, name);
    if (first === "{" || first === "[") {
      const field = this.#add(to, name, "");
      const own: Field[] = [];
      const whole = level < DEEPEST ? this.#within(first, level + 1, own) : this.#passes();
      field.text = this.#text.slice(from, this.#at);
      if (own.length > 0) field.fields = own;
      return whole;
    }
    while (this.#at < this.#text.length && /[-+.\w]/.test(this.#text[this.#at]!)) this.#at += 1;
    if (this.#at === from) throw new Wrong();
    this.#add(to, name, this.#text.slice(from, this.#at));
    return this.#at < this.#text.length;
  }

  /** Goes past an object or a list. */
  #passes(): boolean {
    let open = 0;
    while (this.#at < this.#text.length) {
      const one = this.#text[this.#at]!;
      if (one === '"') {
        if (!this.#string().whole) return false;
        continue;
      }
      this.#at += 1;
      if (one === "{" || one === "[") open += 1;
      else if ((one === "}" || one === "]") && --open === 0) return true;
    }
    return false;
  }

  /** Reads a string. Of one that the end of the text cuts, an escape that is not whole is left out. */
  #string(): { text: string; whole: boolean } {
    const from = this.#at;
    this.#at += 1;
    while (this.#at < this.#text.length && this.#text[this.#at] !== '"') {
      const step = this.#text[this.#at] !== "\\" ? 1 : this.#text[this.#at + 1] === "u" ? 6 : 2;
      if (this.#at + step > this.#text.length) break;
      this.#at += step;
    }
    const whole = this.#text[this.#at] === '"';
    const text = said(`${this.#text.slice(from, this.#at)}"`);
    this.#at = whole ? this.#at + 1 : this.#text.length;
    return { text: whole ? text : text.replace(/[\ud800-\udbff]$/, ""), whole };
  }
}

/** What a string of JSON says. */
function said(json: string): string {
  try {
    return JSON.parse(json) as string;
  } catch {
    // The message of the parser holds words of the text, so it goes no further.
    throw new Wrong();
  }
}

/** A half of a character that stands alone, which the browser would draw as a character that is not known. */
const HALF = /\p{Surrogate}/gu;

function whole(fields: Field[]): void {
  for (const field of fields) {
    field.text = field.text.replace(HALF, (half) => `\\u{${half.charCodeAt(0).toString(16)}}`);
    if (field.fields !== null) whole(field.fields);
  }
}

/** The fields of what a tool was given, or `null` where it stands as it is. `cut` is whether the server gave its
 * start alone. */
export function fieldsOf(text: string, cut: boolean): Field[] | null {
  let fields: Field[];
  try {
    if (!cut) JSON.parse(text);
    fields = new Reader(text).all();
  } catch {
    return null;
  }
  if (fields.length === 0) return null;
  whole(fields);
  const purpose = fields.findIndex((field) => field.name === PURPOSE && field.fields === null);
  if (purpose > 0) fields.unshift(...fields.splice(purpose, 1));
  return fields;
}
