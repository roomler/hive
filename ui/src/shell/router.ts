// The address as a value that the page follows: a change of tab, of where within the tab, or of
// projects is a new entry of the browser's history, and going back or forth changes the page as it
// was. A root address, or a tab that is not shown, is replaced by the start of the first tab that
// is shown, with its projects kept ([`./Shell.vue`]). Going to the address that the page shows
// already adds no entry.

import { type Ref, ref } from "vue";

import { type Address, read, same, write } from "./address.ts";

/** What the router needs of the window: its location and its history, and the event of a move. */
export interface Place {
  location: { pathname: string; search: string };
  history: { pushState(data: unknown, unused: string, url: string): void; replaceState(data: unknown, unused: string, url: string): void };
  onMove(run: () => void): () => void;
}

/** The address that the page follows. */
export interface Router {
  address: Ref<Address>;
  /** Goes to an address, as a new entry of the history or in the place of the current one. */
  go(address: Address, replace?: boolean): void;
  /** Stops following the window. */
  stop(): void;
}

/** A router over a window. */
export function router(place: Place): Router {
  const address = ref<Address>(read(place.location.pathname, place.location.search));
  const stop = place.onMove(() => {
    address.value = read(place.location.pathname, place.location.search);
  });
  return {
    address,
    go(next, replace = false) {
      if (same(next, address.value)) return;
      const url = write(next);
      if (replace) place.history.replaceState(null, "", url);
      else place.history.pushState(null, "", url);
      address.value = read(...split(url));
    },
    stop,
  };
}

/** The path and the query of what `write` gave. */
function split(url: string): [string, string] {
  const at = url.indexOf("?");
  return at === -1 ? [url, ""] : [url.slice(0, at), url.slice(at)];
}
