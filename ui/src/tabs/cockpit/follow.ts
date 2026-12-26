// How the Cockpit follows the installation: it loads what is stale at the pace of the shell, starts
// the live stream after the cursor of its load, and moves the time that the page shows.
//
// - **The time shown** is the daemon's time: the `at` of the load's first answer plus what the
//   clock of the page counted since that answer came (`../../shell/clock.ts`), as the terminal
//   cockpit has it (B16, D28). One time moves the head and every figure. A load shows the figures
//   of its answers, at their time and never at the whole minute below it, and a timer of the clock
//   moves the time at the next whole minute of the daemon's time (`nextMinute`), where the page is
//   made again from the same load (`shownAt`). The milliseconds that the rest of a load took, and
//   those by which a timer ran late, move no figure: a countdown to a whole minute never reads a
//   minute short of what the answers give. A load anchors the time anew, and the stream makes the
//   page load again when it connects after a break (`../../shell/live/store.ts`), so a sleep of the
//   system leaves no time behind.
// - **A sleep that broke no stream.** At each tick, and from the reading that a load anchored its
//   time at, the clock of the page is compared with the wall clock (`slept` of
//   `../../shell/clock.ts`). Where the wall clock ran ahead by more than `SLEEP_MS`, the system
//   slept while the stream lived on, and the lists are stale: their load anchors the time anew.
// - **Midnight.** When the time shown passes into another day of the zone of the installation, the
//   lists are stale: Spend and the runs of today are of the day before. The load after it asks
//   today anew from the server's time.
// - **A change of the chosen projects** makes everything stale, and the stream follows the new
//   choice from the cursor of the load that follows. The head names the choice of the load that
//   the panels show (`pageNow`), so that it never names a choice whose load is in flight or failed.
// - **An inbox that was not read** leaves the rest of its load standing: the page says so, and the
//   lists are asked again after `RETRY_MS`.
// - **An answer on its way.** How far an answer came on its way to its session changes with no event. So while the
//   inbox holds an answered item whose word may still change, the page reads the inbox alone again, in the rhythm of
//   the contract (`readsAgainIn` of `./model/went.ts`): every two seconds for the first half minute after the answer,
//   then every ten. One timer serves every item, set anew as each read of the inbox ends. Such a read moves no time and
//   asks no list, tree or cost. Where it brings no answer the rows stand, and the lists are asked after `RETRY_MS`:
//   they say whether the daemon is away or the inbox alone does not answer. A hidden page reads nothing so, and reads
//   once as it is shown again.
// - **A load that fails** keeps the page of the load before, says what went wrong, and is tried
//   again after `RETRY_MS`. A refused credential ends the stream, and the shell closes the door.

import { type Ref, ref, type ShallowRef, shallowRef, watch } from "vue";

import { Refused } from "../../api/client.ts";
import type { RunId } from "../../api/generated.ts";
import { read, type Reading, shownNow, slept } from "../../shell/clock.ts";
import type { Shell } from "../../shell/context.ts";
import { all, join, type Mark, none } from "../../shell/live/marks.ts";
import { Pacer } from "../../shell/live/pacer.ts";
import { RETRY_MS } from "../../shell/live/store.ts";
import { words } from "../../shell/filter/filter.ts";
import { dayOf, MINUTE_MS, nextMinute, zoneOr } from "../../shell/words.ts";
import { type Asking, load, type Loaded, readInbox } from "./load.ts";
import { pageOf } from "./model/page.ts";
import type { CockpitPage } from "./model/rows.ts";
import { readsAgainIn } from "./model/went.ts";

/** What the Cockpit follows. */
export interface Followed {
  /** The last load, or `null` until the first came. */
  loaded: ShallowRef<Loaded | null>;
  /** The time that the page shows, in milliseconds since 1970, or `null` until the first load. */
  now: Ref<number | null>;
  /** What went wrong with the last load, where it failed. */
  problem: Ref<string | null>;
  /** Opens the tree of an ended run. */
  open(run: RunId): void;
  /** Stops following: no load and no timer is left. */
  stop(): void;
}

/** The daemon's time for a load: its `at`, moved on by what the clock counted since its answer
 * came. */
export function daemonAt(loaded: Loaded, shell: Pick<Shell, "clock">): number {
  return shownNow(loaded.at, loaded.taken, shell.clock);
}

/** The time shown for a load, in milliseconds since 1970: the time of its answers, or the last
 * whole minute of the daemon's time where that is later. So a load shows the figures of its
 * answers, and a tick the whole minute that it fell at. */
export function shownAt(loaded: Loaded, shell: Pick<Shell, "clock">): number {
  return Math.max(Date.parse(loaded.at), Math.floor(daemonAt(loaded, shell) / MINUTE_MS) * MINUTE_MS);
}

/** The page of the last load at the time shown, or `null` until both came. Its head names the
 * projects of that load. */
export function pageNow(followed: Pick<Followed, "loaded" | "now">, shell: Pick<Shell, "installation" | "projects">): CockpitPage | null {
  const loaded = followed.loaded.value;
  const now = followed.now.value;
  if (loaded === null || now === null) return null;
  return pageOf(loaded, { now, zone: zoneOr(shell.installation.value.zone), projects: words(loaded.chosen, shell.projects.value) });
}

/** The lists, stale. */
function lists(): Mark {
  return { all: false, lists: true, runs: new Set() };
}

/** Follows the installation for the Cockpit. */
export function follow(shell: Shell): Followed {
  const loaded = shallowRef<Loaded | null>(null);
  const now = ref<number | null>(null);
  const problem = ref<string | null>(null);
  const opened = new Set<RunId>();
  let cancelTick: (() => void) | null = null;
  let cancelRetry: (() => void) | null = null;
  let cancelAnswers: (() => void) | null = null;
  /** Whether a load is under way that reads the inbox. */
  let reading = false;
  /** What the loads that failed marked, which is asked again at the end of the pause. */
  let again: Mark = none();
  let stopped = false;
  /** Both clocks as the last tick read them, or as the last load anchored its time: the start of
   * the span in which the next tick tells a sleep of the system. */
  let since: Reading = read(shell.clock);

  const zone = (): string => zoneOr(shell.installation.value.zone);

  /** Moves the time shown, and sets the timer of the next whole minute. Where the system slept
   * since the tick before, or it is another day, the lists are stale. */
  function tick(): void {
    cancelTick?.();
    cancelTick = null;
    const last = loaded.value;
    if (last === null || stopped) return;
    const reading = read(shell.clock);
    const asleep = slept(since, reading);
    since = reading;
    const daemon = daemonAt(last, shell);
    now.value = shownAt(last, shell);
    if (asleep || dayOf(daemon, zone()) !== last.today) pacer.want(lists());
    cancelTick = shell.clock.after(nextMinute(daemon) - daemon, tick);
  }

  /** In how many milliseconds the inbox is read again by itself, or `null` where no answer of it is on its way, or
   * the page is hidden. */
  function answersIn(): number | null {
    const last = loaded.value;
    if (last === null || last.inbox.read !== "whole" || stopped || shell.live.isHidden.value) return null;
    return readsAgainIn(last.inbox.page, daemonAt(last, shell));
  }

  /** Sets the one timer of that read anew. */
  function awaitAnswers(): void {
    cancelAnswers?.();
    const wait = answersIn();
    cancelAnswers = wait === null ? null : shell.clock.after(wait, readAnswers);
  }

  /** Reads the inbox alone, unless a load that is under way brings it: its end sets the timer anew. */
  function readAnswers(): void {
    cancelAnswers = null;
    if (!reading) pacer.want({ ...none(), inbox: true });
  }

  /** Reads the inbox alone, over the load that stands. */
  async function answers(asking: Asking, before: Loaded): Promise<void> {
    const next = await readInbox(shell.api, asking, before);
    if (stopped) return;
    if (next === null) return retry(lists());
    if (next !== before) loaded.value = next;
    awaitAnswers();
  }

  const pacer = new Pacer(shell.clock, async (mark) => {
    const chosen = shell.chosen.value;
    // Both clocks as the first answer of the load came, which anchors the time of the load.
    const anchor: { at: Reading | null } = { at: null };
    const asking: Asking = { chosen, zone: zone(), inbox: shell.installation.value.serves.includes("inbox"), opened };
    const before = loaded.value;
    const whole = before === null || mark.all || mark.lists;
    reading = whole || mark.inbox === true;
    try {
      if (!whole && mark.runs.size === 0) return await answers(asking, before);
      const next = await load(shell.api, asking, mark, before, () => (anchor.at = read(shell.clock)).page);
      if (stopped) return;
      loaded.value = next;
      if (anchor.at !== null) since = anchor.at;
      problem.value = null;
      if (next.inbox.read === "failed") retry(lists());
      tick();
      shell.live.start(next.cursor, chosen);
      if (whole) awaitAnswers();
      else if (mark.inbox === true) await answers(asking, next);
    } catch (error) {
      if (stopped) return;
      if (error instanceof Refused && error.ended) {
        shell.live.stop(true);
        return;
      }
      problem.value =
        error instanceof Refused
          ? `The daemon refused a request of this tab: ${error.message}`
          : "The daemon did not answer. The tab shows what it loaded last, and asks again.";
      retry(mark);
    } finally {
      reading = false;
    }
  });

  /** Asks `mark` again after a pause. Where a pause runs, `mark` is asked at its end with what waits
   * for it already, so no load that failed is forgotten for one that failed after it. */
  function retry(mark: Mark): void {
    again = join(again, mark);
    cancelRetry ??= shell.clock.after(RETRY_MS, () => {
      const asked = again;
      cancelRetry = null;
      again = none();
      pacer.want(asked);
    });
  }

  const unsubscribe = shell.live.subscribe((mark) => pacer.want(mark));
  const unwatch = watch(
    () => shell.chosen.value,
    () => pacer.want(all()),
  );
  const unwatchHidden = watch(
    shell.live.isHidden,
    () => {
      if (answersIn() === null) awaitAnswers();
      else readAnswers();
    },
    { flush: "sync" },
  );
  pacer.want(all());

  return {
    loaded,
    now,
    problem,
    open(run) {
      opened.add(run);
      pacer.want({ all: false, lists: false, runs: new Set([run]) });
    },
    stop() {
      stopped = true;
      unsubscribe();
      unwatch();
      unwatchHidden();
      pacer.stop();
      cancelTick?.();
      cancelRetry?.();
      cancelAnswers?.();
    },
  };
}
