// Money of the recount, exact and in whole numbers.
//
// A price is US dollars per million tokens, or per million uses, written as a whole number or as a
// decimal with at most six places, as `docs/concepts/cost.md` gives it. Read as micro-dollars per
// million it is a whole number. A count of tokens times that number is a whole number of millionths
// of a micro-dollar, so a request is summed with no rounding at all, and rounded once, to the
// micro-dollar, half up. The cost of a run is the sum of the rounded costs of its requests.
//
// No floating point is used for money in the recount. A price that a table writes as a float of TOML
// reaches this module as its shortest spelling, a decimal text, as Hive's schema of the table reads
// it. A share, as "within 2 %", is the one place where a ratio is formed, in the comparison with
// Hive, from two whole numbers.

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
  if (typeof dollars === "bigint") {
    if (dollars < 0n) throw new RangeError(`a price is never negative: ${dollars}`);
    return dollars * 1_000_000n;
  }
  if (typeof dollars === "number") {
    if (!Number.isSafeInteger(dollars)) throw new RangeError(`a price that is a number is a whole one: ${dollars}`);
    return microsPerMillion(BigInt(dollars));
  }
  if (typeof dollars !== "string") throw new TypeError(`a price is a decimal text: ${String(dollars)}`);
  const plain = /^(\d+)(?:\.(\d+))?$/.exec(dollars);
  if (plain === null) {
    const negative = /^-\d/.test(dollars);
    throw new RangeError(negative ? `a price is never negative: ${dollars}` : `a price is a plain decimal: "${dollars}"`);
  }
  const places = plain[2] ?? "";
  if (places.length > PLACES) throw new RangeError(`a price has at most ${PLACES} places: "${dollars}"`);
  return BigInt(plain[1]) * 1_000_000n + BigInt(places.padEnd(PLACES, "0"));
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
  if (!Number.isInteger(places) || places < 0 || places > PLACES) throw new RangeError(`places from 0 to ${PLACES}: ${places}`);
  const sign = micros < 0n ? "-" : "";
  const size = micros < 0n ? -micros : micros;
  const step = 10n ** BigInt(PLACES - places);
  const kept = (size + step / 2n) / step;
  if (places === 0) return `${sign}${kept}`;
  const unit = 10n ** BigInt(places);
  const whole = kept / unit;
  const part = String(kept % unit).padStart(places, "0");
  return `${sign}${whole}.${part}`;
}
