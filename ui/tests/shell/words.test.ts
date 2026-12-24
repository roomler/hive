// The figures as words, held to the table of cases of the rules that the terminal cockpit writes
// them by (B16), so that a figure reads alike on every surface. The cases stand in
// `words.cases.json` alone, each an input and the words expected, so that the terminal cockpit and
// the command line can be held to the same table: the figures, the start of the day since which
// the runs that ended today are asked, as the API writes a time, the state of an agent on its card,
// what the panel of runs says of the runs that ended today beside its rows, in the order that it
// says it, and the state of a run, the words of a cache and the name of an account, which every tab
// says alike. This file holds no case of its own.

import assert from "node:assert/strict";
import { readFileSync } from "node:fs";
import { test } from "node:test";

import type { AccountRef, AccountView, AgentOutcome, CacheView, RunView } from "../../src/api/generated.ts";
import {
  accountName,
  agentState,
  cacheWords,
  countdown,
  type CurrentSession,
  dayOf,
  dayStart,
  head,
  money,
  percent,
  runState,
  since,
  span,
  timeOfDay,
} from "../../src/shell/words.ts";
import { endedSaid } from "../../src/tabs/cockpit/model/page.ts";

interface Case<I, W = string | null> {
  input: I;
  words: W;
  why?: string;
}

interface At {
  at: string;
  zone: string;
}

interface Cases {
  money: Case<{ money: number; unpriced: number }>[];
  span: Case<number>[];
  share: Case<number>[];
  countdown: Case<{ now: string; at: string }>[];
  since: Case<{ from: string; now: string }>[];
  day: Case<At>[];
  start: Case<{ day: string; zone: string }>[];
  time: Case<At>[];
  head: Case<At>[];
  agent: Case<{ end: AgentOutcome | null; session: CurrentSession | null; now: string }>[];
  runs: Case<{ shown: number; ended_cut: boolean; left_out?: number }, string[]>[];
  run: Case<{ end: string | null; needs_you: number; at?: string; quiet_since?: string; closes_at?: string; zone?: string }>[];
  cache: Case<{ warm: boolean; cold_at: string; now: string; before: string }>[];
  account: Case<{ accounts: { reference: AccountRef; name: string | null }[]; reference: AccountRef }>[];
}

const CASES = JSON.parse(readFileSync(new URL("words.cases.json", import.meta.url), "utf8")) as Cases;

/** The time of a case, which the table writes as RFC 3339. */
function ms(at: string): number {
  const read = Date.parse(at);
  assert.ok(!Number.isNaN(read), `${at} is no time`);
  return read;
}

const WORDS: { [K in keyof Cases]: (input: Cases[K][number]["input"]) => Cases[K][number]["words"] } = {
  money: (input) => money(input),
  span: (input) => span(input),
  share: (input) => percent(input),
  countdown: (input) => countdown(ms(input.now), ms(input.at)),
  since: (input) => since(ms(input.from), ms(input.now)),
  day: (input) => dayOf(ms(input.at), input.zone),
  start: (input) => new Date(dayStart(input.day, input.zone)).toISOString(),
  time: (input) => timeOfDay(ms(input.at), input.zone),
  head: (input) => head(ms(input.at), input.zone),
  agent: (input) => agentState(input.end, input.session, ms(input.now)).words,
  runs: (input) => {
    const said = endedSaid(input.shown, input.ended_cut, input.left_out);
    return [said.empty, said.foot].filter((words) => words !== null);
  },
  // The table names what each rule reads of a view of the API, and the test makes the rest of it.
  run: (input) =>
    runState(
      {
        run: { end: input.end === null ? null : { at: input.at ?? null, outcome: input.end } },
        needs_you: input.needs_you,
        quiet_since: input.quiet_since ?? null,
        closes_at: input.closes_at ?? null,
      } as unknown as RunView,
      input.zone ?? "UTC",
    ).words,
  cache: (input) => cacheWords({ warm: input.warm, cold_at: input.cold_at } as CacheView, ms(input.now), input.before),
  account: (input) =>
    accountName(
      input.accounts.map((listed) => ({ reference: listed.reference, account: listed.name === null ? null : { name: listed.name } }) as AccountView),
      input.reference,
    ),
};

for (const kind of Object.keys(WORDS) as (keyof Cases)[]) {
  test(`the words of ${kind} are those of the table`, () => {
    const cases = CASES[kind] as Case<never, unknown>[];
    assert.ok(cases.length > 0, `the table holds no case of ${kind}`);
    for (const { input, words, why } of cases) {
      assert.deepEqual((WORDS[kind] as (input: never) => unknown)(input), words, `${kind} of ${JSON.stringify(input)}${why === undefined ? "" : `: ${why}`}`);
    }
  });
}

test("the table holds no kind of words that the page does not write", () => {
  assert.deepEqual(Object.keys(CASES).sort(), Object.keys(WORDS).sort());
});

test("a run read without a zone says the words it said before the quiet run", () => {
  const view = (end: string | null, needs_you: number): RunView =>
    ({
      run: { end: end === null ? null : { at: "2030-01-04T15:02:00.000Z", outcome: end } },
      needs_you,
      quiet_since: "2030-01-04T14:02:00.000Z",
      closes_at: "2030-01-04T15:02:00.000Z",
    }) as unknown as RunView;
  assert.deepEqual(runState(view(null, 0)), { words: "running", tone: "running" });
  assert.deepEqual(runState(view(null, 2)), { words: "needs you (2)", tone: "needs" });
  assert.deepEqual(runState(view("closed", 0)), { words: "closed", tone: "ended" });
});
