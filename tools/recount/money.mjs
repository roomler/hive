// Money of the recount, exact and in whole numbers.
//
// A price is US dollars per million tokens, or per million uses, written as a decimal text with at
// most six places, as `docs/concepts/cost.md` gives it. Read as micro-dollars per million it is a
// whole number. A count of tokens times that number is a whole number of millionths of a
// micro-dollar, so a request is summed with no rounding at all, and rounded once, to the
// micro-dollar, half up. The cost of a run is the sum of the rounded costs of its requests.
//
// No floating point is used for money anywhere in the recount. A share, as "within 2 %", is the one
// place where a ratio is formed, in `compare.mjs`, from two whole numbers.

/** Millionths of a micro-dollar in one micro-dollar. */
export const PER_MICRO = 1_000_000n;

/** The most places after the point that a price may have. */
export const PLACES = 6;

/**
 * A price as micro-dollars per million: "12.50" is 12500000n. Refuses a text that is no plain
 * decimal, a negative one, and one with more than six places.
 * @param {string | number | bigint} dollars
 * @returns {bigint}
 */
export function microsPerMillion(dollars) {
  void dollars;
  throw new Error("to do: microsPerMillion");
}

/**
 * The cost of a request in micro-dollars: its millionths rounded once, a half up.
 * @param {bigint} millionths
 * @returns {bigint}
 */
export function roundOnce(millionths) {
  return (millionths + PER_MICRO / 2n) / PER_MICRO;
}

/**
 * Micro-dollars as dollars for a person to read, with the given places, rounded half up.
 * @param {bigint} micros
 * @param {number} [places]
 * @returns {string}
 */
export function dollars(micros, places = 2) {
  void micros;
  void places;
  throw new Error("to do: dollars");
}
