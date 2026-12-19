// A reader of the part of TOML that a price table uses, and of no more.
//
// It reads comments, blank lines, `key = value` at the top and in tables, the arrays of tables
// `[[model]]`, `[[model.price]]` and `[[use]]`, and a table `[name]`. A value is a basic string with
// its escapes, a literal string, a whole number with `_` between digits, a float, `true` or
// `false`, a local date `YYYY-MM-DD`, an array over one line or several, or an inline table. A float
// is kept as its shortest spelling, which is how Hive's schema of the table reads an amount written
// as one. A key is bare or quoted. Anything else is refused with the number of its line: a dotted
// key, a date with a time, `inf` and `nan`, a multi-line string. A key given twice in one table is
// refused, as TOML refuses it, and so is a key that names a member of every object of JavaScript,
// `__proto__`, `constructor` or `prototype`, which no table of prices writes.
//
// It is the recount's own reader. It reads the file of the price table as a person writes it, and
// shares nothing with the reader of `hive-registry`.

/** A local date of TOML, kept as its text. */
export class LocalDate {
  /** @param {string} text `YYYY-MM-DD` */
  constructor(text) {
    /** @type {string} */
    this.text = text;
  }

  /** Midnight UTC of the day, in milliseconds since 1970. */
  ms() {
    return Date.parse(`${this.text}T00:00:00.000Z`);
  }
}

/** A float of TOML, kept as its shortest spelling: `0.30` is "0.3", `1e3` is "1000". */
export class Decimal {
  /** @param {string} text the shortest spelling, with no exponent */
  constructor(text) {
    /** @type {string} */
    this.text = text;
  }
}

/**
 * The shortest spelling of a number with no exponent: 1e21 is "1000000000000000000000", 1e-7 is
 * "0.0000001", and a negative zero keeps its sign.
 * @param {number} n finite
 */
function spelled(n) {
  const text = Object.is(n, -0) ? "-0" : String(n);
  const parts = /^(-?)(\d)(?:\.(\d+))?e([+-]\d+)$/.exec(text);
  if (parts === null) return text;
  const [, sign, head, tail = "", exponent] = parts;
  const digits = head + tail;
  const point = 1 + Number(exponent);
  if (point <= 0) return `${sign}0.${"0".repeat(-point)}${digits}`;
  if (point >= digits.length) return `${sign}${digits}${"0".repeat(point - digits.length)}`;
  return `${sign}${digits.slice(0, point)}.${digits.slice(point)}`;
}

/** A value of TOML that is no table: a local date or a float. */
const scalar = (value) => value instanceof LocalDate || value instanceof Decimal;

/** The keys that name a member of every object of JavaScript, which a table may not take. */
const MEMBERS = new Set(["__proto__", "constructor", "prototype"]);

/** A text that the reader does not take, with the line where it stopped. */
export class NotRead extends Error {
  /**
   * @param {number} line from 1
   * @param {string} why
   */
  constructor(line, why) {
    super(`line ${line}: ${why}`);
    this.line = line;
    this.why = why;
  }
}

/** The line on which each table of a document starts, for a reader of the table to name. */
const LINES = new WeakMap();

/**
 * The line on which a table of a document that `read` gave starts: the line of its header, or of
 * the inline table. Null for any other value.
 * @param {unknown} value
 * @returns {number | null}
 */
export function lineOf(value) {
  return typeof value === "object" && value !== null ? (LINES.get(value) ?? null) : null;
}

/** A character of a bare key. */
const BARE = /^[A-Za-z0-9_-]$/;

/** A character that no string and no comment may hold: the controls but the tab. */
const CONTROL = /[\u0000-\u0008\u000a-\u001f\u007f]/;

const ESCAPES = { b: "\b", t: "\t", n: "\n", f: "\f", r: "\r", '"': '"', "\\": "\\" };

class Reader {
  /** @param {string} text */
  constructor(text) {
    this.text = text.startsWith("﻿") ? text.slice(1) : text;
    this.pos = 0;
    this.line = 1;
    /** Arrays made by `[[...]]`, which a later `[[...]]` of the same name extends. */
    this.tableArrays = new WeakSet();
    /** Tables made by a value, which no header extends. */
    this.closed = new WeakSet();
    /** Tables that a header of their own has given. */
    this.defined = new WeakSet();
  }

  /** @param {number} [ahead] */
  peek(ahead = 0) {
    return this.text[this.pos + ahead];
  }

  get done() {
    return this.pos >= this.text.length;
  }

  /**
   * @param {string} why
   * @param {number} [line]
   * @returns {never}
   */
  fail(why, line = this.line) {
    throw new NotRead(line, why);
  }

  blank() {
    while (this.peek() === " " || this.peek() === "\t") this.pos++;
  }

  comment() {
    if (this.peek() !== "#") return;
    while (!this.done && !this.atNewline()) {
      // A CR that ends a line stops the loop with its LF; one that reaches here stands alone.
      if (CONTROL.test(this.peek())) this.fail(this.peek() === "\r" ? "a CR without LF in a comment" : "a control character in a comment");
      this.pos++;
    }
  }

  atNewline() {
    return this.peek() === "\n" || (this.peek() === "\r" && this.peek(1) === "\n");
  }

  newline() {
    if (this.peek() === "\r" && this.peek(1) === "\n") this.pos += 2;
    else if (this.peek() === "\n") this.pos += 1;
    else this.fail("a line ends in CR without LF");
    this.line++;
  }

  /** Spaces, a comment, and the end of the line or of the text. */
  endOfLine() {
    this.blank();
    this.comment();
    if (this.done) return;
    if (this.peek() === "\r" && this.peek(1) !== "\n") this.fail("a line ends in CR without LF");
    if (!this.atNewline()) this.fail(`text after the end of an entry: "${this.peek()}"`);
    this.newline();
  }

  /** Spaces, comments and line ends, as an array may hold between its values. */
  gap() {
    for (;;) {
      this.blank();
      this.comment();
      if (this.atNewline()) this.newline();
      else if (this.peek() === "\r") this.fail("a line ends in CR without LF");
      else return;
    }
  }

  /** @param {string} what */
  expect(what) {
    if (!this.text.startsWith(what, this.pos)) this.fail(`"${what}" was expected`);
    this.pos += what.length;
  }

  key() {
    const c = this.peek();
    let key;
    if (c === '"') key = this.basic();
    else if (c === "'") key = this.literal();
    else {
      const start = this.pos;
      while (!this.done && BARE.test(this.peek())) this.pos++;
      if (this.pos === start) this.fail(c === undefined ? "a key was expected" : `a key was expected at "${c}"`);
      key = this.text.slice(start, this.pos);
    }
    if (MEMBERS.has(key)) this.fail(`a key that names a member of every object: "${key}"`);
    return key;
  }

  /** A key of a value, which is never dotted. */
  plainKey() {
    const key = this.key();
    this.blank();
    if (this.peek() === ".") this.fail(`a dotted key: "${key}."`);
    return key;
  }

  basic() {
    if (this.text.startsWith('"""', this.pos)) this.fail("a multi-line string");
    this.pos++;
    let out = "";
    for (;;) {
      const c = this.peek();
      if (c === undefined || c === "\n" || c === "\r") this.fail("a string ends on its own line");
      this.pos++;
      if (c === '"') return out;
      if (c === "\\") {
        const e = this.peek();
        this.pos++;
        if (e !== undefined && Object.hasOwn(ESCAPES, e)) out += ESCAPES[/** @type {keyof ESCAPES} */ (e)];
        else if (e === "u" || e === "U") {
          const size = e === "u" ? 4 : 8;
          const hex = this.text.slice(this.pos, this.pos + size);
          if (!new RegExp(`^[0-9A-Fa-f]{${size}}$`).test(hex)) this.fail(`an escape \\${e} needs ${size} hex digits`);
          const point = parseInt(hex, 16);
          if (point > 0x10ffff || (point >= 0xd800 && point <= 0xdfff)) this.fail(`an escape that is no character: \\${e}${hex}`);
          out += String.fromCodePoint(point);
          this.pos += size;
        } else this.fail(`an escape that TOML does not have: \\${e ?? ""}`);
      } else {
        if (CONTROL.test(c)) this.fail("a control character in a string");
        out += c;
      }
    }
  }

  literal() {
    if (this.text.startsWith("'''", this.pos)) this.fail("a multi-line string");
    this.pos++;
    const start = this.pos;
    for (;;) {
      const c = this.peek();
      if (c === undefined || c === "\n" || c === "\r") this.fail("a string ends on its own line");
      if (c === "'") break;
      if (CONTROL.test(c)) this.fail("a control character in a string");
      this.pos++;
    }
    const out = this.text.slice(start, this.pos);
    this.pos++;
    return out;
  }

  /** @returns {any} */
  value() {
    const c = this.peek();
    if (c === '"') return this.basic();
    if (c === "'") return this.literal();
    if (c === "[") return this.array();
    if (c === "{") return this.inline();
    const start = this.pos;
    while (!this.done && /[0-9A-Za-z_+\-.:]/.test(this.peek())) this.pos++;
    const word = this.text.slice(start, this.pos);
    if (word === "") this.fail(c === undefined || this.atNewline() ? "a value was expected" : `a value was expected at "${c}"`);
    if (word === "true") return true;
    if (word === "false") return false;
    if (/^\d{4}-\d{2}-\d{2}$/.test(word)) {
      if (this.peek() === " " && /\d/.test(this.peek(1) ?? "")) this.fail(`a date with a time: ${word} ${this.peek(1)}`);
      const [y, m, d] = word.split("-").map(Number);
      const leap = (y % 4 === 0 && y % 100 !== 0) || y % 400 === 0;
      const days = [31, leap ? 29 : 28, 31, 30, 31, 30, 31, 31, 30, 31, 30, 31][m - 1];
      if (days === undefined || d < 1 || d > days) this.fail(`no such day: ${word}`);
      return new LocalDate(word);
    }
    if (/^\d{4}-\d{2}-\d{2}/.test(word) || /^\d{2}:\d{2}/.test(word)) this.fail(`a date with a time, or a time: ${word}`);
    if (/^[+-]?(?:0|[1-9](?:_?\d)*)$/.test(word)) return BigInt(word.replaceAll("_", ""));
    if (/^[+-]?(?:0|[1-9](?:_?\d)*)(?:\.\d(?:_?\d)*)?(?:[eE][+-]?\d(?:_?\d)*)?$/.test(word)) {
      const n = Number(word.replaceAll("_", ""));
      if (!Number.isFinite(n)) this.fail(`a float beyond the numbers: ${word}`);
      return new Decimal(spelled(n));
    }
    if (/^[+-]?(?:inf|nan)$/.test(word)) this.fail(`a float that is no number: ${word}`);
    return this.fail(`a value that the reader does not take: ${word}`);
  }

  array() {
    this.pos++;
    /** @type {any[]} */
    const items = [];
    this.gap();
    while (this.peek() !== "]") {
      if (this.done) this.fail("an array without its end");
      items.push(this.value());
      this.gap();
      if (this.peek() === ",") {
        this.pos++;
        this.gap();
      } else if (this.peek() !== "]") this.fail(`"," or "]" was expected in an array`);
    }
    this.pos++;
    return items;
  }

  inline() {
    const line = this.line;
    this.pos++;
    /** @type {Record<string, any>} */
    const table = {};
    LINES.set(table, line);
    this.closed.add(table);
    this.blank();
    if (this.peek() === "}") {
      this.pos++;
      return table;
    }
    for (;;) {
      if (this.done || this.atNewline()) this.fail("an inline table is written on one line");
      const key = this.plainKey();
      this.expect("=");
      this.blank();
      const value = this.value();
      if (Object.hasOwn(table, key)) this.fail(`the key "${key}" is given twice in one table`);
      table[key] = value;
      this.blank();
      if (this.peek() === ",") {
        this.pos++;
        this.blank();
        if (this.peek() === "}") this.fail("an inline table ends with no comma");
        continue;
      }
      if (this.peek() === "}") {
        this.pos++;
        return table;
      }
      this.fail(`"," or "}" was expected in an inline table`);
    }
  }

  /** The keys of a header, between its brackets. */
  path() {
    /** @type {string[]} */
    const keys = [];
    for (;;) {
      this.blank();
      keys.push(this.key());
      this.blank();
      if (this.peek() !== ".") return keys;
      this.pos++;
    }
  }

  /**
   * The table that a key of a header names inside another, made where it is not there.
   * @param {Record<string, any>} table
   * @param {string} key
   */
  inside(table, key) {
    if (!Object.hasOwn(table, key)) {
      const made = {};
      LINES.set(made, this.line);
      table[key] = made;
      return made;
    }
    const there = table[key];
    if (Array.isArray(there) && this.tableArrays.has(there)) return there[there.length - 1];
    if (typeof there === "object" && there !== null && !Array.isArray(there) && !scalar(there) && !this.closed.has(there)) return there;
    return this.fail(`"${key}" is a value and no table`);
  }

  /** @param {Record<string, any>} root */
  header(root) {
    const line = this.line;
    const many = this.text.startsWith("[[", this.pos);
    this.pos += many ? 2 : 1;
    const keys = this.path();
    this.expect(many ? "]]" : "]");
    let table = root;
    for (const key of keys.slice(0, -1)) table = this.inside(table, key);
    const last = keys[keys.length - 1];
    if (many) {
      /** @type {Record<string, any>} */
      const made = {};
      LINES.set(made, line);
      this.defined.add(made);
      if (!Object.hasOwn(table, last)) {
        const array = [made];
        this.tableArrays.add(array);
        table[last] = array;
      } else if (Array.isArray(table[last]) && this.tableArrays.has(table[last])) table[last].push(made);
      else this.fail(`"${keys.join(".")}" is given before as no array of tables`, line);
      return made;
    }
    if (!Object.hasOwn(table, last)) {
      /** @type {Record<string, any>} */
      const made = {};
      LINES.set(made, line);
      this.defined.add(made);
      table[last] = made;
      return made;
    }
    const there = table[last];
    const open = typeof there === "object" && there !== null && !Array.isArray(there) && !scalar(there) && !this.closed.has(there);
    if (!open || this.defined.has(there)) this.fail(`the table "${keys.join(".")}" is given twice`, line);
    this.defined.add(there);
    LINES.set(there, line);
    return there;
  }

  read() {
    /** @type {Record<string, any>} */
    const root = {};
    LINES.set(root, 1);
    let table = root;
    while (!this.done) {
      this.blank();
      this.comment();
      if (this.done) break;
      if (this.atNewline()) {
        this.newline();
        continue;
      }
      if (this.peek() === "[") table = this.header(root);
      else {
        const line = this.line;
        const key = this.plainKey();
        this.expect("=");
        this.blank();
        const value = this.value();
        if (Object.hasOwn(table, key)) this.fail(`the key "${key}" is given twice in one table`, line);
        table[key] = value;
      }
      this.endOfLine();
    }
    return root;
  }
}

/**
 * The document as plain values: objects, arrays, strings, bigints for whole numbers, `Decimal`s for
 * floats, booleans and `LocalDate`s. An array of tables is an array of objects.
 * @param {string} text
 * @returns {Record<string, any>}
 */
export function read(text) {
  return new Reader(text).read();
}
