// Whether the page is in sight, and how many conversations this browser has in sight.
//
// A browser opens few connections to one address, as it speaks HTTP/1.1 to the daemon: six in all its
// tabs and windows together. A conversation in sight holds two of them, the stream of its lines and that of
// the events, and a request that finds none free waits until one is. So a page that is hidden holds neither,
// from the moment on that it is hidden, and asks for both again when it is shown.
//
// Each conversation in sight holds a lock of the browser that all of them share. It keeps nobody out: how
// many hold it is the count, which so takes no connection. A page that is not of this node has no such
// locks, and there the count is not known.

/** How many connections a browser opens to one address with HTTP/1.1, in all its tabs together. */
export const CONNECTIONS = 6;

const NAME = "hive-conversation-in-sight";

/** What this needs of the document. */
export type Page = Pick<Document, "hidden" | "addEventListener" | "removeEventListener">;

export class Sight {
  readonly #page: Page;
  readonly #locks: Pick<LockManager, "request" | "query"> | null;
  readonly #changed: (hidden: boolean) => void;
  #release: (() => void) | null = null;

  /** Calls `changed` each time the page is hidden and shown, until `stop`. */
  constructor(page: Page, locks: Pick<LockManager, "request" | "query"> | null, changed: (hidden: boolean) => void) {
    this.#page = page;
    this.#locks = locks;
    this.#changed = changed;
    this.#holds();
    page.addEventListener("visibilitychange", this.#turns);
  }

  get hidden(): boolean {
    return this.#page.hidden;
  }

  /** How many conversations this browser has in sight, or `null` where it does not say. */
  async count(): Promise<number | null> {
    try {
      const held = (await this.#locks?.query())?.held;
      return held?.filter((lock) => lock.name === NAME).length ?? null;
    } catch {
      return null;
    }
  }

  stop(): void {
    this.#page.removeEventListener("visibilitychange", this.#turns);
    this.#release?.();
    this.#release = null;
  }

  readonly #turns = (): void => {
    this.#holds();
    this.#changed(this.#page.hidden);
  };

  /** Holds the lock while the page is in sight. */
  #holds(): void {
    if (this.#page.hidden) {
      this.#release?.();
      this.#release = null;
    } else if (this.#release === null && this.#locks !== null) {
      const held = new Promise<void>((done) => (this.#release = done));
      // Where the browser gives no lock, the count is short of one, and nothing else is.
      this.#locks.request(NAME, { mode: "shared" }, () => held).catch(() => {});
    }
  }
}
