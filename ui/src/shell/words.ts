// The figures of the page as words, by the rules that the terminal cockpit writes them by (the
// module doc of `page::words` in `hive-tui`, B16), so that a figure reads alike on every surface:
//
// - money: dollars and whole cents, cut and not rounded, `$18.40`. A sum that holds requests of
//   unknown cost adds ` +n unpriced`, and an unknown cost is never written as nothing;
// - a span of time: `<1m` under a minute, `47m` under an hour, and `3h12m` from an hour on, with
//   no larger unit, so `30h05m`;
// - a share: a whole percent, cut, `46%`;
// - a countdown: the span from now to a time, or nothing where the time has passed;
// - a time since: the span from a time to now, or `<1m` where the time lies ahead.
//
// A span is cut to the minute, so a figure of time changes once a minute at most. The time of day
// and the day are written, and the start of a day is counted, in the zone of the installation,
// never in the zone of the browser, and the names of the days and the months are the page's own,
// as the terminal writes them, and not those of the browser's language. A zone that the browser
// does not know is read as UTC, as the terminal reads it (`page::zone` in `hive-tui`), so a figure
// never fails for its zone.
//
// The state of an agent on its card is written by the same rules as the terminal's: the outcome of
// its end, `WAITING` with the time since where its session waits for the person, the state of its
// session, `no session` where that session has ended and the agent has not, and `other` for a
// state of a later revision of the API alone.
//
// The state of a run, the words of a session's cache and the name of an account are written here
// too, so that every tab says them alike: the Cockpit's rows, and the cards of the graph of B18,
// for which they stand here before it is built.
//
// The cases of these rules are a table, `tests/shell/words.cases.json`, which the terminal and the
// command line can be held to as well.

import type { AccountRef, AccountView, AgentOutcome, CacheView, CostSum, Day, IdleFor, RunView, SessionState } from "../api/generated.ts";

/** A minute, in milliseconds. */
export const MINUTE_MS = 60_000;

/** A sum of money as the page writes it: `$18.40`, or `$0.51 +1 unpriced`. */
export function money(sum: CostSum): string {
  const micros = sum.money;
  const dollars = `$${Math.floor(micros / 1_000_000)}.${String(Math.floor((micros % 1_000_000) / 10_000)).padStart(2, "0")}`;
  return sum.unpriced === 0 ? dollars : `${dollars} +${sum.unpriced} unpriced`;
}

/** A span of time in milliseconds, cut to the minute: `<1m`, `47m`, `3h12m`. */
export function span(ms: number): string {
  const minutes = Math.floor(ms / MINUTE_MS);
  if (minutes < 1) return "<1m";
  if (minutes < 60) return `${minutes}m`;
  return `${Math.floor(minutes / 60)}h${String(minutes % 60).padStart(2, "0")}m`;
}

/** A share of a million as a whole percent, cut: `46%`. */
export function percent(share: number): string {
  return `${Math.floor(share / 10_000)}%`;
}

/** The span from `now` to `at`, both in milliseconds since 1970, or `null` where `at` has passed. */
export function countdown(now: number, at: number): string | null {
  return at < now ? null : span(at - now);
}

/** The span from `from` to `now`, or `<1m` where `from` lies after `now`. */
export function since(from: number, now: number): string {
  return now < from ? "<1m" : span(now - from);
}

/** The first whole minute after `at`, when a figure of time next changes. Every zone of today is a
 * whole number of minutes away from UTC, so a minute of UTC is a minute in every zone. */
export function nextMinute(at: number): number {
  return (Math.floor(at / MINUTE_MS) + 1) * MINUTE_MS;
}

/** The state of an agent that has not ended and whose current session has ended: it waits for its
 * next session, or for its end. The API names no such state of an agent, so every surface writes
 * it with these words, in the dim ink, as the terminal cockpit does (`NO_SESSION` of
 * `hive_tui::page::words`), and keeps `other` for a state of a later revision of the API. */
export const NO_SESSION = "no session";

/** The session that an agent is in now, as far as its state needs it. */
export interface CurrentSession {
  state: SessionState;
  idle_for?: IdleFor | null;
  /** Since when the session is in its state. */
  since: string;
}

/** The ink of the state of an agent beside its words: the alarm where it waits for the person,
 * the dim ink where nothing runs in it now, and the ink of the text else. */
export type StateInk = "text" | "alarm" | "dim";

/** The states of a session that the page knows and writes as their own words. */
const SESSION_STATES: ReadonlySet<string> = new Set(["starting", "running", "idle", "waiting", "compacting", "lost"]);

/** The words of the end of an agent. */
const AGENT_ENDS: Record<AgentOutcome, string> = { done: "done", stopped: "stopped", closed: "closed" };

/** Whether a session waits for the person: in a turn, or idle with its turn done for them. */
export function waitsForPerson(session: CurrentSession): boolean {
  return session.state === "waiting" || (session.state === "idle" && session.idle_for === "person");
}

/** The state of an agent at `now`, from the outcome of its end, or `null` where it has not ended,
 * and the session that it is in now, or `null` where it has none of its own: `done`, `running`
 * for a worker in the session of its parent, `WAITING 12m`, the state of its session,
 * `no session`, or `other`. */
export function agentState(end: AgentOutcome | null, session: CurrentSession | null, now: number): { words: string; ink: StateInk } {
  if (end !== null) return Object.hasOwn(AGENT_ENDS, end) ? { words: AGENT_ENDS[end], ink: "text" } : { words: "other", ink: "dim" };
  if (session === null) return { words: "running", ink: "text" };
  if (waitsForPerson(session)) return { words: `WAITING ${since(Date.parse(session.since), now)}`, ink: "alarm" };
  if (SESSION_STATES.has(session.state)) return { words: session.state, ink: "text" };
  return session.state === "ended" ? { words: NO_SESSION, ink: "dim" } : { words: "other", ink: "dim" };
}

const WEEKDAYS = ["Mon", "Tue", "Wed", "Thu", "Fri", "Sat", "Sun"] as const;
const MONTHS = ["Jan", "Feb", "Mar", "Apr", "May", "Jun", "Jul", "Aug", "Sep", "Oct", "Nov", "Dec"] as const;
const DAY_MS = 86_400_000;

/** The zone that a name names where the browser knows it, and UTC where it does not. */
export function zoneOr(name: string): string {
  try {
    new Intl.DateTimeFormat("en-GB", { timeZone: name });
    return name;
  } catch {
    return "UTC";
  }
}

/** The civil time of `at` in a zone, in numbers. */
function civil(at: number, zone: string): { year: number; month: number; day: number; hour: number; minute: number } {
  const format = new Intl.DateTimeFormat("en-GB", {
    timeZone: zoneOr(zone),
    year: "numeric",
    month: "numeric",
    day: "numeric",
    hour: "numeric",
    minute: "numeric",
    hourCycle: "h23",
  });
  const parts = Object.fromEntries(format.formatToParts(at).map((part) => [part.type, Number(part.value)]));
  return { year: parts.year!, month: parts.month!, day: parts.day!, hour: parts.hour! % 24, minute: parts.minute! };
}

function two(n: number): string {
  return String(n).padStart(2, "0");
}

/** The day of a time in the zone of the installation, as the API writes a day: `2030-01-04`. */
export function dayOf(at: number, zone: string): Day {
  const c = civil(at, zone);
  return `${String(c.year).padStart(4, "0")}-${two(c.month)}-${two(c.day)}`;
}

/** The start of `day` in the zone of the installation, in milliseconds since 1970: the first whole
 * minute whose day in that zone is `day`. The list of the runs that ended today is asked since
 * that time, written as the API writes a time. Every zone of today lies a whole number of minutes
 * from UTC and within fourteen hours of it, and no change of its clock sets its day back, so the
 * first minute of `day` lies within fifteen hours of midnight UTC of that day, and is found by
 * halving that span. Where a change of the clock skips midnight, the day starts at the change. */
export function dayStart(day: Day, zone: string): number {
  const [year, month, date] = day.split("-").map(Number) as [number, number, number];
  const midnight = Date.UTC(year, month - 1, date) / MINUTE_MS;
  // `before` is a minute of an earlier day, `from` a minute of `day` or of a later one.
  let before = midnight - 15 * 60;
  let from = midnight + 15 * 60;
  while (from - before > 1) {
    const middle = Math.floor((before + from) / 2);
    if (dayOf(middle * MINUTE_MS, zone) < day) before = middle;
    else from = middle;
  }
  return from * MINUTE_MS;
}

/** The time of day in the zone of the installation: `22:14`. */
export function timeOfDay(at: number, zone: string): string {
  const c = civil(at, zone);
  return `${two(c.hour)}:${two(c.minute)}`;
}

/** The day and the time of the head of the page, as the terminal writes them: `Fri 4 Jan  22:14`. */
export function head(at: number, zone: string): string {
  const c = civil(at, zone);
  // 1 January 1970 was a Thursday, the fourth day of a week that starts on Monday.
  const weekday = (((Math.floor(Date.UTC(c.year, c.month - 1, c.day) / DAY_MS) + 3) % 7) + 7) % 7;
  return `${WEEKDAYS[weekday]} ${c.day} ${MONTHS[c.month - 1]}  ${two(c.hour)}:${two(c.minute)}`;
}

/** Where a run stands, which a surface says in words and marks by its style: it runs, a session
 * of it needs the person, every session of a run started by hand ended and it waits for its close,
 * or it ended. */
export type RunTone = "running" | "needs" | "quiet" | "ended";

/** The words of the end of a run. An outcome of a later revision of the API is written as it is. */
const RUN_ENDS: Record<string, string> = {
  met: "met",
  given_up: "given up",
  failed: "failed",
  stopped: "stopped",
  closed: "closed",
  not_started: "not started",
};

/** The state of a run, with its times in `zone`: the outcome of its end, `needs you` or `needs
 * you (2)` where sessions of it need the person, or `running`. A run that Hive opened around a
 * session started by hand, whose view gives the last end of its sessions and the time of its close,
 * reads `quiet since 14:02, closes 15:02` while it waits for its close and needs nothing of the
 * person, and `closed 15:02` once it closed, as the terminal cockpit says it (B16). Without a
 * zone it says neither, and such a run reads `running` or `closed`. */
export function runState(view: RunView, zone?: string): { words: string; tone: RunTone } {
  const end = view.run.end ?? null;
  const since = view.quiet_since ?? null;
  const closes = view.closes_at ?? null;
  const quiet = zone !== undefined && since !== null && closes !== null;
  if (end !== null && end.outcome === "closed" && quiet) return { words: `closed ${timeOfDay(Date.parse(end.at), zone)}`, tone: "ended" };
  if (end !== null) return { words: RUN_ENDS[end.outcome] ?? end.outcome, tone: "ended" };
  if (view.needs_you === 0 && quiet) {
    return { words: `quiet since ${timeOfDay(Date.parse(since), zone)}, closes ${timeOfDay(Date.parse(closes), zone)}`, tone: "quiet" };
  }
  if (view.needs_you === 0) return { words: "running", tone: "running" };
  return { words: view.needs_you === 1 ? "needs you" : `needs you (${view.needs_you})`, tone: "needs" };
}

/** The words of a session's cache at `now`: the time left, after `before`, while it is warm, and
 * `cold` once it is not. */
export function cacheWords(cache: CacheView, now: number, before: string): string {
  const left = cache.warm ? countdown(now, Date.parse(cache.cold_at)) : null;
  return left === null ? "cold" : `${before}${left}`;
}

/** The name of an account: its name in the person's list, else the first eight characters of its
 * fingerprint, or its id in the list. */
export function accountName(accounts: readonly AccountView[], reference: AccountRef): string {
  const same = (a: AccountRef, b: AccountRef): boolean =>
    a.kind === "listed" ? b.kind === "listed" && a.account === b.account : b.kind === "fingerprint" && a.fingerprint === b.fingerprint;
  const listed = accounts.find((view) => same(view.reference, reference))?.account;
  if (listed != null) return listed.name;
  return reference.kind === "fingerprint" ? reference.fingerprint.slice(0, 8) : reference.account;
}
