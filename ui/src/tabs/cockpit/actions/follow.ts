// Asks the daemon for something again for as long as it may change: as the live stream marks something
// stale, where events that come close together make one look, and after a pause that grows where no event
// need come, as after a look that failed. What a question asks about is looked at at the pace of the
// shell, since the person waits for it, and what became of a command less often.

import { type Api, Refused, Unreached } from "../../../api/client.ts";
import type { Shell } from "../../../shell/context.ts";
import { all } from "../../../shell/live/marks.ts";
import { Pacer } from "../../../shell/live/pacer.ts";

/** How long a read waits for its answer, in milliseconds. */
export const READ_MS = 10_000;
/** The first pause before a look with no event, which doubles, and the longest one. */
export const AGAIN_MS = 2_000;
export const AGAIN_MOST_MS = 60_000;

/** What the actions take of the shell. Where it does not say whether the page is hidden, it is shown. */
export type Given = { api: Pick<Api, "command" | "get">; live: Pick<Shell["live"], "subscribe"> & Partial<Pick<Shell["live"], "isHidden">>; clock: Shell["clock"] };

/** What `read` gives, or an error where it gives nothing in time, so that nothing that the page asks
 * waits without an end. */
export function inTime<T>(clock: Shell["clock"], read: Promise<T>): Promise<T> {
  return new Promise((done, fail) => {
    const cancel = clock.after(READ_MS, () => fail(new Unreached("the daemon gave no answer in time")));
    void read.then(done, fail).finally(cancel);
  });
}

/** Looks again and again, from `begins` to `ends`. */
export class Follow {
  readonly #given: Given;
  readonly #pacer: Pacer;
  #gap: number;
  #pause = AGAIN_MS;
  #cancel: (() => void) | null = null;
  #leave: (() => void) | null = null;
  /** When the last look began, and what calls off the one that an event asked for. */
  #last = -Infinity;
  #soon: (() => void) | null = null;

  /** `look` gives the time of the clock until which it is to look again with no event, or `null` where the
   * events are enough. An event asks for the next look `gap` milliseconds after the last one began, and no
   * sooner than the shell loads. */
  constructor(given: Given, look: () => Promise<number | null>, gap = 0) {
    this.#given = given;
    this.#gap = gap;
    this.#pacer = new Pacer(given.clock, async () => {
      this.#last = given.clock.now();
      this.#again(await look());
    });
  }

  /** Something may change from now on: it is looked at at once, since its event may have come before. */
  begins(): void {
    this.#leave ??= this.#given.live.subscribe(() => this.#marked());
    this.#pacer.want(all());
  }

  /** Something else than an event says that what is looked at may have changed. */
  asks(): void {
    if (this.#leave !== null) this.#marked();
  }

  /** The same, where the person waits for it: it is looked at at once, whenever the last look was. A look that runs
   * began before this, so another follows it. */
  asksNow(): void {
    if (this.#leave === null) return;
    this.#soon?.();
    this.#soon = null;
    this.#pacer.want(all());
  }

  /** From now on an event asks for the next look `gap` milliseconds after the last one began. */
  keeps(gap: number): void {
    this.#gap = gap;
  }

  /** The pause before a look with no event begins anew. */
  renews(): void {
    this.#pause = AGAIN_MS;
  }

  /** Nothing that is looked at may change any more. */
  ends(): void {
    this.#leave?.();
    this.#leave = null;
    this.#pacer.stop();
    this.#rests();
    this.#soon?.();
    this.#soon = null;
  }

  /** An event asks for a look, which the events that come before it began share. */
  #marked(): void {
    const { clock } = this.#given;
    this.#soon ??= clock.after(Math.max(0, this.#last + this.#gap - clock.now()), () => {
      this.#soon = null;
      this.#pacer.want(all());
    });
  }

  #again(until: number | null): void {
    this.#rests();
    if (until === null || this.#leave === null) return;
    const { clock } = this.#given;
    this.#cancel = clock.after(Math.min(this.#pause, Math.max(0, until - clock.now())), () => this.#pacer.want(all()));
    this.#pause = Math.min(2 * this.#pause, AGAIN_MOST_MS);
  }

  #rests(): void {
    this.#cancel?.();
    this.#cancel = null;
  }
}

/** What the daemon says of a session: how it stands, that it knows none by this id, or `null` where it
 * gave no answer. */
export async function sessionOf(given: Given, session: string) {
  try {
    return (await inTime(given.clock, given.api.get("sessions.get", { values: { session } }))).item;
  } catch (error) {
    return error instanceof Refused && error.status === 404 ? "gone" : null;
  }
}
