// The start of the page: the door first, then the shell. Nothing here runs before the code is out
// of the address: `enter` takes it out before its first request.
//
// A code is handed in wherever it appears in the fragment, also on a move within the page, as when
// the person pastes the address of `hive open --print` into a tab that shows the page already: the
// code leaves the address in the place of its entry of the history before anything else, so that
// no entry keeps it, and the door is gone through again. A page that is open goes on with the
// credential that the code gave, and a page whose door was closed loads again with it.
//
// Once the door is open, the shell loads the project tree, unnarrowed, which the filter of the
// head draws, and loads it again at the pace of the page whenever the live stream marks the lists
// stale. Until a first tree comes, it is asked again after `RETRY_MS`. Where the daemon ends the
// credential, on any request or on the stream, the page forgets it and closes the door, and a page
// that is closed asks nothing more. Where the daemon does not answer at the start, the page says so.
//
// Every tab of the origin shares the credential ([`./door/credential.ts`]). A tab whose door is
// closed takes the one that another tab kept, and loads again with it, whatever the order in which
// the event of the storage and the answers that the tab still waits for come: the page forgets the
// credential that the daemon refused and no other, and a door that closes while the page holds a
// credential that is not the refused one loads the page again with it. Once a tab is told that
// another tab found a credential refused, it never sends it: where another tab empties the storage
// of the one that this tab holds, the page drops it and closes its door, as a refusal would. A page
// that closed so while it went through the door with a code loads again with the credential that
// the code gave.
//
// Only a page that is shown holds a stream ([`./live/store.ts`]): a page that starts hidden, as a
// tab opened in the background, is paused from its first load until it is shown.
//
// The chosen projects follow the address ([`./filter/filter.ts`]): an id that the tree does not
// hold is taken out of the address, in the place of its entry of the history, and the status line
// says which. The page keeps its last choice in the storage of its origin, and an opening by a
// code whose address names no project takes it (D4). The choice is judged only against a tree that
// came: until one comes, the address stays as it is, nothing is said of it, and every project is
// shown.
//
// Where within the tab the address is stands through all of this: the code is taken out of the
// fragment alone, and a change of the choice keeps the path. The shell gives it to the tab as one
// value while its names stay, and goes within the tab where the tab says ([`./context.ts`]).

import { computed, type Ref, ref, shallowRef, watch } from "vue";

import { Api, Refused } from "../api/client.ts";
import type { ProjectId, ProjectView } from "../api/generated.ts";
import { framesOf } from "../api/stream.ts";
import { toProjects, toWithin } from "./address.ts";
import { browserClock, type PageClock } from "./clock.ts";
import type { Shell } from "./context.ts";
import { CHOSEN_KEY, Credential } from "./door/credential.ts";
import { type Closed, codeOf, type Door, enter } from "./door/open.ts";
import { kept, notice, readKept, settle } from "./filter/filter.ts";
import { Pacer } from "./live/pacer.ts";
import { LiveHub, RETRY_MS } from "./live/store.ts";
import { type Router, router } from "./router.ts";

/** What the page shows: the door closed and why, the daemon that does not answer, or the shell. */
export type Booted =
  | { state: "opening" }
  | { state: "unreached" }
  | { state: "closed"; why: Closed }
  | { state: "open"; shell: Shell };

/** The page as it starts in a window. */
export interface Page {
  booted: Ref<Booted>;
  router: Router;
  /** What the status line says of the choice of projects, or nothing. */
  notice: Ref<string>;
}

/** Whether two choices are the same, in the same order. */
function sameIds(a: ProjectId[] | null, b: ProjectId[] | null): boolean {
  return a === null || b === null ? a === b : a.length === b.length && a.every((id, at) => id === b[at]);
}

/** Starts the page in `window`, on `clock`: the clock of the browser, or one that a test moves. */
export function boot(window: Window, clock: PageClock = browserClock): Page {
  const credential = new Credential(window.localStorage);
  const send = window.fetch.bind(window);
  const api = new Api(send, credential);
  const live = new LiveHub(clock, async (after, lastId, projects, signal) => {
    const query = { ...(after === null || lastId !== null ? {} : { after }), ...(projects === null ? {} : { project: projects }) };
    return framesOf(await api.live(query, lastId, signal));
  });
  /** Takes the code out of the address, in the place of its entry of the history. */
  const clearHash = (): void => window.history.replaceState(null, "", window.location.pathname + window.location.search);

  /** A move within the page whose fragment holds a code: the code leaves the address before
   * anything else, and is handed in. Registered before the router, so that it runs first. */
  const moved = (): void => {
    const hash = window.location.hash;
    if (codeOf(hash) === null) return;
    clearHash();
    void handIn(hash);
  };
  window.addEventListener("popstate", moved);
  window.addEventListener("hashchange", moved);

  const page: Page = {
    booted: shallowRef<Booted>({ state: "opening" }),
    router: router({
      location: window.location,
      history: window.history,
      onMove(run) {
        window.addEventListener("popstate", run);
        return () => window.removeEventListener("popstate", run);
      },
    }),
    notice: ref(""),
  };
  // Read before `enter` takes the code out of the address.
  const opening = codeOf(window.location.hash) !== null;

  /** Closes the door: the stream stops, and no load of the tree waits. The credential that the
   * daemon refused is forgotten already, by the client of the API or by the door, which forget that
   * one alone. A credential that the page holds still is not the refused one: the page took it from
   * another tab, or a code gave it, after the refused request left, and the page loads again with
   * it. */
  function close(why: Closed): void {
    cancelTree?.();
    cancelTree = null;
    pacer?.stop();
    live.stop(true);
    page.booted.value = { state: "closed", why };
    if (credential.token() !== null) window.location.reload();
  }

  /** Whether the door stands closed now: an event of the storage, or an answer that the page
   * waited for, may have closed it meanwhile. */
  const closedNow = (): boolean => page.booted.value.state === "closed";

  /** Whether an error is the end of the credential, which closes the door. */
  function ended(error: unknown): boolean {
    if (!(error instanceof Refused && error.ended)) return false;
    close("ended");
    return true;
  }

  /** Goes through the door again with a code that a move brought. A page that is open goes on with
   * the credential that it gave, and one whose door was closed, or whose daemon did not answer,
   * loads again with it. */
  async function handIn(hash: string): Promise<void> {
    let door: Door;
    try {
      // The move took the code out of the address already.
      door = await enter({ api, credential, hash, clearHash: () => {} });
    } catch {
      if (page.booted.value.state !== "open") page.booted.value = { state: "unreached" };
      return;
    }
    if (!door.open) close(door.why);
    else if (page.booted.value.state !== "open") window.location.reload();
  }

  const projects = ref<ProjectView[]>([]);
  const chosen: Ref<ProjectId[] | null> = ref(null);
  /** Whether a tree of projects came, against which the choice of the address is judged. */
  let tree = false;
  let cancelTree: (() => void) | null = null;
  /** The pace of the loads of the tree, once the door is open. */
  let pacer: Pacer | null = null;

  /** Settles the choice of the address against the tree, and takes out of the address what the
   * tree does not hold. */
  function choose(opened: boolean): void {
    const address = page.router.address.value;
    const last = opened ? readKept(window.localStorage.getItem(CHOSEN_KEY)) : null;
    const settled = settle(address.projects, last, opened, projects.value);
    const said = notice(settled, projects.value);
    // The address that the page itself wrote in the place of the one before keeps what was said.
    if (said !== "" || !sameIds(address.projects, chosen.value)) page.notice.value = said;
    // The same ids keep the same value, so that a move within the tab or a reload of the tree,
    // which settle the choice again, run no watch of it.
    if (!sameIds(settled.chosen, chosen.value)) chosen.value = settled.chosen;
    if (!sameIds(settled.chosen, address.projects)) page.router.go(toProjects(address, settled.chosen), true);
  }

  /** Loads the project tree, unnarrowed, and settles the choice against it: the first tree with
   * the restore of an opening. A tree that does not come keeps the one before, and until a first
   * one came, it is asked again after `RETRY_MS`. */
  async function loadProjects(): Promise<void> {
    try {
      projects.value = (await api.get("projects.list")).items;
    } catch (error) {
      if (ended(error) || tree || cancelTree !== null) return;
      cancelTree = clock.after(RETRY_MS, () => {
        cancelTree = null;
        if (page.booted.value.state !== "closed") void loadProjects();
      });
      return;
    }
    const first = !tree;
    tree = true;
    if (page.booted.value.state === "open") choose(first && opening);
  }

  async function start(): Promise<void> {
    let door: Door;
    try {
      door = await enter({ api, credential, hash: window.location.hash, clearHash });
    } catch {
      page.booted.value = { state: "unreached" };
      return;
    }
    if (!door.open) {
      close(door.why);
      return;
    }
    // Another tab emptied the storage of the credential that the page held while a code went
    // through the door, and the page closed: it loads again with the credential that the code gave.
    if (closedNow()) {
      close("ended");
      return;
    }
    await loadProjects();
    if (closedNow()) return;
    if (tree) choose(opening);
    watch(
      () => page.router.address.value,
      () => {
        if (tree) choose(false);
      },
    );
    watch(chosen, (now) => {
      const text = kept(now);
      if (text === null) window.localStorage.removeItem(CHOSEN_KEY);
      else window.localStorage.setItem(CHOSEN_KEY, text);
    });
    const paced = new Pacer(clock, loadProjects);
    pacer = paced;
    live.subscribe((mark) => {
      if (mark.all || mark.lists) paced.want(mark);
    });
    watch(live.state, (state) => {
      if (state === "ended" && page.booted.value.state === "open") close("ended");
    });
    page.booted.value = {
      state: "open",
      shell: {
        api,
        live,
        clock,
        installation: ref(door.installation),
        projects,
        chosen,
        within: computed<readonly string[]>((before) => {
          const now = page.router.address.value.within ?? [];
          return before !== undefined && before.length === now.length && before.every((name, at) => name === now[at]) ? before : now;
        }),
        // Onto the address of the tab that is shown, whichever tab calls: a tab calls it only while
        // it is shown ([`./context.ts`]).
        goWithin: (within, replace = false) => page.router.go(toWithin(page.router.address.value, within), replace),
      },
    };
  }

  void start();
  window.addEventListener("storage", (event) => {
    const change = credential.adopt(event);
    if (change === "dropped") close("ended");
    else if (change === "taken" && page.booted.value.state === "closed") window.location.reload();
  });
  window.addEventListener("visibilitychange", () => (window.document.hidden ? live.hidden() : live.shown()));
  if (window.document.hidden) live.hidden();
  return page;
}
