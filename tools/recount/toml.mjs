// A reader of the part of TOML that a price table uses, and of no more.
//
// It reads comments, blank lines, `key = value` at the top and in tables, the arrays of tables
// `[[model]]`, `[[model.price]]` and `[[use]]`, and a table `[name]`. A value is a basic string with
// its escapes, a literal string, a whole number with `_` between digits, `true` or `false`, a local
// date `YYYY-MM-DD`, an array over one line or several, or an inline table. A key is bare or quoted.
// Anything else is refused with the number of its line: a dotted key, a date with a time, a float,
// a multi-line string. A key given twice in one table is refused, as TOML refuses it.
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

/**
 * The document as plain values: objects, arrays, strings, bigints for whole numbers, booleans and
 * `LocalDate`s. An array of tables is an array of objects.
 * @param {string} text
 * @returns {Record<string, any>}
 */
export function read(text) {
  void text;
  throw new NotRead(1, "to do: the reader");
}
