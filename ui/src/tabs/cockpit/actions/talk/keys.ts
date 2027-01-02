// What a key does in the field of a prompt. The field hears its keys itself, and only while the person writes in
// it (`Field.vue`), and asks this table, which names each key that it takes. Every other key is the browser's: with
// Shift, Enter begins a new line, and an arrow moves the caret in the text first
// (`../../../../converse/earlier.ts`).

import type { Step } from "../../../../converse/earlier.ts";

/** What the field does for a key. */
export type Does =
  | "send"
  /** Interrupts the turn that runs, as the button beside the field does. */
  | "interrupt"
  /** Puts the prompt that the person said before into the field, or the one after it. */
  | Step;

/** What is read of a press of a key. */
export interface Press {
  readonly key: string;
  readonly keyCode: number;
  readonly altKey: boolean;
  readonly ctrlKey: boolean;
  readonly metaKey: boolean;
  readonly shiftKey: boolean;
  /** Whether the key belongs to a word that is still being composed, as in Japanese. */
  readonly isComposing: boolean;
}

/** The code that a key has while a word is composed. Safari tells of the Enter that ends the word by it alone. */
const COMPOSING = 229;

const DOES = new Map<string, Does>([
  ["Enter", "send"],
  ["Escape", "interrupt"],
  ["ArrowUp", "before"],
  ["ArrowDown", "after"],
]);

/** What the field does for a press, or `null` where it is left to the browser. `touch`: whether the person writes
 * on a keyboard of the screen, which has no Shift to hold for a new line. Enter begins one there, and the button
 * sends. `turn`: whether a turn runs, which Escape interrupts. Where none runs there is nothing to interrupt. */
export function doesOf(press: Press, touch: boolean, turn: boolean): Does | null {
  if (press.isComposing || press.keyCode === COMPOSING || press.shiftKey || press.altKey || press.ctrlKey || press.metaKey) return null;
  if (touch) return null;
  const does = DOES.get(press.key) ?? null;
  return does === "interrupt" && !turn ? null : does;
}
