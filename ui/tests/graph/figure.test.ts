// The parts of what a line of a card says, by which it cuts its words for room and never a figure, and
// which line is drawn in parts.

import assert from "node:assert/strict";
import { test } from "node:test";

import { AGENT_LINE_HOLDS, partsOf, tight } from "../../src/tabs/graph/model/figure.ts";

test("a word with a digit is a figure, any other gives way for room, and the parts one after the other are the whole", () => {
  /** The parts of `said`, a figure in brackets. */
  const marked = (said: string): string => {
    const parts = partsOf(said);
    assert.equal(parts.map((part) => part.text).join(""), said);
    return parts.map((part) => (part.figure ? `[${part.text}]` : part.text)).join("|");
  };
  assert.equal(marked("$1234.56 +120 unpriced"), "[$1234.56 +120]| unpriced");
  assert.equal(marked("$8.22"), "[$8.22]");
  assert.equal(marked("141 req"), "[141]| req");
  assert.equal(marked("tasks 4/6"), "tasks|[ 4/6]");
  assert.equal(marked("waiting <1m"), "waiting|[ <1m]");
  assert.equal(marked("ctx 41%"), "ctx|[ 41%]");
  assert.equal(marked("7h40m of agent time"), "[7h40m]| of agent time");
  assert.equal(marked("g10 of 10, 9 rotations"), "[g10]| of|[ 10, 9]| rotations");
  assert.equal(marked("quiet since 03:55, closes 04:25"), "quiet since|[ 03:55,]| closes|[ 04:25]");
  assert.equal(marked("no session"), "no session");
});

test("a line is drawn in parts where it says more characters than the least width of a card holds", () => {
  assert.equal(tight(["626 req", "$28.13"], AGENT_LINE_HOLDS), false);
  assert.equal(tight(["626 req", "$28.13 +1", "123456"], AGENT_LINE_HOLDS), false, "24 characters with the spaces between");
  assert.equal(tight(["626 req", "$28.13 +1", "1234567"], AGENT_LINE_HOLDS), true);
  assert.equal(tight(["WAITING 1h12m", "tasks 4/60", ""], AGENT_LINE_HOLDS), true, "a word that has given way takes a space");
});
