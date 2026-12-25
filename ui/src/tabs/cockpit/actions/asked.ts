// A question that a session asks the person with the tool of its harness, and the one text that answers it.
//
// The harness asks for such a call as it asks for a permission, so its item of the inbox is of that kind. The
// daemon tells the two apart by the first option: `answer` in the place of `allow`. A yes alone answers nothing, so
// none is offered. The call may ask several questions, and one text answers all of them.
//
// The questions and their choices stand in the last line of the question of the item, as the input of the call. They
// are the words of an agent. Where that line does not read as questions, or holds more than is drawn here, the text
// is shown as it is: nothing of it is left out without a word.

import { plain } from "../model/page.ts";
import type { Text } from "../model/rows.ts";

/** The words of the first option of such an item. */
export const ANSWER = "answer";

/** A choice of a question. */
export interface Choice {
  label: Text;
  description: Text | null;
}

/** One question of a call. */
export interface AskedQuestion {
  /** A word or two for it, or `null`. */
  header: Text | null;
  question: Text;
  choices: Choice[];
  /** Whether more than one may be chosen. */
  several: boolean;
}

/** The questions of a call, and whether it holds more than they say. */
export interface Asks {
  questions: AskedQuestion[];
  more: boolean;
}

type Members = Record<string, unknown>;
const isObject = (value: unknown): value is Members => typeof value === "object" && value !== null && !Array.isArray(value);
const textOf = (text: string): Text => ({ words: plain({ text, cut: false }), cut: false });
/** A member that is a text, or `null` where it is not there. Of another type it is a mistake of the call. */
function textAt(of: Members, name: string): Text | null {
  const value = of[name];
  if (value === undefined || value === null) return null;
  if (typeof value !== "string") throw new Error(`${name} is no text`);
  return textOf(value);
}
const beside = (of: Members, ...known: string[]): boolean => Object.keys(of).some((name) => !known.includes(name));

/** The questions that the text of an item holds, or `null` where its last line does not read as such. */
export function asksOf(text: string): Asks | null {
  try {
    const call: unknown = JSON.parse(text.slice(text.lastIndexOf("\n") + 1));
    if (!isObject(call) || !Array.isArray(call.questions) || call.questions.length === 0) return null;
    let more = beside(call, "questions");
    const questions = call.questions.map((one: unknown): AskedQuestion => {
      if (!isObject(one)) throw new Error("a question is no object");
      more ||= beside(one, "question", "header", "options", "multiSelect");
      const question = textAt(one, "question");
      const options: unknown = one.options ?? [];
      if (question === null || !Array.isArray(options)) throw new Error("a question with no words, or whose choices are no list");
      const choices = options.map((option: unknown): Choice => {
        if (!isObject(option)) throw new Error("a choice is no object");
        more ||= beside(option, "label", "description");
        const label = textAt(option, "label");
        if (label === null) throw new Error("a choice with no words");
        return { label, description: textAt(option, "description") };
      });
      return { header: textAt(one, "header"), question, choices, several: one.multiSelect === true };
    });
    return { questions, more };
  } catch {
    return null;
  }
}

/** What stands over the questions of a call. */
export function askSaid(asks: Asks | null): string {
  const count = asks?.questions.length ?? 1;
  return `The session asks you.${count > 1 ? ` It asks ${count} questions in one call, and one text answers all of them.` : ""}`;
}

/** The choices that the person picked, by the places of the question and of the choice, each from 0. */
export type Picks = readonly (readonly [question: number, choice: number])[];

const isPicked = (picks: Picks, question: number, choice: number): boolean => picks.some(([q, c]) => q === question && c === choice);

/** The picks after a press on a choice: it is taken back where it was picked, and takes the place of another one
 * where the question has room for one alone. */
export function picked(asks: Asks, picks: Picks, question: number, choice: number): Picks {
  if (isPicked(picks, question, choice)) return picks.filter(([q, c]) => q !== question || c !== choice);
  return [...picks.filter(([q]) => q !== question || asks.questions[question]!.several), [question, choice]];
}

/** The text that the picks make: the labels of one question side by side, and of several questions a line for each,
 * which begins with the question's own short name. It is the text that the person sees in the field, so a character
 * that hides stands in it as its escape. */
export function textOfPicks(asks: Asks, picks: Picks): string {
  const lines = asks.questions.flatMap(({ header, choices }, question) => {
    const labels = choices.filter((_, choice) => isPicked(picks, question, choice)).map(({ label }) => label.words);
    if (labels.length === 0) return [];
    return asks.questions.length === 1 ? [labels.join(", ")] : [`${header?.words ?? `Question ${question + 1}`}: ${labels.join(", ")}`];
  });
  return lines.join("\n");
}

/** What the field holds after a press on a choice, given what it held: the text of the picks where the person wrote
 * nothing of their own, and else their words with the label after them. A choice that is taken back takes none of
 * the person's own words with it. */
export function draftOf(asks: Asks, before: Picks, now: Picks, draft: string): string {
  if (draft.trim() === "" || draft === textOfPicks(asks, before)) return textOfPicks(asks, now);
  const added = now.find(([q, c]) => !isPicked(before, q, c));
  if (added === undefined) return draft;
  return `${draft}${draft.endsWith("\n") ? "" : "\n"}${asks.questions[added[0]]!.choices[added[1]]!.label.words}`;
}
