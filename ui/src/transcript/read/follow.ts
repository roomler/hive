// The conversation as the page follows it: its newest page, then the stream of what the harness writes,
// and older pages as the person asks for them.
//
// - **Nothing falls between.** The page comes first, and the stream starts after its `newer`. An item that
//   comes again takes the place of the one of its id (`./held.ts`). The server gives such items in a frame of
//   their own, whose cursor is the one at which the stream stands already.
// - **The page comes before its stream, each time.** Where the newest page is asked for again, as after a
//   reset, or where the stream has caught up and there is still no page, the stream is closed, and opened
//   after the `newer` of the page that came. So what the harness writes meanwhile stands in its order.
// - **A break loses nothing.** Where the stream breaks, it goes on after the last frame that was taken,
//   `RETRY_MS` or what the server's `retry` said later. A stream that brings nothing for `SILENT_MS` is
//   broken.
// - **What no longer stands is dropped.** A `reset` says that the file was cut or is another one: the newest
//   page is loaded and takes the place of everything that was held, which goes as well where that page has
//   nothing to read. The page says why. An older page whose cursor fits the file no longer (`410`) says the
//   same.
// - **No conversation is no error.** An `unread` is shown in the server's words, and what the page read
//   before stays on it. The stream says when there is one again. A page that is unread though the stream had
//   caught up, as where the file is locked for a moment, begins the stream anew after the retry time.
// - **A page is not waited for without an end.** One that has not come after `PAGE_MS` is given up, and
//   `late` says so: a browser opens few connections to one address, and those of other tabs may hold them all.
// - **One stream.** It is closed with the view, and while the page is hidden (`pause`), since the server and
//   the browser have few of them. One that the server has no place for is asked again, and one that fails
//   at the server ever more seldom, up to `RETRY_MOST_MS`, while what is held stays. One that is refused
//   for what it asks would be refused again: what is held stays, `refused` says why, and the stream is asked
//   for again once the page is loaded, or was hidden and is shown. Whether a cursor still fits the file is
//   no refusal: the stream says that with a `reset`.
// - **A hidden page asks for nothing.** Where its newest page did not come, it is asked for once it is shown.
// - **What is held has a bound.** Of more than `HELD_MOST` items the oldest go, down to `HELD_KEPT` or a few
//   more, while the page follows the end (`bounds`). They are lines before the first that is held as any
//   other, and come again with their page when the person scrolls there.
// - **A short page is no start.** A page of few items, or of none, may name an older one, as where it holds
//   records of the harness's own: the page goes on with that one by itself where it brought none. Where no
//   older one is named, the server gives no line before, and says why where it held lines back
//   (`heldBack`).

import { type Ref, ref, shallowRef } from "vue";

import { Refused } from "../../api/client.ts";
import type { TranscriptAppended, TranscriptCursor, TranscriptItem, TranscriptPage, TranscriptResetReason } from "../../api/generated.ts";
import type { PageClock } from "../../shell/clock.ts";
import { RETRY_MS, SILENT_MS } from "../../shell/live/store.ts";
import { visible } from "../../shell/visible.ts";
import type { TranscriptFrame } from "./frames.ts";
import { Held } from "./held.ts";

/** How long a page is waited for. */
export const PAGE_MS = 10_000;

/** The longest time before a stream that the server refuses is asked for again. */
export const RETRY_MOST_MS = 60_000;

/** What the server says, as the page writes it: a name in it may be an agent's. */
const words = (said: { says: string } | null | undefined): string | null => (said == null ? null : visible(said.says));

/** The most items that are held while the page follows the end, and how many are left where there were more. */
export const HELD_MOST = 5_000;
export const HELD_KEPT = 3_000;

/** How many items a part of what the stream gave has at the least, before the next one begins. */
const PART = 50;

/** A part of what is held, which can go with all that stands before it: a page, or what the stream gave. */
interface Part {
  /** Its first item. */
  id: string;
  /** What the page of the lines before it is asked for with, or `null` where there is none. */
  before: TranscriptCursor | null;
  /** How many records of the harness's own stand in it. */
  passed: number;
}

/** Where a conversation comes from. Both throw as the client of the API does. */
export interface Source {
  /** The newest page, or the one before a cursor. */
  page(before: TranscriptCursor | null, signal: AbortSignal): Promise<TranscriptPage>;
  /** The stream after `after`, or after `lastId`, which a reconnect names. */
  stream(after: TranscriptCursor | null, lastId: TranscriptCursor | null, signal: AbortSignal): Promise<AsyncIterable<TranscriptFrame>>;
  /** The credential of the page ended. */
  ended(): void;
}

/** What the page knows of the stream. */
export type StreamState =
  | "connecting"
  /** Every line comes as it is written. */
  | "live"
  | "retrying"
  /** The server serves as many conversations as it can. */
  | "busy"
  /** The server refused it for what it asks, and `refused` says why. It is not asked again by itself. */
  | "refused"
  /** The page is hidden, and gave the stream back. */
  | "paused"
  /** Nothing is followed: the conversation is not there, or the view closed. */
  | "off";

/** What the page knows of the older lines. */
export type OlderState =
  /** There are some, and they are asked for on demand. */
  | "some"
  | "loading"
  /** The last answer did not come: the person asks again. */
  | "failed"
  /** The server gives no line before those that are held: they start at the first of the file, or `heldBack`
   * says why not. */
  | "none";

/** Why everything that was held was dropped. */
export type Dropped = Exclude<TranscriptResetReason, "found">;

export class Conversation {
  readonly held = new Held();
  /** Moves on each change of `held`, which is no reactive value itself. */
  readonly changes = ref(0);
  /** Whether a first answer came. */
  readonly loaded = ref(false);
  /** What the server says where there is no conversation to read, or `null`. */
  readonly unread: Ref<string | null> = ref(null);
  /** Whether the last page that was asked for did not come within `PAGE_MS`. */
  readonly late: Ref<boolean> = ref(false);
  /** What went wrong with the last request of the newest page, or `null`. */
  readonly problem: Ref<string | null> = ref(null);
  readonly stream: Ref<StreamState> = ref("connecting");
  /** Why the server refused the stream, with no full stop at its end, or `null`. */
  readonly refused: Ref<string | null> = ref(null);
  readonly older: Ref<OlderState> = ref("none");
  /** What the server says of the lines before those held that it holds back, or `null`. */
  readonly heldBack: Ref<string | null> = ref(null);
  /** Whether the server has no such session, or no conversation of the worker in it. It is not asked again. */
  readonly missing: Ref<boolean> = ref(false);
  /** Why the page dropped what it held last, or `null`. */
  readonly dropped: Ref<Dropped | null> = shallowRef(null);
  /** How many records of the harness's own stand among the lines held, which give no item. */
  readonly passed = ref(0);
  /** The bytes of a last line that the harness had not ended when the newest page was made. */
  readonly unfinished = ref(0);

  readonly #clock: PageClock;
  readonly #source: Source;
  #before: TranscriptCursor | null = null;
  #after: TranscriptCursor | null = null;
  #lastId: TranscriptCursor | null = null;
  #retryMs = RETRY_MS;
  /** The load of the newest page, or `null` where none runs. */
  #loading: AbortController | null = null;
  #olderLoad: AbortController | null = null;
  /** The parts of what is held, the oldest first. */
  #parts: Part[] = [];
  /** How many records stand before the first part and after the lines that were not loaded yet: those of pages
   * that held no item. They go to the part that comes before them. */
  #loose = 0;
  /** Whether the newest page had nothing to read. */
  #nothing = false;
  /** Whether what is held still has to give way to the newest page. */
  #stale = true;
  /** Whether what is held is of a file that is gone, and goes whatever the next page says. */
  #gone = false;
  /** Whether the last word of the stream was that the file reads. */
  #reads = false;
  /** How often the stream reset what is held since it caught up last. */
  #takenBack = 0;
  /** How often in a row the server refused the stream. */
  #refusals = 0;
  /** What came again while older lines are loaded, which may be asked for in the state of before. */
  #meanwhile: TranscriptItem[][] = [];
  #connection: AbortController | null = null;
  #cancelRetry: (() => void) | null = null;
  #stopped = false;

  constructor(clock: PageClock, source: Source) {
    this.#clock = clock;
    this.#source = source;
  }

  start(): void {
    void this.#load();
  }

  /** Lets go of everything. */
  stop(): void {
    this.#stopped = true;
    this.#loading?.abort();
    this.#olderLoad?.abort();
    // An answer that comes all the same is taken by nobody.
    this.#loading = null;
    this.#olderLoad = null;
    this.#cancelRetry?.();
    this.#close();
    this.stream.value = "off";
  }

  /** Gives the stream back, as a page that is hidden does. What is held stays. */
  pause(): void {
    if (this.#stopped || this.stream.value === "off") return;
    this.#refusals = 0;
    this.#cancelRetry?.();
    this.#cancelRetry = null;
    this.#close();
    this.stream.value = "paused";
  }

  /** Goes on after what the page holds. */
  resume(): void {
    if (this.stream.value !== "paused") return;
    // A page that is still wanted opens the stream when it comes, which one that is paused does not.
    this.stream.value = "connecting";
    if (!this.#stale) this.#open();
    else void this.#load();
  }

  /** Loads the lines before those that are held, on until a page brings an item. */
  async loadOlder(): Promise<void> {
    if (this.#before === null || this.#olderLoad !== null || this.#loading !== null || this.#stopped) return;
    const load = new AbortController();
    this.#olderLoad = load;
    this.#meanwhile = [];
    this.older.value = "loading";
    try {
      while (this.#before !== null) {
        const page = await this.#page(this.#before, load);
        if (this.#olderLoad !== load) return;
        // Why there is nothing to read at the moment, the stream says.
        if (page.unread != null) throw new Error("the lines before cannot be read now");
        const first = page.items.find((item) => !this.held.has(item.id));
        this.held.prepend(page.items);
        this.#loose += page.passed;
        if (first !== undefined) {
          this.#parts.unshift({ id: first.id, before: page.older ?? null, passed: this.#loose });
          this.#loose = 0;
        }
        for (const items of this.#meanwhile) this.held.again(items);
        this.#meanwhile = [];
        this.passed.value += page.passed;
        this.#before = page.older ?? null;
        this.heldBack.value = words(page.held_back);
        this.changes.value += 1;
        if (page.items.length > 0) break;
      }
      this.#olderLoad = null;
      this.older.value = this.#before === null ? "none" : "some";
    } catch (error) {
      if (this.#olderLoad !== load) return;
      this.#olderLoad = null;
      this.older.value = "failed";
      if (error instanceof Refused && error.ended) this.#ends();
      else if (error instanceof Refused && error.problem?.error === "cursor_unknown") this.#drop("replaced");
    }
  }

  /** Drops the oldest items where more than `HELD_MOST` are held and the page follows the end, but none from
   * the number `spare` on. */
  bounds(follows: boolean, spare: number | null): void {
    const { held } = this;
    if (!follows || held.end - held.first <= HELD_MOST || this.#olderLoad !== null || this.#loading !== null) return;
    const most = Math.min(held.end - HELD_KEPT, spare ?? held.end);
    const numbers = this.#parts.map((part) => held.numberOf(part.id) ?? held.end);
    const at = numbers.map((number) => number <= most).lastIndexOf(true);
    const part = this.#parts[at];
    if (at < 1 || part === undefined || part.before === null) return;
    held.drop(numbers[at]!);
    this.#parts = this.#parts.slice(at);
    this.#loose = 0;
    this.#before = part.before;
    this.older.value = "some";
    this.heldBack.value = null;
    this.passed.value = this.#parts.reduce((sum, { passed }) => sum + passed, 0);
  }

  /** Adds what the stream gave after `place`, to the last part or as one of its own. */
  #follows({ items, passed }: TranscriptAppended, place: TranscriptCursor | null): void {
    const { held } = this;
    const first = items.find((item) => !held.has(item.id));
    const last = this.#parts.at(-1);
    if (first !== undefined && (last === undefined || (place !== null && held.end - (held.numberOf(last.id) ?? held.end) >= PART))) this.#parts.push({ id: first.id, before: place, passed });
    else if (last !== undefined) last.passed += passed;
    else this.#loose += passed;
    held.append(items);
  }

  /** Asks for a page, for `PAGE_MS` at the most. */
  async #page(before: TranscriptCursor | null, load: AbortController): Promise<TranscriptPage> {
    let late = false;
    const cancel = this.#clock.after(PAGE_MS, () => {
      late = true;
      load.abort();
    });
    try {
      return await this.#source.page(before, load.signal);
    } finally {
      cancel();
      if (this.#loading === load || this.#olderLoad === load) this.late.value = late;
    }
  }

  /** Loads the newest page, which takes the place of everything held, and then opens the stream after it. */
  async #load(): Promise<void> {
    this.#close();
    if (this.stream.value !== "paused") this.stream.value = "connecting";
    this.#loading?.abort();
    this.#stale = true;
    this.#olderLoad?.abort();
    this.#olderLoad = null;
    if (this.older.value === "loading") this.older.value = "some";
    this.#cancelRetry?.();
    this.#cancelRetry = null;
    const load = new AbortController();
    this.#loading = load;
    try {
      const page = await this.#page(null, load);
      if (this.#loading !== load) return;
      this.#loading = null;
      this.#take(page);
    } catch (error) {
      if (this.#loading !== load) return;
      this.#loading = null;
      this.#fails(error);
      return;
    }
    if (this.stream.value !== "paused") {
      // The stream had caught up, and the page says that there is nothing to read: it is no news to the
      // stream, which is asked anew after a while.
      if (this.#nothing && this.#reads) this.#again(() => this.#open());
      else this.#open();
    }
    if (this.held.first === this.held.end) void this.loadOlder();
  }

  #take(page: TranscriptPage): void {
    this.problem.value = null;
    this.loaded.value = true;
    this.#stale = false;
    this.unread.value = words(page.unread);
    this.#nothing = page.unread != null;
    // What the page read before stays on it where there is nothing to read now, but for that of a file that is
    // gone, whose place the page takes with nothing in it.
    if (!this.#nothing || this.#gone) {
      this.#gone = false;
      this.held.clear();
      this.held.append(page.items);
      const first = page.items[0];
      this.#parts = first === undefined ? [] : [{ id: first.id, before: page.older ?? null, passed: page.passed }];
      this.#loose = first === undefined ? page.passed : 0;
      this.passed.value = page.passed;
      this.unfinished.value = page.unfinished;
      this.#before = page.older ?? null;
      this.heldBack.value = words(page.held_back);
      this.older.value = this.#before === null ? "none" : "some";
    }
    this.#after = page.newer ?? null;
    this.#lastId = null;
    this.changes.value += 1;
  }

  #fails(error: unknown): void {
    if (error instanceof Refused && error.ended) return this.#ends();
    if (error instanceof Refused && error.status === 404) {
      this.missing.value = true;
      this.problem.value = null;
      this.#close();
      this.stream.value = "off";
      return;
    }
    this.problem.value = error instanceof Refused ? `The daemon refused the conversation: ${error.message}` : "The daemon did not answer. The page asks again.";
    if (this.stream.value !== "paused") this.#again(() => void this.#load());
  }

  #ends(): void {
    this.stop();
    this.#source.ended();
  }

  /** The stream says that what is held no longer stands. Where it says so again before it caught up, the
   * next page waits, so that a file which changes without an end is not asked for without one. */
  #resets(reason: Dropped | null): void {
    this.#reads = true;
    this.#takenBack += 1;
    if (this.#takenBack === 1) return this.#drop(reason);
    if (reason !== null) this.dropped.value = reason;
    this.#close();
    this.#gone = true;
    this.#stale = true;
    this.#olderLoad?.abort();
    this.#olderLoad = null;
    if (this.older.value === "loading") this.older.value = "some";
    this.#again(() => void this.#load());
  }

  /** What is held no longer stands: the newest page is loaded again. */
  #drop(reason: Dropped | null): void {
    if (reason !== null) this.dropped.value = reason;
    this.#gone = true;
    void this.#load();
  }

  #close(): void {
    this.#connection?.abort();
    this.#connection = null;
  }

  #open(): void {
    const connection = new AbortController();
    this.#connection = connection;
    this.#reads = false;
    this.refused.value = null;
    this.stream.value = "connecting";
    void this.#follow(connection).catch((error: unknown) => this.#broke(connection, error));
  }

  async #follow(connection: AbortController): Promise<void> {
    // The silence counts from the request on, so a request that is never answered breaks too.
    const listen = (): (() => void) => this.#clock.after(SILENT_MS, () => connection.abort());
    let cancelSilence = listen();
    try {
      const frames = await this.#source.stream(this.#lastId === null ? this.#after : null, this.#lastId, connection.signal);
      for await (const frame of frames) {
        if (this.#connection !== connection) return;
        cancelSilence();
        cancelSilence = listen();
        this.#frame(frame);
      }
    } finally {
      cancelSilence();
    }
    throw new Error("the stream ended");
  }

  #frame(frame: TranscriptFrame): void {
    switch (frame.kind) {
      case "retry":
        this.#retryMs = frame.ms;
        return;
      case "appended": {
        const place = this.#lastId ?? this.#after;
        const again = frame.data.cursor === place;
        this.#lastId = frame.data.cursor;
        // Without a page there is nothing that it follows on: the page that is loaded at `caught_up` holds it.
        if (this.#nothing) return;
        if (again) {
          this.held.again(frame.data.items);
          if (this.#olderLoad !== null) this.#meanwhile.push(frame.data.items);
          this.changes.value += 1;
          return;
        }
        this.#follows(frame.data, place);
        this.passed.value += frame.data.passed;
        this.unfinished.value = 0;
        this.changes.value += 1;
        return;
      }
      case "reset":
        this.#resets(frame.data.reason === "found" ? null : frame.data.reason);
        return;
      case "caught_up":
        this.#lastId = frame.data.cursor;
        this.stream.value = "live";
        this.#reads = true;
        this.#takenBack = 0;
        this.#refusals = 0;
        // The file reads again. What is held stands, with what the stream gave since. Where the newest page had
        // nothing to read, the stream may have begun at the end of a file that no page holds yet.
        // Why there is nothing stays said until that page came: before it, nobody knows what was said.
        if (this.#nothing) void this.#load();
        else this.unread.value = null;
        return;
      case "unread":
        this.unread.value = words(frame.data);
        this.stream.value = "live";
        this.#reads = false;
        this.#refusals = 0;
        return;
      case "other":
        if (frame.id !== null) this.#lastId = frame.id;
        return;
      case "alive":
        return;
    }
  }

  #broke(connection: AbortController, error: unknown): void {
    if (this.#connection !== connection) return;
    connection.abort();
    this.#connection = null;
    if (error instanceof Refused && error.ended) return this.#ends();
    const busy = error instanceof Refused && error.problem?.error === "busy";
    const refused = error instanceof Refused && !busy;
    if (refused && error.status < 500) {
      this.refused.value = visible(error.message.replace(/\.+$/, ""));
      this.stream.value = "refused";
      return;
    }
    this.stream.value = busy ? "busy" : "retrying";
    if (refused) this.#refusals += 1;
    const wait = refused ? Math.max(this.#retryMs, Math.min(RETRY_MOST_MS, this.#retryMs * 2 ** (this.#refusals - 1))) : this.#retryMs;
    this.#again(() => this.#open(), wait);
  }

  #again(run: () => void, wait = this.#retryMs): void {
    this.#cancelRetry?.();
    this.#cancelRetry = this.#clock.after(wait, () => {
      this.#cancelRetry = null;
      if (!this.#stopped) run();
    });
  }
}
