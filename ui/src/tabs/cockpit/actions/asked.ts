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

/** Choices of a call, by the places of the question and of the choice, each from 0. */
export type Picks = readonly (readonly [question: number, choice: number])[];

/** Words as they stand in the field: in one line, since a line of the field is what holds them. */
const inLine = ({ words }: Text): string => words.split("\n").map((line) => line.trim()).join(" ").trim();

/** What a line of the field begins with for each question: nothing where the call asks one alone, and else its own
 * short name, or its number where it has none or where two would have the same. */
function namesOf({ questions }: Asks): string[] {
  if (questions.length === 1) return [""];
  const numbers = questions.map((_, question) => `Question ${question + 1}: `);
  const names = questions.map(({ header }, question) => (header === null || inLine(header) === "" ? numbers[question]! : `${inLine(header)}: `));
  return new Set(names).size === names.length ? names : numbers;
}

/** The labels that make `text` with a comma between two, or `null` where it holds anything else. */
function labelsIn(text: string, labels: readonly string[]): Set<string> | null {
  // How each place of the text is reached: by which label, and from where. A label may hold a comma of its own.
  const by = new Map<number, [label: string, from: number]>();
  const open = [0];
  for (let from = open.pop(); from !== undefined && !by.has(text.length); from = open.pop()) {
    for (const label of labels) {
      const end = from + label.length;
      if (label === "" || by.has(end) || !text.startsWith(label, from)) continue;
      if (end !== text.length && !text.startsWith(", ", end)) continue;
      by.set(end, [label, from]);
      open.push(end + 2);
    }
  }
  if (!by.has(text.length)) return null;
  const found = new Set<string>();
  for (let end = text.length; end > 0; ) {
    const [label, from] = by.get(end)!;
    found.add(label);
    end = from - 2;
  }
  return found;
}

/** The question whose choices make a line of the field, and their labels. */
interface Line {
  question: number;
  labels: Set<string>;
}

/** What a line of the field says of the choices, or `null` where it holds any other word. A line that begins with the
 * name of a question is of that one alone, and one without a name of the only question that has such choices. */
function lineOf(asks: Asks, names: readonly string[], line: string): Line | null {
  const text = line.trim();
  const named = Math.max(...names.map((name) => (text.startsWith(name) ? name.length : 0)));
  const lines = asks.questions.flatMap(({ choices }, question): Line[] => {
    if (named > 0 && !(names[question]!.length === named && text.startsWith(names[question]!))) return [];
    const labels = labelsIn(text.slice(named), choices.map(({ label }) => inLine(label)));
    return labels === null ? [] : [{ question, labels }];
  });
  return lines.length === 1 ? lines[0]! : null;
}

/** The choices that the field holds, whoever wrote them there. What the person sends is the text of the field, so a
 * choice is chosen where a line of it is made of that choice, alone or with others of its question. */
export function chosenIn(asks: Asks, draft: string): Picks {
  const names = namesOf(asks);
  const lines = draft.split("\n").map((line) => lineOf(asks, names, line));
  return asks.questions.flatMap(({ choices }, question) =>
    choices.flatMap(({ label }, choice) => (lines.some((line) => line?.question === question && line.labels.has(inLine(label))) ? [[question, choice] as const] : [])),
  );
}

/** What the field holds after a press on a choice. One that it holds is taken out of it. Another one joins those of its
 * question, or takes their place where the question has room for one alone, and has a line of its own where the field
 * holds none of them. A line with any other word is the person's own, and stays as it is. */
export function pressed(asks: Asks, draft: string, question: number, choice: number): string {
  const { choices, several } = asks.questions[question]!;
  const names = namesOf(asks);
  const all = [...new Set(choices.map(({ label }) => inLine(label)))];
  const label = inLine(choices[choice]!.label);
  if (label === "") return draft;
  const texts = draft.trim() === "" ? [] : draft.split("\n");
  const lines = texts.map((text) => ({ text, of: lineOf(asks, names, text) }));
  const own = lines.filter((line) => line.of?.question === question);
  const has = own.some((line) => line.of!.labels.has(label));
  const write = (labels: Set<string>): string => `${names[question]}${all.filter((one) => labels.has(one)).join(", ")}`;
  if (!has && own.length === 0) {
    // It stands before the lines of the questions after it, and else at the end.
    const next = lines.findIndex((line) => line.of !== null && line.of.question > question);
    const end = texts.at(-1)?.trim() === "" ? texts.length - 1 : texts.length;
    texts.splice(next < 0 ? end : next, 0, write(new Set([label])));
    return (next < 0 ? texts.slice(0, end + 1) : texts).join("\n");
  }
  const kept = lines.flatMap((line) => {
    if (!own.includes(line)) return [line.text];
    const { labels } = line.of!;
    if (has) return labels.delete(label) ? (labels.size === 0 ? [] : [write(labels)]) : [line.text];
    if (line === own[0]) return [write(several ? labels.add(label) : new Set([label]))];
    return several ? [line.text] : [];
  });
  return kept.join("\n");
}
