// How the graph follows its run, and the list of runs where the address names none. It subscribes
// to the stream of the shell (`../../shell/live/`), asks again what a mark makes stale at the pace
// of the shell (`Pacer`), and starts the stream after the cursor of its load for the chosen
// projects; a stream that runs for the same projects goes on (B17's `LiveHub.start`).
//
// - **Every figure is the API's.** While the run is live, the graph asks the tree again at each
//   whole minute of the daemon's time (`nextAsk`: the next whole minute after the `at` of the
//   tree, by the clock of the page), so that a duration, an idle time and a countdown move once a
//   minute and are always the figures of an answer. The Cockpit moves its figures by its own clock
//   between two loads (B17); the graph does not, so that its oracle and the API agree at every
//   time. A run that ended is asked again only on a mark.
// - **A load that fails** keeps what the load before gave, says what went wrong and the time of
//   the figures shown, and is tried again after `RETRY_MS`. A refused credential ends the stream,
//   and the shell closes the door.
// - **A change of the chosen projects** makes everything stale, and the stream follows the new
//   choice from the cursor of the load that follows.
// - **Opening a card** asks what is inside it, and nothing else.
//
// The run of the address is followed by one `follow`: a change of run stops it and follows the
// new run, so that no answer of the run before is shown.

import { type ComputedRef, computed, type Ref, ref, type ShallowRef, shallowRef, watch } from "vue";

import { Refused } from "../../api/client.ts";
import { sifts } from "../../api/empty.ts";
import type { AgentId, RunId } from "../../api/generated.ts";
import type { Shell } from "../../shell/context.ts";
import { all, join, type Mark } from "../../shell/live/marks.ts";
import { Pacer } from "../../shell/live/pacer.ts";
import { RETRY_MS } from "../../shell/live/store.ts";
import { nextMinute, timeOfDay, zoneOr } from "../../shell/words.ts";
import type { CardKind } from "./kinds.ts";
import { loadRun, loadRuns, marksRun, type RunLoaded, type RunsLoaded } from "./load.ts";

/** What the graph follows of its run. */
export interface Followed {
  /** The last load of the run, or `null` until the first came. */
  loaded: ShallowRef<RunLoaded | null>;
  /** What went wrong with the last load, where it failed. */
  problem: Ref<string | null>;
  /** The zone of the installation, in which the run's times are said. */
  zone: ComputedRef<string>;
  /** Opens a card, which loads what is inside it, or closes the open one with `null`. */
  open(card: AgentId | null): void;
  /** Stops following: no load and no timer is left. */
  stop(): void;
}

/** What the graph follows of the list of runs. */
export interface FollowedRuns {
  loaded: ShallowRef<RunsLoaded | null>;
  /** Whether the list that is shown holds the empty runs too, since the person asked for them. */
  emptyToo: Ref<boolean>;
  problem: Ref<string | null>;
  /** The zone of the installation, in which the times of the runs are said. */
  zone: ComputedRef<string>;
  /** Asks the next page of the ended runs, where the API says that more ended and the list does
   * not ask the most that it gives. */
  more(): void;
  /** Asks the empty runs too, which the list leaves out until then. */
  whole(): void;
  stop(): void;
}

/** When the tree of a live run is next asked: the first whole minute of the daemon's time after
 * the `at` of the load, in milliseconds by the clock of the page. */
export function nextAsk(loaded: Pick<RunLoaded, "at" | "taken">): number {
  const at = Date.parse(loaded.at);
  return loaded.taken + (nextMinute(at) - at);
}

/** A mark of the run alone. */
function runMark(run: RunId): Mark {
  return { all: false, lists: false, runs: new Set([run]) };
}

/** A mark of the lists alone: of a run it asks nothing but what an open card that changed needs. */
function listsMark(): Mark {
  return { all: false, lists: true, runs: new Set() };
}

/** What the page says of a load that failed, with the time of the figures that it keeps. */
export function failedWords(error: unknown, kept: string | null, zone: string): string {
  const shown = kept === null ? "" : ` It shows the figures of ${timeOfDay(Date.parse(kept), zone)}, and asks again.`;
  if (error instanceof Refused) return `The daemon refused a request of this tab: ${error.message.replace(/\.+$/, "")}.${shown}`;
  return `The daemon did not answer.${shown === "" ? " The tab asks again." : shown}`;
}

/** The parts of following that a run and the list of runs share: the pace, the retry, the stream
 * and the projects. `ask` makes one load and gives its cursor and the `at` of what it keeps. */
function following(shell: Shell, wanted: (mark: Mark) => boolean, ask: (mark: Mark) => Promise<{ cursor: string; at: string } | null>) {
  const problem = ref<string | null>(null);
  let cancelRetry: (() => void) | null = null;
  /** What the next retry asks. */
  let retry: Mark | null = null;
  let stopped = false;
  let kept: string | null = null;
  const pacer = new Pacer(shell.clock, async (mark) => {
    const chosen = shell.chosen.value;
    try {
      const done = await ask(mark);
      if (stopped || done === null) return;
      kept = done.at;
      problem.value = null;
      shell.live.start(done.cursor, chosen);
    } catch (error) {
      if (stopped) return;
      if (error instanceof Refused && error.ended) {
        shell.live.stop(true);
        return;
      }
      problem.value = failedWords(error, kept, zoneOr(shell.installation.value.zone));
      // A retry asks what every load that failed since the last retry asked, joined, so that no
      // mark is lost where a second load fails before the first is tried again.
      retry = retry === null ? mark : join(retry, mark);
      cancelRetry?.();
      cancelRetry = shell.clock.after(RETRY_MS, () => {
        cancelRetry = null;
        const again = retry;
        retry = null;
        if (again !== null) pacer.want(again);
      });
    }
  });
  const unsubscribe = shell.live.subscribe((mark) => {
    if (wanted(mark)) pacer.want(mark);
  });
  const unwatch = watch(
    () => shell.chosen.value,
    () => pacer.want(all()),
  );
  return {
    problem,
    zone: computed(() => zoneOr(shell.installation.value.zone)),
    pacer,
    stopped: () => stopped,
    stop() {
      stopped = true;
      unsubscribe();
      unwatch();
      pacer.stop();
      cancelRetry?.();
    },
  };
}

/** Follows a run through the shell, with the card `open` open. */
export function follow(shell: Shell, run: RunId, open: AgentId | null, kinds: readonly CardKind[]): Followed {
  const loaded = shallowRef<RunLoaded | null>(null);
  let opened = open;
  let cancelAsk: (() => void) | null = null;
  let controller = new AbortController();
  const base = following(
    shell,
    (mark) => marksRun(mark, run),
    async (mark) => {
      controller = new AbortController();
      const next = await loadRun(shell.api, run, opened, kinds, shell.chosen.value, loaded.value, mark, () => shell.clock.now(), controller.signal);
      if (base.stopped()) return null;
      loaded.value = next;
      cancelAsk?.();
      cancelAsk = null;
      // A live run is asked again at the next whole minute of the daemon's time; an ended one only
      // on a mark.
      if (next.tree.item.run.run.end == null) {
        cancelAsk = shell.clock.after(Math.max(0, nextAsk(next) - shell.clock.now()), () => {
          cancelAsk = null;
          base.pacer.want(runMark(run));
        });
      }
      return { cursor: next.cursor, at: next.at };
    },
  );
  base.pacer.want(all());
  return {
    loaded,
    problem: base.problem,
    zone: base.zone,
    open(card) {
      if (card === opened) return;
      opened = card;
      base.pacer.want(listsMark());
    },
    stop() {
      base.stop();
      cancelAsk?.();
      controller.abort();
    },
  };
}

/** Follows the list of runs through the shell: again on a mark of the lists. `shown` says whether the
 * person asked for the empty runs before. */
export function followRuns(shell: Shell, shown = false): FollowedRuns {
  const loaded = shallowRef<RunsLoaded | null>(null);
  /** The pages of ended runs shown. */
  let pages = 1;
  /** Whether the empty runs are shown too. */
  let whole = shown;
  const emptyToo = ref(false);
  let controller = new AbortController();
  const base = following(
    shell,
    (mark) => mark.all || mark.lists,
    async () => {
      controller = new AbortController();
      const { signal } = controller;
      const wanted = whole;
      // The installation is asked by each load, since the shell asks it once, when the door opens, and
      // a daemon of an earlier build may have taken the place of that one.
      const sifted = !wanted && sifts(await shell.api.get("installation.get", {}, signal));
      const next = await loadRuns(shell.api, shell.chosen.value, pages, signal, !sifted);
      if (base.stopped()) return null;
      loaded.value = next;
      emptyToo.value = wanted;
      return { cursor: next.live.cursor, at: next.live.at };
    },
  );
  base.pacer.want(all());
  return {
    loaded,
    emptyToo,
    problem: base.problem,
    zone: base.zone,
    more() {
      if (loaded.value?.more !== true) return;
      pages += 1;
      base.pacer.want(listsMark());
    },
    whole() {
      whole = true;
      base.pacer.want(listsMark());
    },
    stop() {
      base.stop();
      controller.abort();
    },
  };
}
