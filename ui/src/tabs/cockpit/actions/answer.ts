// The answer to an item of the inbox, and putting it aside: what the item offers, and the command that a
// choice makes. What is open of an item is held by `answering.ts`.
//
// Each is a command of the API with the person as its actor, as in the terminal UI: `inbox.answer`
// and `inbox.defer`. The item is read when it opens, and the answer names the answer in force that was
// read with it (`seen`): one that was written since is refused, and never overwritten unread.
//
// The words of the item are words of an agent. The page draws them as the row does: each in its box,
// and what Hive says of them outside (`../panels/Words.vue`).

import type { InboxItemView, Words } from "../../../api/generated.ts";
import { plain } from "../model/page.ts";
import type { OptionRow, Text } from "../model/rows.ts";
import { takesAnswer, wentOf, wentSaid, type WentWord } from "../model/went.ts";
import { ANSWER, type Asks, asksOf } from "./asked.ts";
import type { Order } from "./commands.ts";
import type { Answer, Over } from "./late.ts";
import { agentSaid, namesOf, type Row, type Where, whoSaid } from "./steer.ts";

/** What the person does with an item. */
export type ItemDeed = "answer" | "aside";

/** An item as its row names it. It has no session where none asked it, or where that ended. */
export type ItemRow = Omit<Row, "id" | "number"> & { item: string; id: string | null };

/** The times for which an item is put aside, with their minutes. */
export const TIMES: readonly { words: string; minutes: number }[] = [
  { words: "30 minutes", minutes: 30 },
  { words: "2 hours", minutes: 120 },
  { words: "8 hours", minutes: 480 },
  { words: "a day", minutes: 1_440 },
];

/** A text of an item as its box draws it. */
const textOf = (words: Words | null | undefined): Text | null => (words == null ? null : { words: plain(words), cut: words.cut });

/** The options of an item, each by its number, which it keeps where its words are missing. */
function optionsOf(item: InboxItemView): OptionRow[] {
  return item.options.map((_, place) => {
    const option = item.said?.options[place];
    return { number: place + 1, recommended: item.recommended === place, text: textOf(option?.text), then: textOf(option?.then) };
  });
}

/** The words of the two options of a permission, as Hive raises it (`PERMISSION_OPTIONS` of
 * `hive-orch`). An option is told by them: a permission whose call Hive does not hold is raised with
 * the refusal alone, which then stands first. A place says one thing alone, and never a yes: where its
 * words are missing, the last option refuses. */
const ALLOW = "allow";
const DENY = "deny";

/** Whether the option is known by these words, all of which are shown. */
const says = (option: OptionRow, words: string): boolean => option.text !== null && !option.text.cut && option.text.words === words;

/** What the person may answer here. */
export interface Offer {
  question: Text | null;
  /** The options that may be chosen here. */
  options: OptionRow[];
  /** What Hive says of the answer in force, which an answer here takes the place of. */
  answered: string | null;
  /** Its words, where it was given in words. */
  answer: Text | null;
  /** Whether the person may answer in words. */
  words: boolean;
  /** What is said before the options where not all of them may be chosen here. */
  only: string | null;
  /** Whether the session asks the person a question, which their words answer, and what it asks where that reads
   * (`asked.ts`). */
  asks: { read: Asks | null } | null;
}

/** What stands before the refusal of a permission that cannot be given here. */
export const REFUSAL_ALONE = "Not all of what this permission asks is shown here, so it cannot be allowed here. It is allowed in the session itself.";
/** What follows it where the words of the refusal are missing. */
export const BY_PLACE = "The words of its refusal are missing too: it is the last option, where Hive puts it.";
/** What stands in the place of both where no option is known to refuse. */
export const NO_REFUSAL = "Not all of what this permission asks is shown here, and no option is known to refuse it. It is allowed or refused in the terminal of its session.";
/** What stands in the place of the options of a permission that Hive does not know. */
export const NOT_KNOWN = "This permission has an option that Hive does not know, so it is answered in its own terminal.";
/** What stands there where the item goes back by attaching to its terminal alone. */
export const TERMINAL = "This item is answered in the terminal of its session alone.";
/** What stands before the refusal of a call that takes no yes, as the answer in force found. */
export const NO_YES = "No yes goes to the call that waits, so it can only be refused here.";
/** What stands before the options where the one that the person gave already is left out. */
export const GIVEN = "Hive gives that answer to the session by itself while its request waits, so it is not offered again.";

/** What is said before another answer where the session may have the one in force already. */
export const MAY_BE_LATE = "Where the session has that answer already it goes on by it, and what you answer now comes too late. The page says so afterwards.";
/** The words for how far an answer came by which the session has an answer, may have it, or gets it at any moment. */
const MAY_HAVE: readonly WentWord[] = ["on_its_way", "not_reached", "unknown", "reached", "earlier"];

/** Whether an option refuses a permission, which the person may do before they read the whole. */
export function refuses(item: InboxItemView, option: OptionRow): boolean {
  return item.kind.kind === "permission" && (says(option, DENY) || isLast(optionsOf(item), option));
}

/** Whether an option whose words are missing is the refusal by its place, as `hive answer` takes it: Hive
 * raises a permission with at most two options and its refusal last, and none before it says otherwise. */
function isLast(options: readonly OptionRow[], option: OptionRow): boolean {
  return option.text === null && option.number === options.length && options.length <= 2 && options.slice(0, -1).every(({ text }) => text === null || text.words === ALLOW);
}

/** What an item offers, decided here alone and from the whole of it. Nobody allows a call that they were
 * not shown: a permission of which any part is missing or was cut by the API, be it the question, an
 * option or what follows one, offers its refusal alone. It takes no words of the person's own, which
 * grant nothing, so the daemon refuses them.
 *
 * A question of the session comes as a permission too (`asked.ts`). The person's words answer it, and a yes would
 * answer nothing, so its one option is the refusal.
 *
 * An answered item whose session may wait still takes another answer in the place of the one in force
 * (`takesAnswer`), and never the same one of the person again, which would change nothing. Where that one found that
 * the call takes no yes, whoever gave it, the refusal alone is offered. Where the session has an answer, or may have
 * one by a word that the page does not know, nothing is offered. */
export function offerOf(item: InboxItemView): Offer {
  const offer = offerOfOpen(item);
  const word = wentOf(item);
  const force = item.answer;
  const late = word !== null && MAY_HAVE.includes(word) ? MAY_BE_LATE : null;
  const said = (...only: (string | null)[]): string | null => only.filter((one) => one !== null).join(" ") || null;
  if (item.state === "taken") return { ...offer, only: said(offer.options.length > 0 ? late : null, offer.only) };
  if (item.state !== "answered" || force == null || word === null) return offer;
  const how = `This item was ${howOf(item)}: ${wentSaid(word)}.`;
  const answered = offer.answer === null ? null : "answered";
  if (!takesAnswer(item.state, word)) return { ...offer, options: [], words: false, only: how, answered };
  const noYes = word === "needs_words" || word === "another_call";
  const options = offer.options.filter((option) => (noYes ? refuses(item, option) : force.by.kind === "rule" || option.number !== (force.choice ?? -1) + 1));
  const isGiven = !noYes && options.length < offer.options.length;
  const writes = offer.words && !noYes;
  // That a yes is of no use says already why the refusal stands alone.
  const alone = noYes && options.length > 0 ? said(NO_YES, offer.only?.endsWith(BY_PLACE) === true ? BY_PLACE : null) : offer.only;
  return { ...offer, options, words: writes, only: said(how, isGiven ? GIVEN : null, options.length > 0 || writes ? late : null, alone), answered };
}

/** What an item offers that nobody answered, or whose answer the person may overturn. */
function offerOfOpen(item: InboxItemView): Offer {
  const options = optionsOf(item);
  const question = textOf(item.said?.question);
  const given = { question, answered: answeredOf(item), answer: textOf(item.said?.answer), words: false, only: null, asks: null };
  if (item.way.kind === "attach") return { ...given, options: [], only: TERMINAL };
  if (item.kind.kind !== "permission") return { ...given, options, words: true };
  if (isAsked(item)) return { ...given, options: options.filter((option) => refuses(item, option)), words: true, asks: { read: item.said?.question?.cut === false ? asksOf(item.said.question.text) : null } };
  if (options.some((option) => option.text !== null && !option.text.cut && !says(option, ALLOW) && !says(option, DENY))) return { ...given, options: [], only: NOT_KNOWN };
  const parts = [question, ...options.flatMap(({ text, then }) => [text, then])];
  if (parts.every((part) => part !== null && !part.cut) && options.some((option) => says(option, ALLOW))) return { ...given, options };
  const refusals = options.filter((option) => refuses(item, option));
  if (refusals.length === 0) return { ...given, options: [], only: NO_REFUSAL };
  return { ...given, options: refusals, only: refusals.some((option) => option.text === null) ? `${REFUSAL_ALONE} ${BY_PLACE}` : REFUSAL_ALONE };
}

/** Whether an item is a question of the session, by the words of its first option alone. */
export function isAsked(item: InboxItemView): boolean {
  const first = item.said?.options[0]?.text;
  return item.kind.kind === "permission" && item.way.kind !== "attach" && first?.cut === false && first.text === ANSWER;
}

/** That an item was answered, how, and by which rule where one did. */
function howOf(item: InboxItemView): string {
  const force = item.answer!;
  const how = force.choice == null ? "answered in words" : `answered with option ${force.choice + 1}`;
  return force.by.kind === "rule" ? `${how} by the rule ${force.by.rule}` : how;
}

/** What Hive says of the answer in force, or `null` where there is none. */
function answeredOf(item: InboxItemView): string | null {
  if (item.answer == null) return null;
  return item.answer.by.kind === "rule" ? `${howOf(item)}, and open to be overturned` : howOf(item);
}

/** What a choice says to a permission, in one word, or that it is an answer where it is neither a yes nor a refusal. */
function choiceSaid(item: InboxItemView, choice: number | null): Answer["says"] {
  const option = choice === null || item.kind.kind !== "permission" ? undefined : optionsOf(item)[choice];
  return option === undefined ? "answer" : refuses(item, option) ? "refusal" : says(option, ALLOW) ? "yes" : "answer";
}

/** What an answer with `choice` takes the place of, where the item as the person read it was answered before. */
export function overAnswer(item: InboxItemView, choice: number | null): Over | undefined {
  const force = item.answer;
  if (force == null) return undefined;
  const answer = (event: string | null, of: number | null, rule: string | null): Answer => {
    const says = choiceSaid(item, of);
    return { event, choice: of, says, whose: rule === null ? `your ${says}` : `the ${says} of the rule ${rule}` };
  };
  return { before: answer(force.event, force.choice ?? null, force.by.kind === "rule" ? force.by.rule : null), now: answer(null, choice, null), told: wentOf(item) !== null };
}

/** What an item takes, in one text. */
function takenBy(item: InboxItemView): string {
  const { options, words } = offerOf(item);
  return JSON.stringify([options.map((option) => option.number), words]);
}

/** What the person reads of an item, with the answer in force of `item`, a later read of it, and how far that came. */
export const withAnswerOf = (item: InboxItemView, read: InboxItemView): InboxItemView => ({ ...read, state: item.state, answer: item.answer });

/** Whether a later read of an item says another text where both hold it whole. An item is raised once and its words
 * stay, so none is known to come so: it is held here since a yes must go to nothing but what was read. */
function saysOther(item: InboxItemView, read: InboxItemView): boolean {
  const texts = ({ said, options }: InboxItemView): (Words | null | undefined)[] => [said?.question, ...options.flatMap((_, place) => [said?.options[place]?.text, said?.options[place]?.then])];
  const later = texts(item);
  return texts(read).some((text, at) => text != null && !text.cut && later[at]?.cut === false && later[at].text !== text.text);
}

/** Why an item takes no answer and is put aside no more, or `null` where it still waits. `read` is the
 * item as the person reads it: an answer that came since is one that they have not seen. What it takes counts for
 * an answer alone, since an item that waits is put aside whatever it takes. */
export function overOf(item: InboxItemView, read: InboxItemView, deed: ItemDeed = "answer"): string | null {
  const word = wentOf(item);
  switch (item.state) {
    case "withdrawn":
      return "This item was withdrawn, as what it asked about went away. It takes no answer.";
    case "expired":
      return "This item has expired. It takes no answer.";
    case "answered":
    case "open":
    case "taken":
      if (!takesAnswer(item.state, word)) return word === null ? "This item was answered, and takes no other answer." : `This item was answered: ${wentSaid(word)}. It takes no other answer.`;
      if ((item.answer?.event ?? null) !== (read.answer?.event ?? null)) return "This item was answered meanwhile. Close it and open it again to read that answer before you give another.";
      if (deed === "aside") return null;
      if (saysOther(item, read)) return "This item says something else now. Close it and open it again to read that before you answer.";
      return word === null || takenBy(withAnswerOf(item, read)) === takenBy(read) ? null : `The answer in force: ${wentSaid(word)}. Close the item and open it again to see what it takes now.`;
    default:
      return "This item is in a state that this page does not know, so it takes no answer here.";
  }
}

/** What the daemon says of an item that it does not hold. */
export const NO_ITEM = "The daemon no longer knows this item.";

/** What the person judges before an answer, in one text: the item, the answer in force that was read
 * with it, its question and its options. Where it changes, the page takes no press for a moment. */
export function aboutOf(item: InboxItemView): string {
  return JSON.stringify([item.item, item.answer?.event ?? null, item.said ?? null]);
}

/** An item in the words by which the person tells it from another: its number, where it was read, and
 * its session as the questions name one. An item of no session has its agent and its run, or none. */
export function itemSaid(row: ItemRow, number: number | null, where: Where): string {
  const of = row.id === null ? agentSaid(row).join(", ") : whoSaid({ ...row, id: row.id }, where);
  const item = number === null ? "the item" : `item ${number}`;
  return of === "" ? item : `${item} of ${of}`;
}

/** What the dialog says of an item before its words, each behind its label and on a line of its own. */
export function itemNames(row: ItemRow, item: InboxItemView | null, where: Where): [label: string, name: string][] {
  const names = namesOf({ ...row, id: row.id ?? "" }, where).filter(([label]) => row.id !== null || label === "agent" || label === "run");
  return item === null ? names : [["item", `${item.number}, ${item.kind.kind}, ${item.state}`], ...names];
}

/** What is said beside the outcome of an option that was chosen while the field held words. */
export const NOT_SENT = "Your own words were not sent with it. They still stand in the field of the item.";

/** Why what the person wrote is not sent, or `null` where it may be. A number alone reads as an option of
 * the item, and the words of an answer choose none, so the person says which of the two they mean. */
export function wordsWait(item: InboxItemView, words: string): string | null {
  const text = words.trim();
  if (text === "") return "It waits for your words.";
  // The words that answer a question of the session go with its first option, so a number is no other one.
  if (isAsked(item)) return null;
  return item.options.length > 0 && /^[0-9]+$/.test(text) ? "A number alone reads as an option. Press the button of that option, or say it in more words." : null;
}

/** The command that answers the item with an option that it offers, by its place from 0, or with words,
 * or `null` where it does not offer the one or the words wait. */
export function answerOf(item: InboxItemView, choice: number | null, words: string): Order | null {
  const offer = offerOf(item);
  const text = words.trim();
  if (choice === null ? !offer.words || wordsWait(item, words) !== null : !offer.options.some((option) => option.number === choice + 1)) return null;
  if (choice === null && offer.asks !== null) return { action: "answer", on: item.item, body: { choice: 0, text, seen: item.answer?.event ?? null } };
  return { action: "answer", on: item.item, body: { choice, text: choice === null ? text : null, seen: item.answer?.event ?? null } };
}

/** The command that puts the item aside for this many minutes from `now`, the daemon's time. */
export function asideOf(item: InboxItemView, minutes: number, now: number): Order {
  return { action: "aside", on: item.item, body: { until: new Date(now + minutes * 60_000).toISOString() } };
}
