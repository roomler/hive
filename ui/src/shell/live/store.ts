// The live store: the one stream of the page, behind every panel of every tab.
//
// A tab loads its views, and then asks the store to follow the log after the cursor of the oldest
// answer that it holds, narrowed to the chosen projects (`start`), so that no event between two of
// its answers is passed over. The store reads the stream at the pace of the page, takes each
// frame, keeps the `id` of the last frame that it took, and tells every tab what the frame marks
// stale ([`./marks.ts`]). It keeps no event: a tab loads again what is stale, at the pace of
// [`./pacer.ts`].
//
// - **A break.** Where the stream ends, fails, or brings no frame and no comment for `SILENT_MS`
//   from the request on, the store lets the connection go, waits `RETRY_MS`, or what the last
//   `retry` frame said, and connects again with `Last-Event-ID`, the `id` of the last frame that
//   it took, `caught_up`, `reset`, `left` and a frame of a kind that the build does not know
//   among them. So nothing is missed, and nothing comes twice but what the contract gives again,
//   marked `again`. The `caught_up` of a connection after a break marks the lists stale: the
//   break may have been a sleep of the system, which the clock of the page did not count, and the
//   lists loaded again anchor the time that the page shows anew. A sleep that breaks no stream is
//   told by the tick of the tab, which compares the clock of the page with the wall clock
//   (`slept` of [`../clock.ts`]).
// - **Events left out.** A `reset` says that the cursor was unknown and events may be missing: the
//   store marks everything stale, the tab loads every view again, and the stream goes on after
//   the newest event. A `left` drops an event from the narrowing: the lists are loaded again.
// - **A hidden page.** Only a page that is shown holds a stream. A page hidden for
//   `HIDDEN_CLOSE_MS` closes its stream, so that it holds none of the daemon's places for streams,
//   and while the page is hidden, or has given its stream back, `start` opens none: a load that
//   ends meanwhile, at midnight or after a failure, leaves the stream to `shown`. A page that
//   starts hidden is paused from its first load. When it is shown again, the store marks
//   everything stale, the tab loads every view again, and the stream starts after the cursor of
//   that load. A load that was under way when the page was shown may end first and start the
//   stream after the cursor of an answer that it kept from before the pause; the load of every
//   view that follows keeps that stream, which then reads the events of the pause as its backlog.
//   No event is missed, and the window is the length of that one load. A page that the browser
//   froze is cut off by the daemon and comes back the same way.
//   So a tab left in the background for a day reads no day of backlog and holds nothing that grew
//   meanwhile.
// - **A busy daemon.** `503 busy` is answered again after `RETRY_MS`, and the page says that it
//   waits for a place.
// - **A project that is gone.** `400 bad_parameter` names a chosen project that the daemon does not
//   know: the store marks everything stale, so that the shell loads the project tree again and
//   drops what is gone, and it connects again after `RETRY_MS` where the choice stayed the same.
// - **The end of the credential.** `401` ends the stream for good, and the client of the API tells
//   the credential, which closes the door ([`../door/credential.ts`]).

import { type Ref, ref } from "vue";

import { Refused } from "../../api/client.ts";
import type { Cursor, ProjectId } from "../../api/generated.ts";
import type { Frame } from "../../api/stream.ts";
import type { PageClock } from "../clock.ts";
import { all, any, markOf, type Mark, none } from "./marks.ts";

/** How long the page waits before it connects again, until a `retry` frame says otherwise: the
 * contract's `RETRY_MS`. */
export const RETRY_MS = 2_000;

/** A stream that brings no frame and no comment for this long is taken as broken: twice the
 * silence after which the contract sends a comment, `ALIVE_AFTER_MS`, and the contract's
 * `CUT_OFF_MS`. */
export const SILENT_MS = 30_000;

/** How long a hidden page keeps its stream. */
export const HIDDEN_CLOSE_MS = 5 * 60_000;

/** What the page shows of the stream. */
export type LiveState =
  /** No stream: nothing was loaded yet, or the page waits for a load after a pause. */
  | "idle"
  | "connecting"
  /** The backlog was given, and every event comes as it is written. */
  | "live"
  /** The stream broke, and the page connects again after `RETRY_MS`. */
  | "retrying"
  /** The daemon serves the most streams that it serves, and the page waits for a place. */
  | "busy"
  /** The page was hidden, and gave its stream back. */
  | "paused"
  /** The credential ended. */
  | "ended";

/** Opens the stream: after `after`, or after `lastId` where it names one, narrowed to `projects`.
 * It throws `Refused` or `Unreached` as the client does. */
export type Connect = (
  after: Cursor | null,
  lastId: Cursor | null,
  projects: ProjectId[] | null,
  signal: AbortSignal,
) => Promise<AsyncIterable<Frame>>;

/** The one stream of the page. */
export class LiveHub {
  readonly state: Ref<LiveState> = ref("idle");
  /** Whether the page is hidden now, in which nothing is read that no event asks for. */
  readonly isHidden: Ref<boolean> = ref(false);
  readonly #clock: PageClock;
  readonly #connect: Connect;
  readonly #listeners = new Set<(mark: Mark) => void>();
  #after: Cursor | null = null;
  #projects: ProjectId[] | null = null;
  #lastId: Cursor | null = null;
  #retryMs = RETRY_MS;
  /** The connection of the stream that the store follows, or `null` where it follows none. It
   * stays while the store waits to connect again. */
  #abort: AbortController | null = null;
  #cancelRetry: (() => void) | null = null;
  #cancelHidden: (() => void) | null = null;
  /** Whether the connection is one after a break, whose `caught_up` makes the tab load again. */
  #again = false;

  constructor(clock: PageClock, connect: Connect) {
    this.#clock = clock;
    this.#connect = connect;
  }

  /** Tells `listener` what each frame marks stale, until the function given back is called. */
  subscribe(listener: (mark: Mark) => void): () => void {
    this.#listeners.add(listener);
    return () => this.#listeners.delete(listener);
  }

  /** The `id` of the last frame taken, which a reconnect names. */
  get lastId(): Cursor | null {
    return this.#lastId;
  }

  /** Follows the log after `after`, the cursor of the oldest answer that the tab holds, narrowed
   * to `projects`. A stream that follows the same projects goes on, also while it waits to connect
   * again; another starts anew after `after`. While the page is hidden, or paused, no stream
   * starts: the store pauses, and `shown` asks for the load whose `start` opens it. */
  start(after: Cursor, projects: ProjectId[] | null): void {
    const same = this.#abort !== null && JSON.stringify(projects) === JSON.stringify(this.#projects);
    if (same) return;
    this.#close();
    this.#after = after;
    this.#lastId = null;
    this.#retryMs = RETRY_MS;
    this.#projects = projects;
    this.#again = false;
    if (this.isHidden.value || this.state.value === "paused") {
      this.state.value = "paused";
      return;
    }
    this.#open();
  }

  /** The page was hidden, or starts hidden. */
  hidden(): void {
    this.isHidden.value = true;
    this.#cancelHidden?.();
    this.#cancelHidden = this.#clock.after(HIDDEN_CLOSE_MS, () => {
      this.#cancelHidden = null;
      if (this.#abort === null) return;
      this.#close();
      this.state.value = "paused";
    });
  }

  /** The page was shown. After a pause, every view is stale, and the stream waits for the next
   * load to `start` it. */
  shown(): void {
    this.isHidden.value = false;
    this.#cancelHidden?.();
    this.#cancelHidden = null;
    if (this.state.value === "paused") {
      this.state.value = "idle";
      this.#tell(all());
    }
  }

  /** Stops the stream for good, as when the credential ended or the page goes. */
  stop(ended = false): void {
    this.#close();
    this.#cancelHidden?.();
    this.#cancelHidden = null;
    this.state.value = ended ? "ended" : "idle";
  }

  #tell(mark: Mark): void {
    if (!any(mark)) return;
    for (const listener of [...this.#listeners]) listener(mark);
  }

  #close(): void {
    this.#cancelRetry?.();
    this.#cancelRetry = null;
    this.#abort?.abort();
    this.#abort = null;
  }

  #open(): void {
    const abort = new AbortController();
    this.#abort = abort;
    this.state.value = "connecting";
    void this.#follow(abort).catch((error: unknown) => this.#broke(abort, error));
  }

  async #follow(abort: AbortController): Promise<void> {
    // The silence counts from the request on, so a request that is never answered breaks too.
    let cancelSilence = this.#clock.after(SILENT_MS, () => abort.abort());
    try {
      const frames = await this.#connect(this.#after, this.#lastId, this.#projects, abort.signal);
      for await (const frame of frames) {
        if (this.#abort !== abort) return;
        cancelSilence();
        cancelSilence = this.#clock.after(SILENT_MS, () => abort.abort());
        this.#take(frame);
      }
    } finally {
      cancelSilence();
    }
    throw new Error("the stream ended");
  }

  #take(frame: Frame): void {
    if (frame.kind === "retry") this.#retryMs = frame.ms;
    if (frame.kind === "caught_up") this.state.value = "live";
    // A connection after a break may follow a sleep of the system, which the clock of the page did
    // not count: the lists, loaded again, anchor the time anew. `caught_up` carries no time.
    if (frame.kind === "caught_up" && this.#again) {
      this.#again = false;
      this.#tell({ all: false, lists: true, runs: new Set() });
    }
    if (frame.kind === "event" || frame.kind === "reset" || frame.kind === "caught_up") this.#lastId = frame.id;
    // The id of a frame of a kind that the build does not know is the id of a frame taken too.
    if (frame.kind === "other" && frame.id !== null) this.#lastId = frame.id;
    this.#tell(markOf(none(), frame));
  }

  #broke(abort: AbortController, error: unknown): void {
    if (this.#abort !== abort) return;
    // The connection goes, and its body with it; `#abort` stays until the store connects again.
    abort.abort();
    if (error instanceof Refused && error.ended) {
      this.stop(true);
      return;
    }
    const refused = error instanceof Refused ? error.problem?.error : undefined;
    this.state.value = refused === "busy" ? "busy" : "retrying";
    if (refused === "bad_parameter") this.#tell(all());
    this.#cancelRetry = this.#clock.after(this.#retryMs, () => {
      this.#cancelRetry = null;
      if (this.#abort !== abort) return;
      this.#again = true;
      this.#open();
    });
  }
}
