// What the live stream says to the tabs: which of what they loaded is stale. Only the server makes
// views, so the page never changes a view by an event: an event marks what it touches, and the
// tab loads that again (as the terminal cockpit does, B16).
//
// | Frame | Marks |
// |---|---|
// | an event that the build read, of a run | the lists, and the tree of that run |
// | an event that the build read, of no run | the lists |
// | an event kept unread, or of a state of a later revision | the lists |
// | a `left`: an event that left the narrowing | the lists |
// | a `reset`: the cursor was unknown, and events may be missing | everything |
// | a frame of a kind that the build does not know, with an `id`: the log changed (B16, D33) | the lists |
// | `retry`, `caught_up`, a comment, a frame of a kind unknown without an `id` | nothing |

import type { Frame } from "../../api/stream.ts";

/** What is stale. */
export interface Mark {
  /** Everything: every list and every tree. */
  all: boolean;
  /** Every list. */
  lists: boolean;
  /** The trees of these runs, by id. */
  runs: Set<string>;
  /** The inbox, which every list holds too. No frame marks it by itself: a tab asks for it alone while an
   * answer is on its way to its session, which changes with no event. */
  inbox?: boolean;
}

/** Nothing stale. */
export function none(): Mark {
  return { all: false, lists: false, runs: new Set() };
}

/** Everything stale, as after a reset or a change of the projects. */
export function all(): Mark {
  return { all: true, lists: true, runs: new Set() };
}

/** Whether a mark marks anything. */
export function any(mark: Mark): boolean {
  return mark.all || mark.lists || mark.runs.size > 0 || mark.inbox === true;
}

/** Adds what `frame` marks to `mark`. */
export function markOf(mark: Mark, frame: Frame): Mark {
  switch (frame.kind) {
    case "reset":
      return all();
    case "event": {
      const item = frame.data;
      const run = item.state === "read" ? (item.event.run ?? null) : null;
      if (run !== null) mark.runs.add(run);
      mark.lists = true;
      return mark;
    }
    case "other":
      if (frame.id !== null) mark.lists = true;
      return mark;
    default:
      return mark;
  }
}

/** Two marks as one. */
export function join(a: Mark, b: Mark): Mark {
  const inbox = a.inbox === true || b.inbox === true ? { inbox: true } : {};
  return { all: a.all || b.all, lists: a.lists || b.lists, runs: new Set([...a.runs, ...b.runs]), ...inbox };
}
