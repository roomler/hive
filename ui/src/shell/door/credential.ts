// Where the page keeps its credential: in the web storage of its own origin, under one key.
//
// The storage of an origin is the page's alone: a page of another site, and a page of another
// port on the same machine, reads none of it, and the browser sends it to no server. The daemon
// sets no cookie and reads none. The credential holds while the daemon runs (its decision D3), so
// what the storage keeps across a restart of the browser is refused after a restart of the
// daemon, and then forgotten. Every tab of the origin shares it: a second tab opens with it, and
// a tab whose credential ended takes the one that another tab opened with a new code. Once a tab is
// told that another tab found a credential refused, it never sends it: where another tab empties
// the storage of the one that this tab holds, this tab drops it too, and it ends as a refusal would
// end it.
//
// The client of the API tells the credential when the daemon refuses it on any request, the
// door's own, a tab's or the stream's (`refused`). The credential forgets it and tells each
// listener of `onEnded`, so that the shell closes the door and the stream stops.

import type { Holder } from "../../api/client.ts";

/** The key of the credential in the storage of the origin. */
export const KEY = "hive.credential";

/** The key of the projects that the page last chose, which an opening by a code restores. */
export const CHOSEN_KEY = "hive.projects";

/** What the page needs of web storage: `window.localStorage`, or a map in a test. */
export interface Store {
  getItem(key: string): string | null;
  setItem(key: string, value: string): void;
  removeItem(key: string): void;
}

/** The credential of the page. */
export class Credential implements Holder {
  readonly #store: Store;
  readonly #ended = new Set<() => void>();
  #token: string | null;

  constructor(store: Store) {
    this.#store = store;
    this.#token = store.getItem(KEY);
  }

  /** The credential that the page asks with, or `null`. */
  token(): string | null {
    return this.#token;
  }

  /** Keeps a credential that a code gave. */
  keep(token: string): void {
    this.#token = token;
    this.#store.setItem(KEY, token);
  }

  /** Forgets a credential that the daemon refused, where the storage still holds that one. A
   * newer one that another tab kept meanwhile stays. */
  forget(refused: string): void {
    if (this.#token === refused) this.#token = null;
    if (this.#store.getItem(KEY) === refused) this.#store.removeItem(KEY);
  }

  /** The daemon refused `token` on a request: it is forgotten, and where it was the credential of
   * the page, each listener of `onEnded` is told. */
  refused(token: string): void {
    const ours = this.#token === token;
    this.forget(token);
    if (ours) for (const listener of [...this.#ended]) listener();
  }

  /** Tells `listener` when the credential of the page ends, until the function given back is
   * called. */
  onEnded(listener: () => void): () => void {
    this.#ended.add(listener);
    return () => this.#ended.delete(listener);
  }

  /** Takes what the storage holds now, after another tab changed it: the event `storage`, whose
   * key, old value and new value `change` gives. Gives `"taken"` where the page has a credential
   * that it did not have. Where the storage holds none, and the change took out of it the credential
   * that the page holds, which another tab forgets only once the daemon refused it, the page drops
   * it and each listener of `onEnded` is told: `"dropped"`. A page that holds another credential
   * keeps it. Gives `null` where nothing changed for the page. */
  adopt(change: { readonly key: string | null; readonly oldValue: string | null; readonly newValue: string | null }): "taken" | "dropped" | null {
    const stored = this.#store.getItem(KEY);
    if (stored !== null) {
      if (stored === this.#token) return null;
      this.#token = stored;
      return "taken";
    }
    const emptied = change.key === KEY && change.newValue === null;
    if (this.#token === null || !emptied || change.oldValue !== this.#token) return null;
    this.#token = null;
    for (const listener of [...this.#ended]) listener();
    return "dropped";
  }
}
