// The price table of the recount: read from `prices.toml`, laid over, and asked for the cost of one
// request.
//
// The rules are those of the page, `docs/concepts/cost.md`, section Prices, and of the format of the
// file as its doc in `hive-registry` states it. They are written out here once more, so that the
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
// - The conditions are the fields of the request's usage whose names the table knows: the names of
//   `neutral` and of every `when`. The table decides what a condition is, and nothing else does.
// - A class with no tokens costs nothing, priced or not. A use is priced per million by its unit
//   alone, and a unit with no row makes the cost unknown.
// - The home's table is laid over the shipped one: for each key that the home prices, the home's
//   rows hold from their first day on, and the shipped rows of that key before it. The neutral
//   conditions of both hold.

import { LocalDate, read } from "./toml.mjs";
import { microsPerMillion } from "./money.mjs";

void LocalDate;
void read;
void microsPerMillion;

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
 */

/** @typedef {"no_price" | "two_prices" | "unknown_condition" | "no_use_price"} Unknown */

/**
 * The cost of one request: rounded once, with what each class contributed before the rounding.
 * @typedef {{ known: true, micros: bigint, byClass: Record<ClassName, bigint> } | { known: false, why: Unknown, cls: ClassName | null }} Cost
 */

/**
 * One file of prices as rows. Refuses a file that breaks a rule of the format, naming its line
 * where the reader gave one.
 * @param {string} text
 * @param {string} file
 * @returns {Table}
 */
export function readTable(text, file) {
  void text;
  void file;
  throw new Error("to do: readTable");
}

/**
 * The home's table laid over the shipped one.
 * @param {Table} home
 * @param {Table} shipped
 * @returns {Table}
 */
export function laidOver(home, shipped) {
  void home;
  void shipped;
  throw new Error("to do: laidOver");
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
 * The cost of one request.
 * @param {Table} table
 * @param {Asked} asked
 * @returns {Cost}
 */
export function cost(table, asked) {
  void table;
  void asked;
  throw new Error("to do: cost");
}
