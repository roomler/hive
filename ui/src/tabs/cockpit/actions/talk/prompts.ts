// The prompts of the person to the sessions of the installation: what they write, what is on its way, and what
// became of each. They are held for the page and not for the view of a conversation, so what was typed and what
// was sent outlive a move to another place of the page.
//
// A prompt is a command of the API with the person as its actor (`sessions.prompt`). The client gives each an id
// and sends it once more under the same id where no answer came, so the daemon does it once
// (`../../../../api/client.ts`). The page sends none again by itself:
//
// - **Not sent.** The daemon refused it before anything was done. The words go back into the field, or, where the
//   person wrote others meanwhile, stand beside the conversation until the person takes them back.
// - **Not known.** No answer came, or one that does not say that nothing was done. The words stand beside the
//   conversation, and go once it holds them. Whether they are sent again is the person's choice.
// - **Sent.** The daemon recorded it. That is no sign that the session has it: the words stand as sent until the
//   conversation holds them (`held.ts`), and are then shown once, as its line.
// - **Taken up.** The harness said by the id of the prompt that it takes it up (`taken.ts`). The words stand until
//   the conversation holds them, as before.

import { type ShallowRef, shallowRef } from "vue";

import { type Api, Unreached } from "../../../../api/client.ts";
import type { Accepted } from "../../../../api/generated.ts";
import type { Press } from "../../../../api/press.ts";
import { backOf, type InField, NOTHING, sent, type Step, stepped, takenBack, textOf, unsentOf, type Writing, written } from "../../../../converse/earlier.ts";
import type { Shell } from "../../../../shell/context.ts";
import type { Held } from "../../../../transcript/read/held.ts";
import { SEND_MS } from "../commands.ts";
import type { Given } from "../follow.ts";
import { type Failed, standOf } from "../words.ts";
import { cameAfter, isPrompt } from "./held.ts";

/** Where a prompt stands. */
export type PromptStand =
  | { at: "sending" }
  /** The daemon recorded it. */
  | { at: "sent" }
  /** The harness said that it takes it up. */
  | { at: "taken" }
  | Failed;

/** A prompt that the person sent and that the conversation does not hold yet. */
export interface Sent {
  /** Which prompt of the page it is, from 1. */
  readonly nth: number;
  readonly text: string;
  readonly stand: PromptStand;
}

/** A prompt that the daemon recorded and of which the harness has not said that it takes it up: its number on the
 * page, the event that records it and the cursor of that event. */
export type Waiting = Pick<Sent, "nth"> & Pick<Accepted, "event" | "cursor">;

/** What the page keeps of a prompt beside what it shows. */
interface Mark {
  /** When it was sent, by the daemon's time. */
  at: number;
  /** The items of the conversation that held the same words before. */
  before: ReadonlySet<string>;
  /** What the daemon answered. */
  answer?: Accepted;
}

/** The items of a conversation that the page holds. */
export type Items = Pick<Held, "first" | "end" | "at">;

const NONE: readonly Sent[] = [];

/** What a map holds with `value` at `key`, and without the key where there is no value. */
function withAt<T>(map: ReadonlyMap<string, T>, key: string, value: T | null): ReadonlyMap<string, T> {
  const next = new Map(map);
  if (value === null) next.delete(key);
  else next.set(key, value);
  return next;
}

/** The prompts of a page. */
export class Prompts {
  /** What the person wrote and did not send, by session, with where they stand in what they said before. */
  readonly #drafts: ShallowRef<ReadonlyMap<string, Writing>> = shallowRef(new Map());
  readonly #sent: ShallowRef<ReadonlyMap<string, readonly Sent[]>> = shallowRef(new Map());
  /** Why the last prompt of a session was not sent, whose words went back into its field. */
  readonly #refused: ShallowRef<ReadonlyMap<string, string>> = shallowRef(new Map());
  readonly #marks = new Map<number, Mark>();
  /** The items that a prompt of the page became, by session: each is the line of one prompt. */
  readonly #lines = new Map<string, Set<string>>();
  readonly #given: Pick<Given, "api" | "clock">;
  #count = 0;

  constructor(given: Pick<Given, "api" | "clock">) {
    this.#given = given;
  }

  /** What stands in the field of the session: what the person wrote, or a prompt of before that they took back. */
  draft(session: string): string {
    return textOf(this.#writing(session));
  }

  /** What the person wrote in the session and did not send, for one that takes no prompt any more. */
  unsent(session: string): string {
    return unsentOf(this.#writing(session));
  }

  /** How many steps back from what the person typed the field stands. */
  back(session: string): number {
    return backOf(this.#writing(session));
  }

  /** The person writes. */
  writes(session: string, text: string): void {
    this.#holdsWriting(session, written(this.#writing(session), text));
  }

  /** The person steps through what they `said` before in the session, from what the field holds `now`. Gives what it holds
   * then, or `null` where the key is no step. */
  steps(session: string, step: Step, now: InField, said: () => readonly string[]): InField | null {
    const next = stepped(this.#writing(session), step, now, said);
    if (next !== null) this.#holdsWriting(session, next);
    return next?.left ?? null;
  }

  #writing(session: string): Writing {
    return this.#drafts.value.get(session) ?? NOTHING;
  }

  #holdsWriting(session: string, writing: Writing): void {
    const isNothing = writing.typed === "" && writing.place === null && writing.changed.size === 0;
    this.#drafts.value = withAt(this.#drafts.value, session, isNothing ? null : writing);
  }

  /** The prompts that the conversation does not hold yet, in the order in which they were sent. */
  sent(session: string): readonly Sent[] {
    return this.#sent.value.get(session) ?? NONE;
  }

  /** Why the last prompt was not sent, whose words stand in the field, or `null`. */
  refused(session: string): string | null {
    return this.#refused.value.get(session) ?? null;
  }

  /** Whether a prompt of the session is on its way to the daemon. */
  sending(session: string): boolean {
    return this.sent(session).some((one) => one.stand.at === "sending");
  }

  /** Sends what the person wrote, unless a prompt of the session is on its way. `items` are those that the
   * conversation holds now, and `at` is the daemon's time. The press sends in the turn of its handler alone. */
  async send(press: Press, session: string, items: Items, at: number): Promise<void> {
    const text = this.draft(session);
    if (text.trim() === "" || this.sending(session)) return;
    const { api, clock } = this.#given;
    const nth = (this.#count += 1);
    this.#marks.set(nth, { at, before: new Set(prompts(items, text).map((item) => item.id)) });
    this.#refused.value = withAt(this.#refused.value, session, null);
    this.#holdsWriting(session, sent(this.#writing(session)));
    this.#holds(session, [...this.sent(session), { nth, text, stand: { at: "sending" } }]);
    const cancel = clock.after(SEND_MS, () => {
      press.giveUp();
      this.#stands(session, nth, standOf(new Unreached("the daemon gave no answer in time")));
    });
    let stand: PromptStand;
    try {
      const answer = await api.command(press, "sessions.prompt", { session }, { text });
      const mark = this.#marks.get(nth);
      if (mark !== undefined) mark.answer = answer;
      stand = { at: "sent" };
    } catch (error) {
      stand = standOf(error);
    }
    cancel();
    this.#stands(session, nth, stand);
  }

  /** The prompts of the session that stand as sent, in the order in which they were sent. */
  waiting(session: string): Waiting[] {
    return this.sent(session).flatMap(({ nth, stand }) => {
      const answer = stand.at === "sent" ? this.#marks.get(nth)?.answer : undefined;
      return answer === undefined ? [] : [{ nth, event: answer.event, cursor: answer.cursor }];
    });
  }

  /** The harness said that it takes the prompt up. */
  tookUp(session: string, nth: number): void {
    this.#stands(session, nth, { at: "taken" });
  }

  /** Takes the words of a prompt that was not sent, or of which it is not known, back into the field, before what
   * the person typed. */
  takeBack(session: string, nth: number): void {
    const one = this.sent(session).find((sent) => sent.nth === nth);
    if (one === undefined || one.stand.at === "sending") return;
    this.#comesBack(session, one);
  }

  #comesBack(session: string, { nth, text }: Sent): void {
    this.#holdsWriting(session, takenBack(this.#writing(session), text));
    this.putAway(session, nth);
  }

  /** The person needs a prompt on the page no more. */
  putAway(session: string, nth: number): void {
    this.#marks.delete(nth);
    this.#holds(session, this.sent(session).filter((one) => one.nth !== nth));
  }

  /** The conversation holds these items now: a prompt that is one of them is shown as its line alone. Each item is
   * the line of one prompt, the first that waits for it. */
  saw(session: string, items: Items): void {
    const waiting = this.sent(session).filter((one) => one.stand.at !== "refused");
    if (waiting.length === 0) return;
    const lines = this.#lines.get(session) ?? new Set<string>();
    this.#lines.set(session, lines);
    const came = new Set<number>();
    for (const { nth, text } of waiting) {
      const { at, before } = this.#marks.get(nth)!;
      const line = prompts(items, text).find((item) => !lines.has(item.id) && !before.has(item.id) && cameAfter(item, at));
      if (line === undefined) continue;
      lines.add(line.id);
      this.#marks.delete(nth);
      came.add(nth);
    }
    if (came.size > 0) this.#holds(session, this.sent(session).filter((one) => !came.has(one.nth)));
  }

  /** The daemon answered, or did not in time. An answer that comes late still counts, unless the conversation held
   * the prompt by then or the person put it away. */
  #stands(session: string, nth: number, stand: PromptStand): void {
    const one = this.sent(session).find((sent) => sent.nth === nth);
    if (one === undefined) return;
    if (stand.at === "refused" && this.draft(session) === "" && this.#writing(session).typed === "") {
      this.#comesBack(session, one);
      this.#refused.value = withAt(this.#refused.value, session, stand.why);
      return;
    }
    this.#holds(session, this.sent(session).map((sent) => (sent.nth === nth ? { ...sent, stand } : sent)));
  }

  #holds(session: string, sent: readonly Sent[]): void {
    this.#sent.value = withAt(this.#sent.value, session, sent.length === 0 ? null : sent);
  }
}

/** The items that are a prompt of these words, oldest first. */
function prompts(items: Items, text: string) {
  return Array.from({ length: items.end - items.first }, (_, n) => items.at(items.first + n)).filter((item) => isPrompt(item, text));
}

/** The prompts of each shell. */
const OF = new WeakMap<Api, Prompts>();

/** The prompts of the page under `shell`. */
export function promptsOf(shell: Shell): Prompts {
  let prompts = OF.get(shell.api);
  if (prompts === undefined) OF.set(shell.api, (prompts = new Prompts(shell)));
  return prompts;
}
