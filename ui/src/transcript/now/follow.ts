// The session behind the conversation as the page follows it: whose it is, and what runs in it now
// (`./say.ts`), from the API, loaded again at the pace of the shell as the live stream of events marks
// the run stale.
//
// The tree of the run names the agent, its session and its end, and is known as soon as it is there. Which
// tools run is not in it: the calls and their ends are read from the log (`./calls.ts`), after what was read
// before. The log is a list from its start. So a session whose turn is done when the view opens is read from
// now on, since no call of it runs, and one that works is read from its start once. That may take a while,
// and until then the page knows whose conversation it is and not which tools run.
//
// Nor does it know that where nobody saw the calls of the agent, as in a session that was only imported, or
// where the log holds the ends of its calls alone, as telemetry writes them. The API says so of the time of its
// tools (`tools_unknown`), and a log without a call that runs then does not say that none does.
//
// The log is asked for the session alone, or for a worker for the run alone, and the page picks the calls of
// the agent itself: the daemon finds the events of a session or of a run by themselves, and for a list that is
// narrowed by an agent or a kind as well it reads the whole log.
//
// The live stream of the page is started here as a tab starts it, for every project: a conversation is of
// one session, whatever projects are chosen. A page that is hidden gives that stream back at once
// (`rests`), since a browser has few connections (`../read/sight.ts`). One that is shown loads again, and the
// stream starts after that load, so no event is missed.
//
// A worker goes by its own end: it may work on while the turn of its host is done. The title is that of the
// session (`./title.ts`), so the conversation of a worker has none.

import { type Ref, ref, type ShallowRef, shallowRef } from "vue";

import { Refused } from "../../api/client.ts";
import type { AgentView, Cursor, EventPage, RunId, RunTree, SessionView } from "../../api/generated.ts";
import { read, type Reading, shownNow, slept } from "../../shell/clock.ts";
import type { Shell } from "../../shell/context.ts";
import { all, join, type Mark, none } from "../../shell/live/marks.ts";
import { Pacer } from "../../shell/live/pacer.ts";
import { RETRY_MS } from "../../shell/live/store.ts";
import { nextMinute } from "../../shell/words.ts";
import type { Whose } from "../place.ts";
import { type Call, Calls } from "./calls.ts";
import { Title, type Titled } from "./title.ts";

/** The events of one page of the log. */
const EVENTS_MOST = 1_000;

/** What is known of the session. */
export interface Known {
  tree: RunTree;
  session: SessionView;
  /** The agent of the session. */
  agent: AgentView | null;
  /** The in-session worker whose conversation it is, or `null`. */
  worker: AgentView | null;
  /** The calls that run, or `null` where it is not known which do: until the log was read, and where nobody saw
   * the calls of the agent. */
  running: Call[] | null;
  /** The `at` of the tree, and the reading of the clock of the page when it came. */
  at: string;
  taken: number;
}

export interface Session {
  known: ShallowRef<Known | null>;
  /** The title of the session, or `null` where none is known. */
  title: ShallowRef<Titled | null>;
  /** The time that the page shows, in milliseconds since 1970, or `null` until the first load. */
  now: Ref<number | null>;
  /** Whether what is known is not what the daemon says now, as its last answer did not come. */
  behind: Ref<boolean>;
  /** The page was hidden: the live stream of the page is given back. */
  rests(): void;
  /** The page was shown again. */
  wakes(): void;
  stop(): void;
}

/** Whether a call may run: in a session until its turn is done or it ended, and in a worker of one until
 * either ended. */
function works(session: SessionView, worker: AgentView | null): boolean {
  if (session.session.end != null || session.state === "ended") return false;
  return worker === null ? session.state !== "idle" : worker.agent.end == null;
}

export function followSession(shell: Shell, whose: Whose): Session {
  const known = shallowRef<Known | null>(null);
  const now = ref<number | null>(null);
  const behind = ref(false);
  const title = new Title(shell);
  let calls = new Calls();
  const abort = new AbortController();
  let run: RunId | null = null;
  /** After which cursor the log is read on, or `null` for its start. `undefined` until the first load. */
  let after: Cursor | null | undefined;
  let cancelTick: (() => void) | null = null;
  let cancelRetry: (() => void) | null = null;
  let again: Mark = none();
  let since: Reading = read(shell.clock);

  async function load(): Promise<void> {
    const { signal } = abort;
    run ??= (await shell.api.get("sessions.get", { values: { session: whose.session } }, signal)).item.run;
    const tree = await shell.api.get("runs.tree", { values: { run } }, signal);
    const taken = shell.clock.now();
    since = read(shell.clock);
    const session = tree.item.sessions.find((view) => view.session.id === whose.session);
    if (session === undefined) throw new Error("the tree of the run does not hold the session");
    const named = (id: string): AgentView | null => tree.item.agents.find((view) => view.agent.id === id) ?? null;
    const worker = whose.agent === null ? null : named(whose.agent);
    const agent = named(session.session.agent);
    const unseen = (whose.agent === null ? agent : worker)?.time.tools_unknown === true;
    const knownWith = (running: Call[] | null): Known => ({ tree: tree.item, session, agent, worker, running: unseen && running?.length === 0 ? null : running, at: tree.at, taken });
    const idle = !works(session, worker);
    if (after === undefined) after = idle ? tree.cursor : null;
    // What ran in a turn before says nothing of one that began since: no log was read between the two.
    const before = known.value !== null && works(known.value.session, known.value.worker) ? known.value.running : null;
    known.value = knownWith(idle ? calls.running() : before);
    if (whose.agent === null) title.follows(session);
    tick();
    shell.live.start(tree.cursor, null);
    if (!idle) {
      // The calls of a worker stand under the session that its harness names, which may be one of its own.
      const query = { ...(whose.agent === null ? { session: whose.session } : { run }), limit: EVENTS_MOST };
      const caller = whose.agent ?? session.session.agent;
      for (;;) {
        const page: EventPage = await shell.api.get("events.list", { query: { ...query, ...(after === null ? {} : { after }) } }, signal);
        calls.take(page.items, caller);
        after = page.next ?? page.cursor;
        if (page.next == null) break;
      }
      known.value = knownWith(calls.running());
    }
    behind.value = false;
  }

  /** Moves the time shown, at each whole minute of the daemon's time. */
  function tick(): void {
    cancelTick?.();
    cancelTick = null;
    const last = known.value;
    if (last === null || abort.signal.aborted) return;
    const reading = read(shell.clock);
    if (slept(since, reading)) pacer.want(all());
    since = reading;
    const at = shownNow(last.at, last.taken, shell.clock);
    now.value = at;
    cancelTick = shell.clock.after(nextMinute(at) - at, tick);
  }

  const pacer = new Pacer(shell.clock, async (mark) => {
    try {
      await load();
    } catch (error) {
      if (abort.signal.aborted) return;
      if (error instanceof Refused && error.ended) {
        shell.live.stop(true);
        return;
      }
      // The log is another one than that of the cursor: it is read from its start.
      if (error instanceof Refused && error.problem?.error === "cursor_unknown") {
        after = null;
        calls = new Calls();
      }
      behind.value = true;
      // A session that the daemon does not hold is said by the conversation itself.
      if (error instanceof Refused && error.status === 404) return;
      again = join(again, mark);
      cancelRetry ??= shell.clock.after(RETRY_MS, () => {
        const asked = again;
        cancelRetry = null;
        again = none();
        pacer.want(asked);
      });
    }
  });

  const unsubscribe = shell.live.subscribe((mark) => {
    if (run === null || mark.all || mark.runs.has(run)) pacer.want(mark);
  });
  pacer.want(all());

  return {
    known,
    title: title.now,
    now,
    behind,
    rests() {
      if (shell.live.state.value !== "ended") shell.live.stop();
    },
    wakes() {
      pacer.want(all());
    },
    stop() {
      abort.abort();
      title.stop();
      unsubscribe();
      pacer.stop();
      cancelTick?.();
      cancelRetry?.();
    },
  };
}
