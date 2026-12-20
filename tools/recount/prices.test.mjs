// The money, the reader of TOML and the price table, each rule of `docs/concepts/cost.md` once.

import { test } from "node:test";
import assert from "node:assert/strict";
import fs from "node:fs";
import { PER_MICRO, dollars, microsPerMillion, roundOnce } from "./money.mjs";
import { Decimal, LocalDate, NotRead, read } from "./toml.mjs";
import { NotTable, cost, laidOver, promptOf, readTable } from "./prices.mjs";

const SHIPPED = new URL("../../crates/hive-registry/src/kinds/prices/shipped.toml", import.meta.url);
const KIT = new URL("./fixtures/kit-prices.toml", import.meta.url);

const DAY = 86_400_000;
const at = (text) => Date.parse(`${text}T12:00:00.000Z`);
const FIVE = String(5 * 60_000);
const HOUR = String(60 * 60_000);

/** Tokens with nothing but what is given. */
const tokens = (given = {}) => ({ input: 0, output: 0, cacheRead: 0, cacheWrite: {}, ...given });

/** A question about one request of the invented model. */
const asked = (given = {}) => ({ model: "example-model-2", at: at("2030-01-09"), tokens: tokens({ input: 1000 }), conditions: [], uses: {}, ...given });

/** The invented table of the page, with its fast row, its threshold and its use. */
const PAGE = `
as_of = 2030-01-01
neutral = { speed = ["standard", "normal"] }

[[model]]
names = ["example-model-2", "example-model-2-20291101"]
window = 200000

[[model.price]]
from = 2029-11-01
input = "3"
output = "15"
cache_read = "0.30"
cache_write = { "5m" = "3.75", "1h" = "6" }

[[model.price]]
from = 2029-11-01
when = { speed = "fast" }
input = "6"
output = "30"

[[model.price]]
from = 2029-11-01
prompt_above = 100000
input = "6"
output = "22.50"

[[use]]
unit = "web_search_requests"
from = 2029-11-01
per_million = "10000"
`;

const page = () => readTable(PAGE, "page.toml");

/** The error that a function throws, for a test to look at. */
function thrown(f) {
  try {
    f();
  } catch (error) {
    return error;
  }
  assert.fail("it was taken");
}

test("a_request_is_rounded_once_and_a_half_goes_up", () => {
  assert.equal(roundOnce(0n), 0n);
  assert.equal(roundOnce(PER_MICRO / 2n - 1n), 0n);
  assert.equal(roundOnce(PER_MICRO / 2n), 1n);
  assert.equal(roundOnce(3n * PER_MICRO), 3n);
  // Five cache reads of the kit's small model and two cache writes: 0.5 and 2.5 micro-dollars.
  // Rounded once they are 3; rounded by class they would be 4.
  assert.equal(roundOnce(500_000n + 2_500_000n), 3n);
  const kit = readTable(fs.readFileSync(KIT, "utf8"), "kit-prices.toml");
  const priced = cost(kit, { model: "fake-model", at: at("2030-01-09"), tokens: tokens({ cacheRead: 5, cacheWrite: { [FIVE]: 2 } }), conditions: [], uses: {} });
  assert.deepEqual(priced, { known: true, micros: 3n, byClass: { cache_read: 500_000n, [`cache_write:${FIVE}`]: 2_500_000n } });
});

test("a_day_of_the_table_starts_at_midnight_utc", () => {
  assert.equal(new LocalDate("2030-01-09").ms(), Date.UTC(2030, 0, 9));
  const table = readTable(`as_of = 2030-01-09\n[[model]]\nnames = ["m"]\nwindow = 1\n[[model.price]]\nfrom = 2030-01-09\ninput = "1"\n`, "day.toml");
  const one = (ms) => cost(table, { model: "m", at: ms, tokens: tokens({ input: 1 }), conditions: [], uses: {} });
  assert.equal(one(Date.UTC(2030, 0, 9) - 1).known, false);
  assert.deepEqual(one(Date.UTC(2030, 0, 9)), { known: true, micros: 1n, byClass: { input: 1_000_000n } });
});

test("the_prompt_holds_input_cache_reads_and_every_cache_write", () => {
  assert.equal(promptOf({ input: 1, output: 1000, cacheRead: 20, cacheWrite: { 300000: 300, 3600000: 4000 } }), 4321);
});

test("a_price_is_a_whole_number_of_micro_dollars_per_million_and_more_places_are_refused", () => {
  assert.equal(microsPerMillion("12.50"), 12_500_000n);
  assert.equal(microsPerMillion("0.000001"), 1n);
  assert.equal(microsPerMillion("3"), 3_000_000n);
  assert.equal(microsPerMillion(3n), 3_000_000n);
  assert.equal(microsPerMillion("0"), 0n);
  for (const refused of ["0.0000001", "1.2345678", "-1", "1e3", "1.", ".5", " 1", "1,5", ""]) {
    assert.throws(() => microsPerMillion(refused), RangeError, refused);
  }
  assert.throws(() => microsPerMillion(1.5), RangeError);
  assert.throws(() => microsPerMillion(-2n), RangeError);
  assert.equal(dollars(120_250n), "0.12");
  assert.equal(dollars(125_000n), "0.13");
  assert.equal(dollars(229_004_999n), "229.00");
  assert.equal(dollars(229_005_000n), "229.01");
  assert.equal(dollars(-125_000n), "-0.13");
  assert.equal(dollars(1n, 6), "0.000001");
  assert.equal(dollars(1_500_000n, 0), "2");
  // A price of seven places is refused where the table gives it, with its line.
  const error = thrown(() => readTable(`as_of = 2030-01-01\n[[model]]\nnames = ["m"]\nwindow = 1\n[[model.price]]\nfrom = 2030-01-01\ninput = "0.0000001"\n`, "seven.toml"));
  assert.ok(error instanceof NotTable);
  assert.equal(error.line, 5);
  assert.match(error.message, /seven\.toml, line 5: `input`: a price has at most 6 places/);
});

test("the_reader_takes_the_shipped_table_and_refuses_what_toml_refuses", () => {
  const shipped = readTable(fs.readFileSync(SHIPPED, "utf8"), "shipped.toml");
  assert.ok(shipped.tokens.length > 0);
  assert.ok(shipped.uses.length > 0);
  assert.match(shipped.asOf, /^\d{4}-\d{2}-\d{2}$/);
  assert.ok(shipped.conditionNames.has("speed"));
  assert.ok(shipped.neutral.some((c) => c.name === "speed" && c.setting === "standard"));
  readTable(fs.readFileSync(KIT, "utf8"), "kit-prices.toml");

  // What the reader takes: the values that a table writes, as TOML gives them.
  const doc = read(
    [
      "# a comment",
      'a = "x\\t\\"y\\" \\u00e9" # after',
      "b = 'C:\\no\\escape'",
      "c = 1_000_000",
      "d = [",
      '  "one", # a comment in an array',
      '  "two",',
      "]",
      'e = { "5m" = "3.75", f = true }',
      "g = 2030-02-28",
      "",
      "[t]",
      "h = -3",
    ].join("\r\n"),
  );
  assert.deepEqual(doc, { a: 'x\t"y" é', b: "C:\\no\\escape", c: 1_000_000n, d: ["one", "two"], e: { "5m": "3.75", f: true }, g: new LocalDate("2030-02-28"), t: { h: -3n } });

  // What TOML refuses, or what a table never needs, each with its line.
  const refused = [
    ["a.b = 1", 1, /a dotted key/],
    ["a = inf", 1, /a float that is no number/],
    ["a = -nan", 1, /a float that is no number/],
    ["a = 1e999", 1, /a float beyond the numbers/],
    ["a = 1.", 1, /does not take/],
    ["a = 01.5", 1, /does not take/],
    ["a = 1__0.5", 1, /does not take/],
    ["a = 2030-01-09T10:00:00Z", 1, /a date with a time/],
    ["a = 2030-01-09 10:00:00", 1, /a date with a time/],
    ["a = 2030-02-30", 1, /no such day/],
    ['a = """x"""', 1, /a multi-line string/],
    ["\na = 'x", 2, /a string ends on its own line/],
    ["a = 01", 1, /does not take/],
    ['a = "\\e"', 1, /an escape that TOML does not have/],
    ["a = { b = 1,\n c = 2 }", 1, /on one line/],
    ["a = { b = 1, }", 1, /no comma/],
    ["a = 1 b = 2", 1, /text after the end/],
    ["a =", 1, /a value was expected/],
    ["x = 1\n[x]", 2, /a value and no table|given twice/],
    ["[t]\n[t]", 2, /the table "t" is given twice/],
    ["[[t]]\n[t]", 2, /given twice/],
    ["[t]\n[[t]]", 2, /no array of tables/],
    ["a = 1\rb = 2", 1, /CR without LF/],
    ["# a comment\r with a CR alone\na = 1", 1, /a CR without LF in a comment/],
    ["a = 1 # a comment\r\nb = 2 # and a CR\r alone", 2, /a CR without LF in a comment/],
    ["a = [1, 2", 1, /without its end|was expected/],
  ];
  for (const [text, line, why] of refused) {
    const error = thrown(() => read(text));
    assert.ok(error instanceof NotRead, text);
    assert.equal(error.line, line, text);
    assert.match(error.message, why, text);
  }
});

test("a_key_given_twice_in_one_table_is_refused_with_its_line", () => {
  for (const [text, line] of [
    ["a = 1\nb = 2\na = 3", 3],
    ["[[model]]\nnames = []\n\nnames = []", 4],
    ["a = { b = 1, b = 2 }", 1],
  ]) {
    const error = thrown(() => read(text));
    assert.ok(error instanceof NotRead, text);
    assert.equal(error.line, line, text);
    assert.match(error.why, /is given twice in one table/);
  }
  // A float is kept as its shortest spelling, which is how Hive's schema reads an amount.
  assert.deepEqual(read("a = 1.5\nb = 1e3\nc = 0.30\nd = 1_000.25\ne = 2.5e-6\nf = -0.0\ng = 1e21\nh = +3.75"), {
    a: new Decimal("1.5"),
    b: new Decimal("1000"),
    c: new Decimal("0.3"),
    d: new Decimal("1000.25"),
    e: new Decimal("0.0000025"),
    f: new Decimal("-0"),
    g: new Decimal("1000000000000000000000"),
    h: new Decimal("3.75"),
  });
  // In two tables of an array the same key is no key given twice.
  assert.deepEqual(read("[[u]]\na = 1\n[[u]]\na = 2").u, [{ a: 1n }, { a: 2n }]);
  // Two prices of one key from one day are refused at the second, naming the first.
  const twice = `as_of = 2030-01-01\n[[model]]\nnames = ["m"]\nwindow = 1\n\n[[model.price]]\nfrom = 2030-01-01\ninput = "1"\n\n[[model.price]]\nfrom = 2030-01-01\ninput = "2"\n`;
  const error = thrown(() => readTable(twice, "twice.toml"));
  assert.ok(error instanceof NotTable);
  assert.equal(error.line, 10);
  assert.match(error.why, /two prices of m, input from 2030-01-01: the first is at line 6/);
  // A spelling written twice in one file is refused.
  assert.match(thrown(() => readTable(`as_of = 2030-01-01\n[[model]]\nnames = ["m", "m"]\nwindow = 1\n`, "names.toml")).why, /written twice/);
});

test("a_key_that_names_a_member_of_every_object_is_refused_with_its_line", () => {
  for (const key of ["__proto__", "constructor", "prototype"]) {
    for (const [text, line] of [
      [`${key} = 1`, 1],
      [`"${key}" = 1`, 1],
      [`a = 1\n'${key}' = 1`, 2],
      [`a = { ${key} = { input = "9" } }`, 1],
      [`[${key}]`, 1],
      [`[t.${key}]`, 1],
      [`[[${key}]]`, 1],
    ]) {
      const error = thrown(() => read(text));
      assert.ok(error instanceof NotRead, text);
      assert.equal(error.line, line, text);
      assert.match(error.why, /a key that names a member of every object/, text);
    }
  }
  // The price that a member key would lay under every row of a table never reaches it.
  const proto = `as_of = 2030-01-01\n[[model]]\nnames = ["m"]\n[[model.price]]\nfrom = 2030-01-01\n__proto__ = { input = "9" }\noutput = "1"\n`;
  const error = thrown(() => readTable(proto, "proto.toml"));
  assert.ok(error instanceof NotTable);
  assert.equal(error.line, 6);
});

test("a_table_is_read_as_hive_s_schema_of_the_table_allows_it", () => {
  // A home table without `window`, with amounts written as decimals, as whole numbers and as
  // decimal texts: each is taken, and each prices as its text would.
  const home = readTable(
    `as_of = 2030-06-01
[[model]]
names = ["example-model-2"]
[[model.price]]
from = 2030-03-01
input = 2.5
output = 12
cache_read = 0.30
cache_write = { "5m" = 3.75, "1h" = "6" }
[[model]]
names = ["example-model-3"]
window = 0
[[model.price]]
from = 2030-03-01
input = 1e-6
[[use]]
unit = "web_search_requests"
from = 2030-03-01
per_million = 5_000.0
`,
    "home.toml",
  );
  const table = laidOver(home, page());
  // 1,000 input at $2.50, 100 output at $12, 1,000 cache reads at $0.30, 100 five-minute writes at
  // $3.75 and 100 hour writes at $6: 2,500 + 1,200 + 300 + 375 + 600 = 4,975 micro-dollars.
  const all = tokens({ input: 1000, output: 100, cacheRead: 1000, cacheWrite: { [FIVE]: 100, [HOUR]: 100 } });
  assert.deepEqual(cost(table, asked({ at: at("2030-04-01"), tokens: all })), {
    known: true,
    micros: 4975n,
    byClass: { input: 2_500_000_000n, output: 1_200_000_000n, cache_read: 300_000_000n, [`cache_write:${FIVE}`]: 375_000_000n, [`cache_write:${HOUR}`]: 600_000_000n },
  });
  // Before the home's day the page's rows hold: $3 an input token per million.
  assert.equal(cost(table, asked({ at: at("2030-02-01") })).micros, 3000n);
  // A millionth of a dollar per million is one millionth of a micro-dollar a token: 1,000,000 tokens are 1.
  assert.equal(cost(table, asked({ model: "example-model-3", at: at("2030-04-01"), tokens: tokens({ input: 1_000_000 }) })).micros, 1n);
  assert.equal(cost(table, asked({ at: at("2030-04-01"), tokens: tokens(), uses: { web_search_requests: 2 } })).micros, 10_000n);
  // A decimal of seven places and a negative one are refused at the line of their row, and so is a
  // window that is no whole number.
  for (const [text, why] of [
    ["input = 1.2345678", /`input`: a price has at most 6 places/],
    ["input = -1.5", /`input`: a price is never negative/],
    ["input = 1e-7", /`input`: a price has at most 6 places/],
  ]) {
    const error = thrown(() => readTable(`as_of = 2030-01-01\n[[model]]\nnames = ["m"]\n[[model.price]]\nfrom = 2030-01-01\n${text}\n`, "decimal.toml"));
    assert.ok(error instanceof NotTable, text);
    assert.equal(error.line, 4, text);
    assert.match(error.why, why, text);
  }
  for (const window of ["-1", "1.5", '"200000"']) {
    const error = thrown(() => readTable(`as_of = 2030-01-01\n[[model]]\nnames = ["m"]\nwindow = ${window}\n`, "window.toml"));
    assert.match(error.why, /`window` is a whole number of tokens/, window);
  }
});

test("a_row_holds_from_its_day_until_a_later_row_of_its_key", () => {
  const table = readTable(
    `as_of = 2030-01-01
[[model]]
names = ["m"]
window = 1
[[model.price]]
from = 2029-01-01
input = "1"
[[model.price]]
from = 2030-01-01
input = "2"
[[model.price]]
from = 2030-01-01
when = { speed = "fast" }
input = "4"
`,
    "days.toml",
  );
  const one = (day, conditions = []) => cost(table, { model: "m", at: at(day), tokens: tokens({ input: 1 }), conditions, uses: {} });
  assert.equal(one("2028-12-31").known, false);
  assert.equal(one("2029-06-01").micros, 1n);
  assert.equal(one("2029-12-31").micros, 1n);
  assert.equal(one("2030-01-01").micros, 2n);
  assert.equal(one("2031-01-01").micros, 2n);
  // A row of another key does not end the first: fast is a key of its own.
  assert.equal(one("2030-06-01", [{ name: "speed", setting: "fast" }]).micros, 4n);
  assert.deepEqual(one("2029-06-01", [{ name: "speed", setting: "fast" }]), { known: false, why: "unknown_condition", cls: "input" });
});

test("of_the_fitting_rows_the_most_specific_prices_and_two_alike_are_unknown", () => {
  const table = page();
  const fast = [{ name: "speed", setting: "fast" }];
  // Fast mode alone: its own row names every condition that the plain row names.
  assert.deepEqual(cost(table, asked({ conditions: fast })), { known: true, micros: 6000n, byClass: { input: 6_000_000_000n } });
  // Fast mode and a long prompt: the fast row and the long row fit, and neither names all of the
  // other, so the table multiplies nothing and the cost is unknown.
  assert.deepEqual(cost(table, asked({ conditions: fast, tokens: tokens({ input: 150_000 }) })), { known: false, why: "two_prices", cls: "input" });
  // A row for both makes it known.
  const both = readTable(`${PAGE}\n[[model.price]]\nfrom = 2029-11-01\nwhen = { speed = "fast" }\nprompt_above = 100000\ninput = "12"\n`, "both.toml");
  assert.deepEqual(cost(both, asked({ conditions: fast, tokens: tokens({ input: 150_000 }) })), { known: true, micros: 1_800_000n, byClass: { input: 1_800_000_000_000n } });
  // A class that the fast row leaves out falls to the plain row, which does not name fast.
  assert.deepEqual(cost(table, asked({ conditions: fast, tokens: tokens({ input: 10, cacheRead: 10 }) })), { known: false, why: "unknown_condition", cls: "cache_read" });
});

test("a_threshold_prices_only_a_prompt_above_it", () => {
  const table = page();
  // The prompt is input, cache reads and cache writes: 100,000 exactly is not above it.
  const at100k = tokens({ input: 40_000, cacheRead: 50_000, cacheWrite: { [FIVE]: 10_000 }, output: 1000 });
  const below = cost(table, asked({ tokens: at100k }));
  assert.equal(below.byClass.input, 40_000n * 3_000_000n);
  assert.equal(below.byClass.output, 1000n * 15_000_000n);
  const above = cost(table, asked({ tokens: { ...at100k, input: 40_001 } }));
  assert.equal(above.byClass.input, 40_001n * 6_000_000n);
  assert.equal(above.byClass.output, 1000n * 22_500_000n);
  // The long row prices no cache class, so those stay at the plain row.
  assert.equal(above.byClass.cache_read, 50_000n * 300_000n);
  assert.equal(above.byClass[`cache_write:${FIVE}`], 10_000n * 3_750_000n);
});

test("a_condition_that_is_not_neutral_needs_a_row_that_names_it", () => {
  const table = page();
  // A neutral setting changes nothing, whichever of its words a harness writes.
  for (const setting of ["standard", "normal"]) assert.equal(cost(table, asked({ conditions: [{ name: "speed", setting }] })).micros, 3000n);
  // A setting that is neither neutral nor named by a row is unknown, with tokens and without.
  assert.deepEqual(cost(table, asked({ conditions: [{ name: "speed", setting: "turbo" }] })), { known: false, why: "unknown_condition", cls: "input" });
  assert.deepEqual(cost(table, asked({ conditions: [{ name: "speed", setting: "turbo" }], tokens: tokens() })), { known: false, why: "unknown_condition", cls: null });
  // Without tokens a setting that a row names is no unknown.
  assert.deepEqual(cost(table, asked({ conditions: [{ name: "speed", setting: "fast" }], tokens: tokens() })), { known: true, micros: 0n, byClass: {} });
});

test("a_condition_of_a_billing_that_the_table_does_not_name_is_unknown", () => {
  const table = page();
  assert.ok(!table.conditionNames.has("service_tier"));
  assert.deepEqual(cost(table, asked({ conditions: [{ name: "service_tier", setting: "priority" }] })), { known: false, why: "unknown_condition", cls: "input" });
});

test("a_request_whose_uses_were_not_reported_is_unknown_whatever_the_table_prices", () => {
  const table = page();
  assert.deepEqual(cost(table, asked({ usesUnreported: true })), { known: false, why: "uses_unreported", cls: null });
  assert.deepEqual(cost(table, asked({ usesUnreported: true, tokens: tokens(), uses: {} })), { known: false, why: "uses_unreported", cls: null });
  assert.equal(cost(table, asked({ usesUnreported: false })).micros, 3000n);
});

test("a_class_with_no_tokens_costs_nothing_priced_or_not", () => {
  const table = page();
  // The fast row prices no cache read; a fast request with no cache reads is still known.
  assert.deepEqual(cost(table, asked({ conditions: [{ name: "speed", setting: "fast" }], tokens: tokens({ input: 10, cacheRead: 0, cacheWrite: { [HOUR]: 0 } }) })), {
    known: true,
    micros: 60n,
    byClass: { input: 60_000_000n },
  });
  // A request with no tokens at all costs nothing.
  assert.deepEqual(cost(table, asked({ tokens: tokens() })), { known: true, micros: 0n, byClass: {} });
  // A lifetime with no row is unknown once it holds tokens.
  assert.deepEqual(cost(table, asked({ tokens: tokens({ cacheWrite: { 60000: 5 } }) })), { known: false, why: "no_price", cls: "cache_write:60000" });
});

test("a_use_is_priced_per_million_and_an_unpriced_unit_is_unknown", () => {
  const table = page();
  // $10,000 per million searches is one cent a search: 10,000 micro-dollars.
  assert.deepEqual(cost(table, asked({ tokens: tokens(), uses: { web_search_requests: 3 } })), {
    known: true,
    micros: 30_000n,
    byClass: { "use:web_search_requests": 30_000_000_000n },
  });
  assert.equal(cost(table, asked({ uses: { web_search_requests: 1 } })).micros, 13_000n);
  assert.equal(cost(table, asked({ uses: { web_fetch_requests: 0 } })).micros, 3000n);
  assert.deepEqual(cost(table, asked({ uses: { web_fetch_requests: 1 } })), { known: false, why: "no_use_price", cls: "use:web_fetch_requests" });
});

test("the_home_table_holds_from_its_first_day_and_the_shipped_rows_before_it", () => {
  const home = readTable(
    `as_of = 2030-06-01
neutral = { speed = "slow" }
[[model]]
names = ["example-model-2"]
window = 200000
[[model.price]]
from = 2030-03-01
input = "2"
[[model.price]]
from = 2030-06-01
input = "1"
[[use]]
unit = "web_search_requests"
from = 2030-03-01
per_million = "5000"
`,
    "home.toml",
  );
  const table = laidOver(home, page());
  assert.equal(table.asOf, "2030-06-01");
  assert.deepEqual(table.files, ["page.toml", "home.toml"]);
  const input = (day) => cost(table, asked({ at: at(day) })).micros;
  assert.equal(input("2030-02-28"), 3000n);
  assert.equal(input("2030-03-01"), 2000n);
  assert.equal(input("2030-06-01"), 1000n);
  // A spelling that the home does not price keeps the shipped rows on every day.
  assert.equal(cost(table, asked({ model: "example-model-2-20291101", at: at("2030-07-01") })).micros, 3000n);
  // A key that the home does not price keeps its shipped rows: output is still the page's.
  assert.equal(cost(table, asked({ at: at("2030-07-01"), tokens: tokens({ output: 1000 }) })).micros, 15_000n);
  // The uses are laid over by their unit in the same way.
  assert.equal(cost(table, asked({ at: at("2030-02-01"), tokens: tokens(), uses: { web_search_requests: 1 } })).micros, 10_000n);
  assert.equal(cost(table, asked({ at: at("2030-04-01"), tokens: tokens(), uses: { web_search_requests: 1 } })).micros, 5000n);
  // The neutral settings of both hold.
  for (const setting of ["standard", "normal", "slow"]) assert.equal(cost(table, asked({ at: at("2030-02-01"), conditions: [{ name: "speed", setting }] })).micros, 3000n);
  // A shipped row from after the home's first day of its key is the home's to price, not the shipped one's.
  const later = laidOver(home, readTable(`${PAGE}\n[[model.price]]\nfrom = 2030-04-01\ninput = "9"\n`, "later.toml"));
  assert.equal(cost(later, asked({ at: at("2030-04-15") })).micros, 2000n);
  assert.equal(at("2030-04-15") - at("2030-04-14"), DAY);
});

test("a_model_that_no_row_names_is_unknown_and_never_free", () => {
  const table = page();
  assert.deepEqual(cost(table, asked({ model: "example-model-9" })), { known: false, why: "no_price", cls: null });
  assert.deepEqual(cost(table, asked({ model: "example-model-9", tokens: tokens() })), { known: false, why: "no_price", cls: null });
  // A model of the table before its first row is unknown too.
  assert.deepEqual(cost(table, asked({ at: at("2029-10-31") })), { known: false, why: "no_price", cls: "input" });
});

test("the_shipped_table_prices_requests_as_they_are_worked_by_hand", () => {
  const shipped = readTable(fs.readFileSync(SHIPPED, "utf8"), "shipped.toml");
  const at2030 = at("2030-01-09");
  const standard = [
    { name: "service_tier", setting: "standard" },
    { name: "speed", setting: "standard" },
    { name: "inference_geo", setting: "global" },
  ];
  // Opus 5.5 at $4, $20, $0.20 and $8 for an hour's cache write, per million: 2 x 4 + 221 x 20 +
  // 17,508 x 0.20 + 7,176 x 8 = 8 + 4,420 + 3,501.6 + 57,408 = 65,337.6 micro-dollars, 65,338 once rounded.
  const opus = { model: "claude-opus-5-5", at: at2030, tokens: tokens({ input: 2, output: 221, cacheRead: 17_508, cacheWrite: { [HOUR]: 7_176 } }), conditions: standard, uses: {} };
  assert.deepEqual(cost(shipped, opus), {
    known: true,
    micros: 65_338n,
    byClass: { input: 8_000_000n, output: 4_420_000_000n, cache_read: 3_501_600_000n, [`cache_write:${HOUR}`]: 57_408_000_000n },
  });
  // In fast mode every class doubles: 130,675.2, so 130,675.
  const fast = standard.map((c) => (c.name === "speed" ? { name: "speed", setting: "fast" } : c));
  assert.equal(cost(shipped, { ...opus, conditions: fast }).micros, 130_675n);
  // A setting that the table neither prices nor names neutral is unknown, and so is a model that it does not name.
  assert.deepEqual(cost(shipped, { ...opus, conditions: [...standard.slice(0, 2), { name: "inference_geo", setting: "us" }] }), { known: false, why: "unknown_condition", cls: "input" });
  assert.deepEqual(cost(shipped, { ...opus, conditions: [{ name: "service_tier", setting: "priority" }] }), { known: false, why: "unknown_condition", cls: "input" });
  assert.deepEqual(cost(shipped, { ...opus, model: "claude-opus-5-5-20300101" }), { known: false, why: "no_price", cls: null });
  // Haiku 5.5 over 100,000 tokens of prompt, counting cache reads: 1,000 x 0.50 + 500 x 2.50 +
  // 120,000 x 0.05 = 500 + 1,250 + 6,000 = 7,750. At 100,000 exactly the lower row holds:
  // 10 x 0.50 + 100,000 x 0.01 = 1,005.
  const haiku = { model: "claude-haiku-5-5", at: at2030, tokens: tokens({ input: 1_000, output: 500, cacheRead: 120_000 }), conditions: standard, uses: {} };
  assert.equal(cost(shipped, haiku).micros, 7_750n);
  assert.equal(cost(shipped, { ...haiku, tokens: tokens({ output: 10, cacheRead: 100_000 }) }).micros, 1_005n);
  // Three searches at $10,000 per million are 30,000 micro-dollars, and a fetch costs nothing beyond its tokens.
  assert.equal(cost(shipped, { ...haiku, tokens: tokens(), uses: { web_search_requests: 3, web_fetch_requests: 2 } }).micros, 30_000n);
});
