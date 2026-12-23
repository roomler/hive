// Items of a conversation for the tests of this folder, all of invented words.

import type { ItemContent, SaidBy, Shown, TranscriptItem, TranscriptPage } from "../../src/api/generated.ts";

/** A text that the server gives whole. */
export function shown(text: string, more: Partial<Shown> = {}): Shown {
  return { text, bytes: new TextEncoder().encode(text).length, cut: false, masked: 0, ...more };
}

export function item(id: string, content: ItemContent, by: SaidBy = "agent"): TranscriptItem {
  return { id, at: "2030-01-04T22:14:00.000Z", by, request: null, content };
}

/** The words of the line `n`. */
export function line(n: number): TranscriptItem {
  return item(`${n}.0`, { kind: "words", text: shown(`Line ${n} of the count.`) });
}

/** The lines from `from` to `to`. */
export function lines(from: number, to: number): TranscriptItem[] {
  return Array.from({ length: Math.max(0, to - from + 1) }, (_, n) => line(from + n));
}

export function page(items: TranscriptItem[], more: Partial<TranscriptPage> = {}): TranscriptPage {
  return { at: "2030-01-04T22:14:00.000Z", session: "s", agent: null, unread: null, items, older: null, held_back: null, newer: "9.a", passed: 0, unfinished: 0, ...more };
}
