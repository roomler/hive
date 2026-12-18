// The findings of the detectors about a run, on the cards that they concern, from the view of the
// findings of the API (`findings.list`, D3): each item carries the sentence that its detector makes
// and whether its detector is shown, which only the server can say, since the sentence is made in
// Rust and never stored, and which detectors show depends on the ratings of the home.
//
// - A finding that names an agent of the tree stands on that agent's card. One that names no agent,
//   or an agent that the tree does not hold, stands on the run card.
// - Its numbers are written in the shell's words by their unit: `cost $4.10`, `share 46%`.
// - A finding whose detector is not shown is kept, and the card says it apart, where the person asks
//   for it: a card counts the shown findings alone, and says no count where it shows none.
// - The page asks the findings of its run alone. A finding of another run that an answer holds is
//   left out and counted, never drawn on a card of this run.

import type { Api } from "../../../api/client.ts";
import type { FindingView, FindingViewPage, Measure, RunId } from "../../../api/generated.ts";
import { money, percent, span } from "../../../shell/words.ts";
import { count } from "./card.ts";

/** The most findings that one answer gives, which the page asks at once. */
export const FINDINGS_MOST = 1_000;

/** The words of one finding. */
export interface FindingWords {
  /** The id of the event that records it. */
  id: string;
  detector: string;
  /** The sentence of its detector. */
  statement: string;
  /** What it is about: `cost`, `time`, `reliability` and the other topics, as the record names it. */
  about: string;
  /** What it is about by the name that a harness gave it, as a tool, or `null`. */
  subject: string | null;
  /** Its numbers, each its name and its value in the shell's words, the one that it states first. */
  numbers: string[];
  /** `rests on 12 events`, or nothing where no event was counted. */
  restsOn: string;
  /** Whether its detector is shown. */
  shown: boolean;
}

/** The findings of a run, by the card that they stand on: an agent's id, or the run's id for the run
 * card. */
export interface Findings {
  byCard: Map<string, FindingWords[]>;
  /** Whether more findings are about the run than the answer holds. */
  more: boolean;
  /** How many findings of another run the answer held, which no card shows. */
  others: number;
}

/** The findings about `run`, newest first, as many as one answer gives. */
export function loadFindings(api: Api, run: RunId, signal?: AbortSignal): Promise<FindingViewPage> {
  return api.get("findings.list", { query: { run, limit: FINDINGS_MOST } }, signal);
}

/** The findings of `page` on the cards of `run`, whose tree holds the agents `agents`. Each card
 * keeps the order of the answer, newest first. */
export function findingsOf(run: RunId, page: FindingViewPage, agents: ReadonlySet<string>): Findings {
  const byCard = new Map<string, FindingWords[]>();
  let others = 0;
  for (const view of page.items) {
    if (view.run !== run) {
      others += 1;
      continue;
    }
    const card = view.agent != null && agents.has(view.agent) ? view.agent : run;
    const list = byCard.get(card) ?? [];
    list.push(wordsOf(view));
    byCard.set(card, list);
  }
  return { byCard, more: page.next != null, others };
}

/** The findings that a card shows: those whose detector is shown. */
export function countOf(findings: Findings | null, card: string): number {
  return findings?.byCard.get(card)?.filter((one) => one.shown).length ?? 0;
}

/** What a card says of the findings that it shows: `1 finding`, `3 findings`, or nothing where it
 * shows none. */
export function countWords(n: number): string {
  return n === 0 ? "" : count(n, "finding");
}

/** The words of one finding. */
export function wordsOf(view: FindingView): FindingWords {
  return {
    id: view.event,
    detector: view.detector,
    statement: view.statement,
    about: view.about,
    subject: view.subject ?? null,
    numbers: view.numbers.map((number) => `${number.name} ${measure(number.value)}`),
    restsOn: view.rests_on === 0 ? "" : `rests on ${count(view.rests_on, "event")}`,
    shown: view.shown,
  };
}

/** A measure in the shell's words by its unit. */
export function measure(value: Measure): string {
  switch (value.kind) {
    case "money":
      return money({ money: value.money, unpriced: 0 });
    case "duration":
      return span(value.duration);
    case "tokens":
      return `${value.tokens} tokens`;
    case "count":
      return String(value.count);
    case "share":
      return percent(value.share);
  }
}
