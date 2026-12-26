// What a session asks the person, for its conversation: the items of the inbox that wait and that name the session
// (`GET /v1/inbox`, narrowed to its run). They are the items that Needs you shows, read again as the live stream
// marks something stale, and answered as those are (`../answering.ts`). The page reads them once for all that draws
// them, as long as something does.
//
// An item that says that the session is done is left out: the conversation shows that, and the field for the next
// prompt stands under it.

import { type ShallowRef, shallowRef } from "vue";

import type { Api } from "../../../../api/client.ts";
import type { InboxItemView, InboxItemViewPage } from "../../../../api/generated.ts";
import type { Shell } from "../../../../shell/context.ts";
import type { Whose } from "../../../../transcript/place.ts";
import { takesAnswer } from "../../model/went.ts";
import { isAsked } from "../answer.ts";
import { AGAIN_MOST_MS, Follow, type Given, inTime } from "../follow.ts";

/** How many items one answer gives. */
const PAGE = 200;

/** Whether an item is one that a conversation shows: of its session, waiting and not answered by the person, and of its worker where it is that of
 * one. That of the session shows what a worker in it asks as well, since the session waits for it. */
export function isOf(item: InboxItemView, whose: Whose): boolean {
  return item.session === whose.session && item.kind.kind !== "done" && takesAnswer(item.state, null) && (whose.agent === null || item.agent === whose.agent);
}

/** What stands over an item in its conversation. */
export function overItem(item: InboxItemView): string {
  if (item.state === "taken") return "A standing rule answered this. You may still give another answer.";
  if (isAsked(item)) return "The session asks you.";
  return item.kind.kind === "permission" ? "The session asks for your permission." : "The session needs you.";
}

/** The items of one run. */
export class RunAsks {
  readonly items: ShallowRef<readonly InboxItemView[]> = shallowRef([]);
  /** Whether the last read failed, so that something may wait that is not shown. */
  readonly unread: ShallowRef<boolean> = shallowRef(false);
  readonly #given: Given;
  readonly #run: string;
  readonly #follow: Follow;
  #users = 0;

  constructor(given: Given, run: string) {
    this.#given = given;
    this.#run = run;
    this.#follow = new Follow(given, () => this.#look());
  }

  /** Something draws the items until the function given back is called. */
  uses(): () => void {
    this.#users += 1;
    if (this.#users === 1) this.#follow.begins();
    return () => {
      this.#users -= 1;
      if (this.#users === 0) this.#follow.ends();
    };
  }

  async #look(): Promise<number | null> {
    const { api, clock } = this.#given;
    try {
      const items: InboxItemView[] = [];
      for (let next: string | null = null; ; ) {
        const page: InboxItemViewPage = await inTime(clock, api.get("inbox.list", { query: { run: this.#run, limit: PAGE, ...(next === null ? {} : { next }) } }));
        items.push(...page.items);
        next = page.next ?? null;
        if (next === null) break;
      }
      this.items.value = items;
      this.unread.value = false;
      this.#follow.renews();
      return null;
    } catch {
      this.unread.value = true;
      // It is asked for again for as long as something draws it, after a pause that grows.
      return clock.now() + 2 * AGAIN_MOST_MS;
    }
  }
}

/** The items of each run, for each shell. */
const OF = new WeakMap<Api, Map<string, RunAsks>>();

/** The items of a run in the page under `shell`, or `null` where the daemon serves no inbox. */
export function asksOfRun(shell: Shell, run: string): RunAsks | null {
  if (!shell.installation.value.serves.includes("inbox")) return null;
  const runs = OF.get(shell.api) ?? new Map<string, RunAsks>();
  OF.set(shell.api, runs);
  let asks = runs.get(run);
  if (asks === undefined) runs.set(run, (asks = new RunAsks(shell, run)));
  return asks;
}
