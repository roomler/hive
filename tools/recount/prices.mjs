// The price table of the recount: read from `prices.toml`, laid over, and asked for the cost of one
// request.
//
// The rules are those of the page, `docs/concepts/cost.md`, section Prices, and the format is the
// one that its sketch and the shipped table show. They are written out here once more, so that the
// recount is held to the page and not to the code of Hive:
//
// - A row of tokens holds for one spelling of a model, one class of tokens, the conditions of its
//   `when`, and the prompts longer than its `prompt_above` where it has one. It holds from its day,
//   read as midnight UTC, until a later row of the same key. The key is all of a row but its day and
//   its price.
// - A cache write is a class of its own for each lifetime: `cache_write` of `5m` and of `1h` are two
//   classes.
// - The prompt of a request, which a threshold is held against, is its fresh input, its cache reads
//   and its cache writes of every lifetime together.
// - A row fits a request where it is of the request's model and class, in force at its time, names
//   only conditions that the request meets, and has a threshold that the prompt exceeds or none. Of
//   the fitting rows the price is that of the row which names every condition that each other
//   fitting row names, with a threshold at least as high. Where no fitting row is so, the cost is
//   unknown. The table multiplies nothing.
// - A condition of the request that is not in `neutral` with the same setting has to be named by the
//   row that prices each class with tokens, or the cost is unknown. A request with no tokens and
//   such a condition is unknown too.
// - The conditions that the recount reads from a transcript are the fields of the request's usage
//   whose names the table knows: the names of `neutral` and of every `when`. A request that Hive
//   holds brings the conditions of its billing, and one of them whose name the table does not know
//   is a condition that the table neither prices nor lists as changing no price: its cost is
//   unknown.
// - A request whose uses were not reported, `uses_unreported` of its billing or a count of a use
//   that a transcript gives as null, has an unknown cost, whatever the table prices.
// - A class with no tokens costs nothing, priced or not. A use is priced per million by its unit
//   alone, and a unit with no row makes the cost unknown.
// - The home's table is laid over the shipped one: for each key that the home prices, the home's
//   rows hold from their first day on, and the shipped rows of that key before it. The neutral
//   conditions of both hold.
// - What a file may write is what Hive's schema of the table, `hive-prices.schema.json` of
//   `hive-registry`, lets it write: an amount is a whole number of dollars, a decimal, read by its
//   shortest spelling, or a decimal text, and a model's `window` may be left out.

import { Decimal, LocalDate, NotRead, lineOf, read } from "./toml.mjs";
import { microsPerMillion, roundOnce } from "./money.mjs";

/** The lifetimes that a key of `cache_write` names, in milliseconds. */
export const LIFETIME = { s: 1_000, m: 60_000, h: 3_600_000 };

/**
 * A class of tokens: `input`, `output`, `cache_read`, or `cache_write:<lifetime in ms>`.
 * @typedef {string} ClassName
 */

/** @typedef {{ name: string, setting: string }} Condition */

/**
 * @typedef {object} TokenRow
 * @property {string} model one spelling, exactly as a harness writes it
 * @property {ClassName} cls
 * @property {Condition[]} when sorted by name
 * @property {number | null} promptAbove
 * @property {number} from milliseconds since 1970, midnight UTC of its day
 * @property {number | null} until where a row of the home's table takes its key over
 * @property {bigint} micros micro-dollars per million tokens
 * @property {string} file the file that gave the row, for a person who reads a difference
 */

/**
 * @typedef {object} UseRow
 * @property {string} unit
 * @property {number} from
 * @property {number | null} until
 * @property {bigint} micros micro-dollars per million uses
 * @property {string} file
 */

/**
 * @typedef {object} Table
 * @property {string} asOf the day of the newest file laid in
 * @property {Condition[]} neutral
 * @property {TokenRow[]} tokens
 * @property {UseRow[]} uses
 * @property {Set<string>} conditionNames the names of `neutral` and of every `when`
 * @property {Set<string>} models every spelling that a row names
 * @property {string[]} files
 */

/**
 * Tokens of one request by class. `cacheWrite` maps a lifetime in milliseconds to its tokens.
 * @typedef {{ input: number, output: number, cacheRead: number, cacheWrite: Record<string, number> }} Tokens
 */

/**
 * What the table is asked about one request.
 * @typedef {object} Asked
 * @property {string} model
 * @property {number} at milliseconds since 1970
 * @property {Tokens} tokens
 * @property {Condition[]} conditions
 * @property {Record<string, number>} uses
 * @property {boolean} [usesUnreported]
 */

/** @typedef {"no_price" | "two_prices" | "unknown_condition" | "no_use_price" | "uses_unreported"} Unknown */

/** Every reason of an unknown cost. @type {Unknown[]} */
export const UNKNOWN = ["no_price", "two_prices", "unknown_condition", "no_use_price", "uses_unreported"];

/**
 * The cost of one request: rounded once, with what each class contributed before the rounding.
 * @typedef {{ known: true, micros: bigint, byClass: Record<ClassName, bigint> } | { known: false, why: Unknown, cls: ClassName | null }} Cost
 */

/** A file of prices that the recount does not take, with its file and the line where one is known. */
export class NotTable extends Error {
  /**
   * @param {string} file
   * @param {number | null} line
   * @param {string} why
   */
  constructor(file, line, why) {
    super(line === null ? `${file}: ${why}` : `${file}, line ${line}: ${why}`);
    this.file = file;
    this.line = line;
    this.why = why;
  }
}

/** The classes of tokens that a row names by a plain key. */
const PLAIN = ["input", "output", "cache_read"];

/** A name or a setting of a condition, a spelling of a model and the unit of a use. */
const NAME = /^[^\s\p{C}]+$/u;

/** @param {unknown} value */
const isTable = (value) => typeof value === "object" && value !== null && !Array.isArray(value) && !(value instanceof LocalDate) && !(value instanceof Decimal);

/**
 * The key of a row of tokens: all of it but its day and its price.
 * @param {TokenRow} row
 */
const keyOf = (row) => JSON.stringify([row.model, row.cls, row.when.map((c) => [c.name, c.setting]), row.promptAbove]);

/** @param {UseRow} row */
const unitOf = (row) => row.unit;

/**
 * One file of prices as rows. Refuses a file that breaks a rule of the format, naming its line
 * where the reader gave one.
 * @param {string} text
 * @param {string} file
 * @returns {Table}
 */
export function readTable(text, file) {
  /** @type {Record<string, any>} */
  let doc;
  try {
    doc = read(text);
  } catch (error) {
    if (error instanceof NotRead) throw new NotTable(file, error.line, error.why);
    throw error;
  }
  /**
   * @param {unknown} at
   * @param {string} why
   * @returns {never}
   */
  const fail = (at, why) => {
    throw new NotTable(file, lineOf(at), why);
  };
  /**
   * @param {Record<string, any>} table
   * @param {string[]} keys
   * @param {string} what
   */
  const only = (table, keys, what) => {
    for (const key of Object.keys(table)) if (!keys.includes(key)) fail(table, `${what} has no key "${key}"`);
  };
  /**
   * @param {Record<string, any>} table
   * @param {string} key
   * @returns {Record<string, any>[]}
   */
  const tablesOf = (table, key) => {
    const value = table[key];
    if (value === undefined) return [];
    if (!Array.isArray(value) || !value.every(isTable)) fail(table, `\`${key}\` is an array of tables`);
    return value;
  };
  /**
   * @param {Record<string, any>} table
   * @param {string} key
   */
  const dayOf = (table, key) => {
    const value = table[key];
    if (!(value instanceof LocalDate)) fail(table, `\`${key}\` is a day, YYYY-MM-DD`);
    return value.ms();
  };
  /**
   * @param {Record<string, any>} table
   * @param {string} key
   * @param {unknown} value
   */
  const amountOf = (table, key, value) => {
    try {
      return microsPerMillion(value instanceof Decimal ? value.text : value);
    } catch (error) {
      return fail(table, `\`${key}\`: ${error instanceof Error ? error.message : String(error)}`);
    }
  };

  only(doc, ["as_of", "neutral", "model", "use"], "the table");
  if (!(doc.as_of instanceof LocalDate)) fail(doc, "`as_of` is a day, YYYY-MM-DD");

  /** @type {Condition[]} */
  const neutral = [];
  /** @type {Set<string>} */
  const conditionNames = new Set();
  if (doc.neutral !== undefined) {
    if (!isTable(doc.neutral)) fail(doc, "`neutral` is a table of conditions and their settings");
    for (const [name, value] of Object.entries(doc.neutral)) {
      if (!NAME.test(name)) fail(doc.neutral, `a condition is printable text with no space: "${name}"`);
      const settings = typeof value === "string" ? [value] : value;
      if (!Array.isArray(settings) || settings.length === 0) fail(doc.neutral, `\`neutral\` names one setting of "${name}" at least`);
      const seen = new Set();
      settings.forEach((setting, index) => {
        if (typeof setting !== "string" || !NAME.test(setting)) fail(doc.neutral, `the setting ${index} of "${name}" is printable text with no space`);
        if (seen.has(setting)) fail(doc.neutral, `the setting ${index} of "${name}" is given twice: "${setting}"`);
        seen.add(setting);
        neutral.push({ name, setting });
      });
      conditionNames.add(name);
    }
  }

  /** @type {TokenRow[]} */
  const tokens = [];
  /** @type {Set<string>} */
  const models = new Set();
  /** The line of each row by its key and its day, to name the first of two. */
  const given = new Map();

  for (const model of tablesOf(doc, "model")) {
    only(model, ["names", "window", "price"], "a `[[model]]`");
    const names = model.names;
    if (!Array.isArray(names) || names.length === 0) fail(model, "`names` lists one spelling of the model at least");
    for (const name of names) {
      if (typeof name !== "string" || !NAME.test(name)) fail(model, `a spelling of a model is printable text with no space: ${String(name)}`);
      if (models.has(name)) fail(model, `the spelling "${name}" is written twice in one file`);
      models.add(name);
    }
    if (model.window !== undefined && (typeof model.window !== "bigint" || model.window < 0n)) fail(model, "`window` is a whole number of tokens");

    for (const price of tablesOf(model, "price")) {
      only(price, ["from", "when", "prompt_above", ...PLAIN, "cache_write"], "a `[[model.price]]`");
      const from = dayOf(price, "from");
      /** @type {Condition[]} */
      const when = [];
      if (price.when !== undefined) {
        if (!isTable(price.when)) fail(price, "`when` is a table of conditions and their settings");
        for (const [name, setting] of Object.entries(price.when)) {
          if (!NAME.test(name)) fail(price, `a condition is printable text with no space: "${name}"`);
          if (typeof setting !== "string" || !NAME.test(setting)) fail(price, `the setting of "${name}" is printable text with no space`);
          when.push({ name, setting });
          conditionNames.add(name);
        }
        when.sort((a, b) => (a.name < b.name ? -1 : a.name > b.name ? 1 : 0));
      }
      let promptAbove = null;
      if (price.prompt_above !== undefined) {
        if (typeof price.prompt_above !== "bigint" || price.prompt_above < 0n || price.prompt_above > BigInt(Number.MAX_SAFE_INTEGER)) {
          fail(price, "`prompt_above` is a whole number of tokens");
        }
        promptAbove = Number(price.prompt_above);
      }
      /** @type {[ClassName, bigint][]} */
      const classes = [];
      for (const cls of PLAIN) if (price[cls] !== undefined) classes.push([cls, amountOf(price, cls, price[cls])]);
      if (price.cache_write !== undefined) {
        if (!isTable(price.cache_write)) fail(price, "`cache_write` is a table of lifetimes and prices");
        const lifetimes = new Set();
        for (const [lifetime, amount] of Object.entries(price.cache_write)) {
          const parts = /^(\d+)([smh])$/.exec(lifetime);
          if (parts === null || Number(parts[1]) === 0) fail(price, `a lifetime of a cache write is a whole number and s, m or h: "${lifetime}"`);
          const ms = Number(parts[1]) * LIFETIME[/** @type {"s" | "m" | "h"} */ (parts[2])];
          if (lifetimes.has(ms)) fail(price, `the lifetime "${lifetime}" is given twice`);
          lifetimes.add(ms);
          classes.push([`cache_write:${ms}`, amountOf(price, `cache_write.${lifetime}`, amount)]);
        }
      }
      if (classes.length === 0) fail(price, "a `[[model.price]]` prices one class of tokens at least");
      for (const name of names) {
        for (const [cls, micros] of classes) {
          /** @type {TokenRow} */
          const row = { model: name, cls, when, promptAbove, from, until: null, micros, file };
          const key = `${keyOf(row)}@${from}`;
          if (given.has(key)) {
            fail(price, `two prices of ${name}, ${cls}${when.length ? `, ${when.map((c) => `${c.name} = ${c.setting}`).join(", ")}` : ""} from ${price.from.text}: the first is at line ${given.get(key)}`);
          }
          given.set(key, lineOf(price));
          tokens.push(row);
        }
      }
    }
  }

  /** @type {UseRow[]} */
  const uses = [];
  const units = new Map();
  for (const use of tablesOf(doc, "use")) {
    only(use, ["unit", "from", "per_million"], "a `[[use]]`");
    if (typeof use.unit !== "string" || !NAME.test(use.unit)) fail(use, "`unit` is printable text with no space");
    const from = dayOf(use, "from");
    if (use.per_million === undefined) fail(use, "a `[[use]]` gives `per_million`");
    const key = `${use.unit}@${from}`;
    if (units.has(key)) fail(use, `two prices of the use ${use.unit} from ${use.from.text}: the first is at line ${units.get(key)}`);
    units.set(key, lineOf(use));
    uses.push({ unit: use.unit, from, until: null, micros: amountOf(use, "per_million", use.per_million), file });
  }

  return { asOf: doc.as_of.text, neutral, tokens, uses, conditionNames, models, files: [file] };
}

/**
 * The rows of a lower table that a higher one leaves: for each key that the higher table prices,
 * the lower rows before its first day, and ending there.
 * @template {{ from: number, until: number | null }} Row
 * @param {Row[]} higher
 * @param {Row[]} lower
 * @param {(row: Row) => string} key
 * @returns {Row[]}
 */
function under(higher, lower, key) {
  /** @type {Map<string, number>} */
  const first = new Map();
  for (const row of higher) {
    const k = key(row);
    const day = first.get(k);
    if (day === undefined || row.from < day) first.set(k, row.from);
  }
  /** @type {Row[]} */
  const kept = [];
  for (const row of lower) {
    const day = first.get(key(row));
    if (day === undefined) kept.push(row);
    else if (row.from < day) kept.push({ ...row, until: row.until === null ? day : Math.min(row.until, day) });
  }
  return kept;
}

/**
 * The home's table laid over the shipped one.
 * @param {Table} home
 * @param {Table} shipped
 * @returns {Table}
 */
export function laidOver(home, shipped) {
  /** @type {Condition[]} */
  const neutral = [...shipped.neutral];
  for (const c of home.neutral) if (!neutral.some((n) => n.name === c.name && n.setting === c.setting)) neutral.push(c);
  return {
    asOf: home.asOf > shipped.asOf ? home.asOf : shipped.asOf,
    neutral,
    tokens: [...under(home.tokens, shipped.tokens, keyOf), ...home.tokens],
    uses: [...under(home.uses, shipped.uses, unitOf), ...home.uses],
    conditionNames: new Set([...shipped.conditionNames, ...home.conditionNames]),
    models: new Set([...shipped.models, ...home.models]),
    files: [...shipped.files, ...home.files],
  };
}

/**
 * The prompt of a request: fresh input, cache reads and cache writes of every lifetime.
 * @param {Tokens} tokens
 * @returns {number}
 */
export function promptOf(tokens) {
  return tokens.input + tokens.cacheRead + Object.values(tokens.cacheWrite).reduce((a, b) => a + b, 0);
}

/**
 * The classes of a request that hold tokens, in a fixed order, with their tokens.
 * @param {Tokens} tokens
 * @returns {[ClassName, number][]}
 */
export function classesOf(tokens) {
  /** @type {[ClassName, number][]} */
  const classes = [
    ["input", tokens.input],
    ["output", tokens.output],
    ["cache_read", tokens.cacheRead],
  ];
  const lifetimes = Object.keys(tokens.cacheWrite).sort((a, b) => Number(a) - Number(b));
  for (const ms of lifetimes) classes.push([`cache_write:${ms}`, tokens.cacheWrite[ms]]);
  return classes.filter(([, n]) => n > 0);
}

/**
 * Of rows in force at a time, the one of each key with the latest day: a row holds from its day
 * until a later row of its key, or until a row of the home takes its key over.
 * @template {{ from: number, until: number | null }} Row
 * @param {Row[]} rows
 * @param {number} at
 * @param {(row: Row) => string} key
 * @returns {Row[]}
 */
function inForce(rows, at, key) {
  /** @type {Map<string, Row>} */
  const latest = new Map();
  for (const row of rows) {
    if (!(row.from <= at) || (row.until !== null && !(at < row.until))) continue;
    const k = key(row);
    const before = latest.get(k);
    if (before === undefined || row.from > before.from) latest.set(k, row);
  }
  return [...latest.values()];
}

/**
 * @param {Condition[]} conditions
 * @param {Condition} c
 */
const holds = (conditions, c) => conditions.some((d) => d.name === c.name && d.setting === c.setting);

/**
 * The cost of one request.
 * @param {Table} table
 * @param {Asked} asked
 * @returns {Cost}
 */
export function cost(table, asked) {
  if (asked.usesUnreported === true) return { known: false, why: "uses_unreported", cls: null };
  if (!table.models.has(asked.model)) return { known: false, why: "no_price", cls: null };
  const conditions = asked.conditions;
  const loose = conditions.filter((c) => !holds(table.neutral, c));
  /** @param {TokenRow} row */
  const meets = (row) => row.when.every((w) => holds(conditions, w));
  /** @param {TokenRow} row */
  const names = (row) => loose.every((c) => row.when.some((w) => w.name === c.name));
  const prompt = promptOf(asked.tokens);
  const classes = classesOf(asked.tokens);
  const mine = table.tokens.filter((row) => row.model === asked.model);

  if (classes.length === 0 && loose.length > 0 && !inForce(mine, asked.at, keyOf).some((row) => meets(row) && names(row))) {
    return { known: false, why: "unknown_condition", cls: null };
  }

  let millionths = 0n;
  /** @type {Record<ClassName, bigint>} */
  const byClass = {};
  for (const [cls, n] of classes) {
    const fitting = inForce(
      mine.filter((row) => row.cls === cls),
      asked.at,
      keyOf,
    ).filter((row) => meets(row) && (row.promptAbove === null || prompt > row.promptAbove));
    if (fitting.length === 0) return { known: false, why: "no_price", cls };
    const chosen = fitting.find((row) =>
      fitting.every((other) => other.when.every((w) => holds(row.when, w)) && (row.promptAbove ?? -1) >= (other.promptAbove ?? -1)),
    );
    if (chosen === undefined) return { known: false, why: "two_prices", cls };
    if (!names(chosen)) return { known: false, why: "unknown_condition", cls };
    const part = BigInt(n) * chosen.micros;
    byClass[cls] = part;
    millionths += part;
  }
  for (const unit of Object.keys(asked.uses).sort()) {
    const n = asked.uses[unit];
    if (!(n > 0)) continue;
    const rows = inForce(
      table.uses.filter((row) => row.unit === unit),
      asked.at,
      unitOf,
    );
    const cls = `use:${unit}`;
    if (rows.length === 0) return { known: false, why: "no_use_price", cls };
    const part = BigInt(n) * rows[0].micros;
    byClass[cls] = part;
    millionths += part;
  }
  return { known: true, micros: roundOnce(millionths), byClass };
}
