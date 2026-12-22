// The address as a value that the page follows: a change of tab, of where within the tab, or of
// projects is a new entry of the browser's history, and going back or forth changes the page as it
// was. A root address, or a tab that is not shown, is replaced by the start of the first tab that
// is shown, with its projects kept ([`./Shell.vue`]). Going to the address that the page shows
// already adds no entry.
//
// An entry in which a view was opened also keeps the way back ([`./views.ts`]): the address that the
// view was opened from, and those before it where one view was opened from another. It stands in the
// data of the entry and never in the address, so a reload of the view still knows the way back, and a
// link to the view, which any page may hold, names none. A move within the view and a change of
// projects keep it, and a change of tab leaves it. What the data of an entry holds is read as addresses
// of this page alone.

import { type Ref, ref } from "vue";

import { type Address, BASE, read, same, write } from "./address.ts";

/** What the router needs of the window: its location and its history, and the event of a move. */
export interface Place {
  location: { pathname: string; search: string };
  history: { readonly state?: unknown; pushState(data: unknown, unused: string, url: string): void; replaceState(data: unknown, unused: string, url: string): void };
  onMove(run: () => void): () => void;
}

/** The address that the page follows. */
export interface Router {
  address: Ref<Address>;
  /** Goes to an address, as a new entry of the history or in the place of the current one. */
  go(address: Address, replace?: boolean): void;
  /** The way back of this entry, the address that the view was opened from last. Empty where the
   * entry is no view's, or its view was opened from none, as by a link of another page. */
  trail: Ref<readonly Address[]>;
  /** Goes to the address of a view as a new entry, whose way back leads to the address of now. */
  open(address: Address): void;
  /** Goes to `address`, the last of the way back, as a new entry with what is before it as its own way back. */
  back(address: Address): void;
  /** Stops following the window. */
  stop(): void;
}

/** A router over a window. */
export function router(place: Place): Router {
  const address = ref<Address>(read(place.location.pathname, place.location.search));
  const trail = ref<readonly Address[]>(kept(place.history.state));
  const stop = place.onMove(() => {
    address.value = read(place.location.pathname, place.location.search);
    trail.value = kept(place.history.state);
  });
  /** Writes an entry whose way back is `way`. */
  function enter(next: Address, replace: boolean, way: readonly Address[]): void {
    const url = write(next);
    const data = way.length === 0 ? null : { trail: way.map(write) };
    if (replace) place.history.replaceState(data, "", url);
    else place.history.pushState(data, "", url);
    address.value = read(...split(url));
    trail.value = way;
  }
  return {
    address,
    trail,
    go(next, replace = false) {
      if (same(next, address.value)) return;
      enter(next, replace, next.tab === address.value.tab ? trail.value : []);
    },
    open(next) {
      if (!same(next, address.value)) enter(next, false, [...trail.value, address.value].slice(-TRAIL_MOST));
    },
    back(to) {
      enter(to, false, trail.value.slice(0, -1));
    },
    stop,
  };
}

/** The most addresses that a way back holds, the last ones. */
const TRAIL_MOST = 20;

/** The way back that the data of an entry holds, or none. */
function kept(data: unknown): Address[] {
  const trail = typeof data === "object" && data !== null && "trail" in data ? data.trail : null;
  if (!Array.isArray(trail)) return [];
  return trail.filter((url): url is string => typeof url === "string" && url.startsWith(BASE)).map((url) => read(...split(url)));
}

/** The path and the query of what `write` gave. */
function split(url: string): [string, string] {
  const at = url.indexOf("?");
  return at === -1 ? [url, ""] : [url.slice(0, at), url.slice(at)];
}
