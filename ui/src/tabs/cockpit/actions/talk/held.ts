// Whether an item of the conversation is a prompt that the page sent, so that a prompt stands on the page once:
// as sent until the conversation holds it, and then as the line of the conversation alone.
//
// Nothing in a line of the conversation names the command that sent it, so the page goes by who said it, by the
// words and by the time. The words are compared with their line ends as one sign and without the blanks at their
// end. The server may give the start of a long text alone, and then its length decides as well. Where a value of
// the vault was replaced by its handle, what stands around the handles is compared.

import type { Shown, TranscriptItem } from "../../../../api/generated.ts";

/** How far the time of a line may lie before that of the sending, in milliseconds. */
export const EARLIER_MS = 5_000;

const even = (text: string): string => text.replace(/\r\n?/g, "\n").trimEnd();
const bytesOf = (text: string): number => new TextEncoder().encode(text).length;

/** A handle in a text, in square brackets where a sign beside it could be its own. */
const HANDLE = /\[vault:[a-z0-9_/-]+\]|vault:[a-z0-9_/-]+/g;

/** Whether `text` begins with the first of `pieces`, holds the others in their order, and, where `whole`, ends with
 * the last. */
function holds(text: string, pieces: readonly string[], whole: boolean): boolean {
  const [first = "", ...rest] = pieces;
  if (!text.startsWith(first)) return false;
  let at = first.length;
  for (const [n, piece] of rest.entries()) {
    const last = whole && n === rest.length - 1;
    const found = last ? text.length - piece.length : text.indexOf(piece, at);
    if (found < at || !text.startsWith(piece, found)) return false;
    at = found + piece.length;
  }
  return !whole || at === text.length;
}

/** Whether what the conversation shows is what the person sent. */
export function sameWords(sent: string, shown: Shown): boolean {
  const [text, words] = [even(sent), even(shown.text)];
  if (shown.masked > 0) return holds(text, words.split(HANDLE), !shown.cut);
  if (!shown.cut) return text === words;
  return even(sent).startsWith(words) && [bytesOf(sent), bytesOf(text)].includes(shown.bytes);
}

/** Whether an item is a prompt of these words: one that the person gave, or of which the line does not say who
 * gave it. */
export function isPrompt(item: TranscriptItem, sent: string): boolean {
  return (item.by === "person" || item.by === "unstated") && item.content.kind === "words" && sameWords(sent, item.content.text);
}

/** Whether an item came after the sending at `at`, the daemon's time, as far as its line says a time. The harness
 * writes it by the clock of the same node. */
export function cameAfter(item: TranscriptItem, at: number): boolean {
  return item.at == null || Date.parse(item.at) >= at - EARLIER_MS;
}
