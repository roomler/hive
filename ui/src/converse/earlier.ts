// What the person said before in a session, to be said again: the up arrow in the field of a prompt puts the prompt
// before into it, and the down arrow the one after, as a shell and the harnesses do.
//
// - **Which prompts.** Those of the conversation as far as the page holds it, and after them what the page sent and the
//   conversation does not hold yet. One that came twice in a row stands once.
// - **Only whole ones.** The page may hold the start of a long prompt alone, and of one with a value of the vault a handle in
//   its place. Nobody would see that from the field, and it would go out as the words of the person. So such a prompt is
//   left out.
// - **Nothing is lost.** What the person had typed is the end of the list, and no step writes over it: the down arrow brings
//   it back, and once a prompt from the list is sent, it stands in the field again. A prompt from the list that they change
//   is a text of its own beside it, and stands in its place of the list until it is sent or emptied. Where the page holds
//   that prompt no more, or in other words, it stands behind the list, before what was typed. All of it is one value
//   (`Writing`), which whoever holds the draft of a session holds for that session.

import type { TranscriptItem } from "../api/generated.ts";

/** The items of a conversation that the page holds: item `n` from `first` to before `end`. */
export interface Items {
  readonly first: number;
  readonly end: number;
  at(n: number): TranscriptItem;
}

/** The words of an item where it is a whole prompt of the person, and else `null`. */
function wordsOf({ by, content }: TranscriptItem): string | null {
  if (by !== "person" || content.kind !== "words") return null;
  const { text, cut, masked } = content.text;
  return cut || masked > 0 || text.trim() === "" ? null : text;
}

/** What the person said in a session, oldest first. `sent` are the texts that the page sent and that the conversation does
 * not hold yet. */
export function saidBefore(items: Items, sent: readonly string[]): readonly string[] {
  const said: string[] = [];
  const takes = (text: string | null): void => {
    // A field of the page holds LF alone as the end of a line, and by its text the list knows which of them stands there.
    const held = text?.replace(/\r\n?/g, "\n");
    if (held !== undefined && held !== said.at(-1)) said.push(held);
  };
  for (let n = items.first; n < items.end; n += 1) takes(wordsOf(items.at(n)));
  sent.forEach(takes);
  return said;
}

/** A step through the list: to the prompt before, or to the one after. */
export type Step = "before" | "after";

/** What the field holds: its text, and where the selection begins and ends. */
export interface InField {
  readonly text: string;
  readonly caret: readonly [number, number];
}

/** Where the person stands in what they said before. */
interface Place {
  /** What they said as the first step found it, so that what comes meanwhile moves nothing. */
  readonly said: readonly string[];
  /** The prompts that they changed and that `said` does not hold, which come behind it. */
  readonly lost: readonly string[];
  /** Which of both stands in the field. */
  readonly at: number;
}

/** What the person writes in one session. */
export interface Writing {
  /** What they typed, which is the field's while they stand at no prompt of the list. */
  readonly typed: string;
  readonly place: Place | null;
  /** The prompts of the list that they changed, each by its words as they were said. */
  readonly changed: ReadonlyMap<string, string>;
  /** What the last step left in the field. */
  readonly left: InField | null;
}

/** Nothing is written. */
export const NOTHING: Writing = { typed: "", place: null, changed: new Map(), left: null };

/** The prompt of the list at which the person stands, as it was said. */
const takenOf = ({ place }: Writing): string | null => (place === null ? null : [...place.said, ...place.lost][place.at]!);

const lengthOf = ({ said, lost }: Place): number => said.length + lost.length;

/** How many steps back from what the person typed the field stands. */
export const backOf = ({ place }: Writing): number => (place === null ? 0 : lengthOf(place) - place.at);

/** The text that the field holds. */
export function textOf(writing: Writing): string {
  const taken = takenOf(writing);
  return taken === null ? writing.typed : (writing.changed.get(taken) ?? taken);
}

/** What the person wrote in the session and did not send, where nothing more goes there: what they typed, and behind it each
 * prompt of the list that they changed. One that they only took is none of it. */
export function unsentOf({ typed, changed }: Writing): string {
  return [typed, ...changed.values()].filter((text) => text.trim() !== "").join("\n\n");
}

/** Those changes with `text` in the place of the prompt `taken`, or with that prompt as it was said. */
function changedTo(changed: ReadonlyMap<string, string>, taken: string | null, text: string | null): ReadonlyMap<string, string> {
  if (taken === null || (changed.get(taken) ?? taken) === (text ?? taken)) return changed;
  const next = new Map(changed);
  if (text === null || text === taken) next.delete(taken);
  else next.set(taken, text);
  return next;
}

/** The person writes: the field holds `text`. */
export function written(writing: Writing, text: string): Writing {
  const taken = takenOf(writing);
  return taken === null ? { ...writing, typed: text } : { ...writing, changed: changedTo(writing.changed, taken, text) };
}

/** What the field holds was sent. What they had typed beside a prompt of the list stands in it again. */
export function sent(writing: Writing): Writing {
  const taken = takenOf(writing);
  return { typed: taken === null ? "" : writing.typed, place: null, changed: changedTo(writing.changed, taken, null), left: null };
}

/** Words that were not sent come back into the field, before what the person typed, which stands there then. */
export function takenBack(writing: Writing, text: string): Writing {
  return { ...writing, typed: writing.typed === "" ? text : `${text}\n\n${writing.typed}`, place: null, left: null };
}

/** The writing after a step, whose `left` is what the field holds then, or `null` where the key is no step and is the
 * browser's. `now` is what the field holds, and `said` gives what the person said, oldest first.
 *
 * An arrow moves the caret through the text first, as it does in every field. It is a step where the caret stands at the edge
 * of the text, at the start for the prompt before and at the end for the one after, and where nobody touched the field since
 * the last step. A step leaves the caret at the edge at which the same key goes on. */
export function stepped(before: Writing, step: Step, now: InField, said: () => readonly string[]): Writing | null {
  const writing = now.text === textOf(before) ? before : written(before, now.text);
  const place = isAtEdge(writing.left, step, now) ? nextOf(writing, step, said) : undefined;
  if (place === undefined) return null;
  // One that the person emptied is given up, and stands in the list as it was said.
  const changed = now.text.trim() === "" ? changedTo(writing.changed, takenOf(writing), null) : writing.changed;
  const next = { ...writing, place, changed };
  const text = textOf(next);
  const edge = edgeOf(step, text);
  return { ...next, left: { text, caret: [edge, edge] } };
}

function isAtEdge(left: InField | null, step: Step, { text, caret }: InField): boolean {
  const isAsLeft = left !== null && left.text === text && left.caret[0] === caret[0] && left.caret[1] === caret[1];
  return isAsLeft || caret.every((one) => one === edgeOf(step, text));
}

/** The place after a step, which is `null` at what the person typed, or `undefined` where the list ends. */
function nextOf({ place, typed, changed }: Writing, step: Step, said: () => readonly string[]): Place | null | undefined {
  if (step === "after") return place === null ? undefined : place.at + 1 < lengthOf(place) ? { ...place, at: place.at + 1 } : null;
  const from = place === null ? firstOf(said(), typed, changed) : place.at > 0 ? place : furtherBack(place, said());
  return from.at === 0 ? undefined : { ...from, at: from.at - 1 };
}

/** The list as the first step finds it, at its end. */
function firstOf(said: readonly string[], typed: string, changed: Writing["changed"]): Place {
  const place = { said, lost: [...changed.keys()].filter((one) => !said.includes(one)), at: 0 };
  // The newest may stand in the field already, where it was not sent and its words went back. One that they changed does not.
  return { ...place, at: lengthOf(place) - (place.lost.length === 0 && said.at(-1) === typed && !changed.has(typed) ? 1 : 0) };
}

/** The place at the first of its list, with what the page holds `now` before that, where it loaded older lines since. */
function furtherBack(place: Place, now: readonly string[]): Place {
  const older = now.slice(0, Math.max(now.findIndex((_, n) => place.said.every((one, k) => now[n + k] === one)), 0));
  return { ...place, said: [...older, ...place.said], at: older.length };
}

/** The edge of the text at which the key of the step leaves it. */
const edgeOf = (step: Step, text: string): number => (step === "before" ? 0 : text.length);
