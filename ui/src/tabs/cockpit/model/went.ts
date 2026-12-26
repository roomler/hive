// How far an answer came on its way to the session that asked (`went` of the answer in force), as the contract
// of the inbox has it: what the page says of each word, which answered item its session may wait on still, which
// one takes another answer, and when an item is read again. The words are those of the terminal UI.
//
// A word of a later revision comes as it was written, and the page knows nothing of it. The inbox gives its item
// only while the session may wait, so the page says that it does not know how far the answer came, and offers no
// other one.

import type { InboxItemView, InboxItemViewPage, Went } from "../../../api/generated.ts";

/** A word for how far an answer came, by its `kind`. */
export type WentWord = Went["kind"];

/** What the page says of each word that it knows. That the session has the answer, one of them says alone. */
const SAID: Partial<Record<WentWord, string>> = {
  on_its_way: "on its way to the session",
  reached: "the session was given it",
  earlier: "the session was given an earlier answer, and that one stands",
  gone: "the request waits no longer, and Hive gave the session no answer",
  not_reached: "not in the session yet, and given again by itself",
  needs_words: "not given, as the call asks a question, which a yes does not answer",
  another_call: "not given, as the call that waits is not the one that this item shows",
  rule_over: "not given, as the rule stands no more as you confirmed it: you answer",
  unknown: "the session may have it and may not, so look at the session",
};

/** What it says of a word that it does not know. */
export const WENT_NOT_KNOWN = "how far it came is not known to this page, so look at the session";

/** How long an answer may have not reached its session before its item is an alarm, in milliseconds. */
const LATE_AFTER_MS = 60_000;

/** How long after an answer its item is read again every `SOON_MS`, as the contract says, and every `LATER_MS`
 * after that, for as long as the inbox gives it. In milliseconds. */
const FRESH_MS = 30_000;
const SOON_MS = 2_000;
const LATER_MS = 10_000;

/** What the page says of a word. */
export function wentSaid(word: WentWord): string {
  return (Object.hasOwn(SAID, word) ? SAID[word] : undefined) ?? WENT_NOT_KNOWN;
}

/** Whether the page knows a word. */
const isKnown = (word: WentWord): boolean => wentSaid(word) !== WENT_NOT_KNOWN;

/** How far the answer in force of an item came, or `null` where the daemon says nothing of it. */
export function wentOf(item: InboxItemView): WentWord | null {
  return item.answer?.went?.kind ?? null;
}

/** Whether a word may still become another one. */
function mayChange(word: WentWord | null): boolean {
  return word !== null && word !== "reached" && word !== "earlier" && word !== "gone";
}

/** Whether an item was answered and its session may wait on it still. */
export function isUnderWay(item: InboxItemView): boolean {
  return item.state === "answered" && mayChange(wentOf(item));
}

/** Whether an item takes an answer of the person, by its state and the word for how far its answer came: one that is
 * open, one that a rule took, which the person may overturn, and an answered one while its session may wait and the
 * page knows the word. */
export function takesAnswer(state: InboxItemView["state"] | null | undefined, word: WentWord | null | undefined): boolean {
  if (state === "answered") return word != null && mayChange(word) && isKnown(word);
  return state === "open" || state === "taken";
}

/** Whether the answer in force of an item asks something of the person again at `now`: it was not given, nobody knows
 * whether it was, or it has not arrived for a minute. A word that the page does not know may ask something. */
export function calls(item: InboxItemView, now: number): boolean {
  const word = wentOf(item);
  if (word === "not_reached") return now - Date.parse(item.answer!.at) >= LATE_AFTER_MS;
  return mayChange(word) && word !== "on_its_way";
}

/** In how many milliseconds after `now`, the daemon's time, the inbox is read again by itself: the shortest wait of
 * an item of it whose word may still change, or `null` where there is none. */
export function readsAgainIn(page: Pick<InboxItemViewPage, "items">, now: number): number | null {
  const waits = page.items.filter(isUnderWay).map((item) => (now - Date.parse(item.answer!.at) < FRESH_MS ? SOON_MS : LATER_MS));
  return waits.length === 0 ? null : Math.min(...waits);
}
