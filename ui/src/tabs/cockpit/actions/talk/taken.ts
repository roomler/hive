// Whether a session took up a prompt that the page sent, for as long as a conversation draws it as sent. The harness
// says of a prompt that it takes it up, by the id that Hive gave the prompt, and the log holds that as
// `session.prompt_reached`. The page learns the id from the event that recorded the prompt, which the answer to the
// command names, and goes by it alone: never by the words or by the time.
//
// Where no such event comes, nothing is said of it and the prompt stays sent. A release of the harness that does not
// say it, and a prompt that waited over a restart of the daemon, leave none, and nothing is lost by that.

import type { EventPage } from "../../../../api/generated.ts";
import { AGAIN_MOST_MS, AGAIN_MS, Follow, type Given, inTime } from "../follow.ts";
import type { Prompts, Waiting } from "./prompts.ts";

const REACHED = "session.prompt_reached";

/** Asks for the prompts of one conversation. */
export class Taken {
  readonly #given: Given;
  readonly #prompts: Pick<Prompts, "waiting" | "tookUp">;
  readonly #session: () => string;
  readonly #follow: Follow;
  /** The ids that Hive gave the prompts, by the number of each on the page. `null`: its event names none. */
  readonly #ids = new Map<number, string | null>();

  constructor(given: Given, prompts: Pick<Prompts, "waiting" | "tookUp">, session: () => string) {
    this.#given = given;
    this.#prompts = prompts;
    this.#session = session;
    this.#follow = new Follow(given, () => this.#look(), AGAIN_MS);
  }

  /** The prompts that wait are others now: it looks at once where there is one, and else no more. */
  changed(): void {
    if (this.#prompts.waiting(this.#session()).length > 0) this.#follow.begins();
    else this.ends();
  }

  /** Nothing draws the prompts any more. */
  ends(): void {
    this.#follow.ends();
  }

  async #look(): Promise<number | null> {
    const session = this.#session();
    try {
      for (const one of this.#prompts.waiting(session)) {
        const id = await this.#idOf(one);
        if (id !== null && (await this.#reached(session, one, id))) this.#prompts.tookUp(session, one.nth);
      }
      this.#follow.renews();
      return null;
    } catch {
      // It is asked for again for as long as a prompt is drawn as sent, after a pause that grows.
      return this.#given.clock.now() + 2 * AGAIN_MOST_MS;
    }
  }

  async #idOf({ nth, event }: Waiting): Promise<string | null> {
    const known = this.#ids.get(nth);
    if (known !== undefined) return known;
    const { api, clock } = this.#given;
    const { item } = await inTime(clock, api.get("events.get", { values: { event } }));
    const prompt = item.state === "read" ? item.event.data.prompt : null;
    const id = typeof prompt === "string" ? prompt : null;
    this.#ids.set(nth, id);
    return id;
  }

  /** Whether the log holds, after the record of the prompt, that the session took up the one with this id. */
  async #reached(session: string, { cursor }: Waiting, id: string): Promise<boolean> {
    const { api, clock } = this.#given;
    for (let after: string | null = cursor; after !== null; ) {
      const page: EventPage = await inTime(clock, api.get("events.list", { query: { session, kind: [REACHED], after } }));
      if (page.items.some((item) => item.state === "read" && item.event.kind === REACHED && item.event.data.harness_id === id)) return true;
      after = page.next ?? null;
    }
    return false;
  }
}
