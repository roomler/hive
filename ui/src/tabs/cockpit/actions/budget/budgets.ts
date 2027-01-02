// The budgets of the page: the caps that stand, as the daemon lists them (`caps.list`), and the command of the person
// that sets one, changes it or takes it away (`budgets.set`).
//
// The caps are read as the page shows them, and again as the live stream marks something stale, ten seconds apart at the
// least, since each request of a session changes what was spent. They are read at once as the person opens the form and
// after each command of theirs, and while the form is open every second at the most. A day ends with no event, and so does
// what is held for work: so they are read at that time as well.
// The figures of a day that is over are never shown as those of the day that runs.
//
// A change of the file of rules is no event, and it changes what each budget does. So the list is read each minute as well while
// the page is shown. With projects chosen the live stream gives the events of those projects alone, and the list holds every
// cap. So it is then read every ten seconds while the form is open.
//
// On a hidden page nothing is read that no event asks for. It is read at once as the page is shown again.
//
// What the person has open stands. Where another command changed that budget meanwhile, the form says so and takes no press
// until they read what stands now. A command that came in the moment before the press is found in the log after it, and the
// page says what it had set. What the page says of its own command is a word on that moment: it goes as soon as a newer list
// shows another budget there or another level of the router, and with the next visit of the page.
//
// The page sends a cap once for each press. Where nobody knows whether the daemon took it, the page says that, until the list
// shows it. Of two commands for one place the last one holds, so a second one does no harm.
//
// A daemon that does not list the caps yet, `501 not_built`, is said to be one and asked no more.

import { type ShallowRef, shallowRef, watch } from "vue";

import { type Api, Refused, Unreached } from "../../../../api/client.ts";
import type { AccountRef, AccountView, BudgetAccepted, BudgetOf, CapPage, CostSum, Event } from "../../../../api/generated.ts";
import type { Press } from "../../../../api/press.ts";
import { shownNow } from "../../../../shell/clock.ts";
import type { Shell } from "../../../../shell/context.ts";
import { dayOf, dayStart, MINUTE_MS, timeOfDay, zoneOr } from "../../../../shell/words.ts";
import { SEND_MS } from "../commands.ts";
import { Follow, type Given, inTime } from "../follow.ts";
import { standOf } from "../words.ts";
import { amount, commanded, doesAt, ends, exact, figuresAt, GOES_ON, type Kind, nameOf, type Names, perOf, type Place, placeOf, without, ZERO } from "./says.ts";

/** How long after one look at the caps an event asks for the next one, in milliseconds. */
export const GAP_MS = 10_000;
/** The same while the form is open. */
export const OPEN_GAP_MS = 1_000;
/** The runs that the form offers. */
const RUNS_MOST = 100;
/** How many names of runs are asked for at the same time. */
const NAMES_AT_ONCE = 4;
/** The events of a page, and the pages that are read for the commands on a budget. */
const EVENTS_MOST = 1000;
const PAGES_MOST = 5;

export const NOT_YET = "This daemon does not list the budgets yet, so the page sets none. The command hive steer budget does.";
export const CHANGED = "This budget changed since you opened it. Read it as it stands now.";
export const MAY_STAND = "Nobody knows whether the daemon took the command, so the list may not show it yet. It does no harm to send the command again: of two for one place the last one holds.";
/** The list shows it, where the daemon gave no answer. Somebody else may have asked for the same. */
export const SHOWN = "The daemon gave no answer, and the list shows now what the command asked for.";
export const NOT_LOOKED = "The page could not read whether another command changed this budget right before.";

/** How far the caps were read. */
export type Read =
  | { at: "reading" }
  | { at: "not_yet" }
  /** They were not read, as `why` says, and are asked for again. */
  | { at: "failed"; why: string }
  /** `late`: why the last look failed and of when what stands here is, where that is so. */
  | { at: "read"; page: CapPage; late: string | null };

/** What the person has open. */
export interface Draft {
  kind: Kind;
  /** The place by its id, or `null` where none is chosen yet. */
  id: string | null;
  /** The amount as they wrote it. */
  text: string;
  /** Whether the budget is taken away. */
  takes: boolean;
  /** Whether it was opened for one place, which is then not chosen in the form. */
  fixed: boolean;
  /** The event that had set the budget of the place as the person was shown it, or `null` where none stood. */
  seen: string | null;
  /** The time of the answer by which they were shown it. */
  at: string;
}

/** A command of which nobody knows whether the daemon took it. */
interface Unsure {
  place: Place;
  cap: number | null;
  /** The event that had set the budget before, as the person was shown it. */
  seen: string | null;
  /** The reading of the clock as it was sent. */
  sent: number;
  /** Says that the list shows what it asked for, which the event `own` set. */
  shows: (own: string | null) => void;
}

/** What became of the last command, a sentence for each line. */
export type Became = { at: "sending" | "taken" | "wrong"; words: string[] } | null;

/** What the page says of a command that the daemon took: a word on that moment, which goes as the list shows something else. */
interface Taken {
  place: Place;
  cap: number | null;
  /** Its own event, or `null` where the answer named none. */
  own: string | null;
  /** The event that had set the budget before, as the person was shown it. */
  seen: string | null;
  /** The level of the router of which the words speak. */
  level: CapPage["level"];
  /** The reading of the clock as the answer came. */
  since: number;
  /** Whether the list showed what it asked for. */
  isShown: boolean;
}

/** What else holds the work, as the answer to the command says it. */
function beside({ binds, unweighed }: Partial<BudgetAccepted>, names: Names): string[] {
  const words = (binds ?? []).map((one) => {
    const cap = one.unit === "money" ? exact(one.cap) : "A cap in a unit that this page does not know";
    const per = one.per === "run" ? "over the whole life of the run" : one.per === "day" ? "on each day" : "over a time that this page does not know";
    const where = one.stands.kind === "command" ? "set by a command" : "file" in one.stands ? `in the file ${one.stands.file}` : "set in a way that this page does not know";
    return `${cap} ${per} for the ${nameOf(placeOf(one), names)}, ${where}.`;
  });
  if (words.length > 0) words.unshift("These caps hold all of this work too, and this command changed none of them:");
  if (binds === undefined || unweighed === undefined) words.push("The answer does not say which other caps hold the same work.");
  else if (unweighed.length > 0) words.push("One more may hold it, since Hive could not ask everything.");
  return words;
}

/** `place` as the command names it. */
function namedAs({ kind, id }: Place): BudgetOf {
  if (kind === "run") return { kind, run: id };
  return kind === "project" ? { kind, project: id } : { kind, account: id };
}

/** Whether `event` set the budget of `place`. The event of a run names it as its run. */
function isAt({ data, run }: Event, { kind, id }: Place): boolean {
  const budget = data.budget as { kind: string; project?: string; account?: AccountRef };
  if (budget.kind !== kind) return false;
  if (kind === "run") return run === id;
  return kind === "project" ? budget.project === id : budget.account?.kind === "listed" && budget.account.account === id;
}

/** The budgets of the page. */
export class Budgets {
  readonly now: ShallowRef<Read> = shallowRef({ at: "reading" });
  readonly open: ShallowRef<Draft | null> = shallowRef(null);
  readonly became: ShallowRef<Became> = shallowRef(null);
  readonly names: ShallowRef<Names>;
  /** The runs that the form offers, by their ids, the newest first. */
  readonly runs: ShallowRef<readonly string[]> = shallowRef([]);
  /** What the place of the form spent where the list does not say it, or `null` where nobody knows it. */
  readonly spent: ShallowRef<{ id: string; sum: CostSum | null } | null> = shallowRef(null);
  readonly #given: Given;
  readonly #zone: () => string;
  /** Whether the live stream gives the events of some projects alone. */
  readonly #isNarrowed: () => boolean;
  readonly #follow: Follow;
  /** The reading of the clock as the last answer came. */
  #taken = 0;
  /** The reading of the clock as the spend of the place of the form was asked for last. */
  #spending = -Infinity;
  #wake: (() => void) | null = null;
  #unsure: Unsure | null = null;
  #stood: Taken | null = null;
  /** The ids whose names were asked for and answered, with a name or without. */
  readonly #asked = new Set<string>();
  #naming = false;
  #isShown = false;
  #unwatch: (() => void) | null = null;

  constructor(given: Given, projects: () => Names["projects"], zone: () => string, isNarrowed: () => boolean = () => false) {
    this.#given = given;
    this.#isNarrowed = isNarrowed;
    this.#zone = () => zoneOr(zone());
    this.names = shallowRef({
      get projects() {
        return projects();
      },
      accounts: [],
      runs: new Map(),
    });
    this.#follow = new Follow(given, () => this.#look(), GAP_MS);
  }

  /** The page shows the panel. */
  begins(): void {
    this.#isShown = true;
    // What became of a command is a word on the visit before, but where one is on its way or nobody knows of it yet.
    if (this.became.value?.at !== "sending" && this.#unsure === null) {
      this.became.value = null;
      this.#stood = null;
    }
    this.#follow.renews();
    this.#follow.begins();
    this.#unwatch ??= watch(
      () => this.#isHidden(),
      (isHidden) => (isHidden ? undefined : this.#follow.asksNow()),
      { flush: "sync" },
    );
  }

  /** The person left the page. */
  ends(): void {
    this.close();
    this.#isShown = false;
    this.#follow.ends();
    this.#unwatch?.();
    this.#unwatch = null;
    this.#wake?.();
    this.#wake = null;
  }

  #isHidden(): boolean {
    return this.#given.live.isHidden?.value === true;
  }

  /** The person sets a new budget, or changes or takes away the one of `place`. */
  opens(place: Place | null, text = "", takes = false): void {
    if (this.now.value.at !== "read" || this.became.value?.at === "sending") return;
    this.became.value = null;
    this.#unsure = null;
    this.#stood = null;
    this.open.value = { kind: place?.kind ?? "project", id: place?.id ?? null, text, takes, fixed: place !== null, seen: this.#stands(place), at: this.now.value.page.at };
    this.#follow.keeps(OPEN_GAP_MS);
    this.#follow.asksNow();
    void this.#spends(place);
    void this.#offers();
  }

  /** What the person wrote or chose. Another place is another budget, which they read as it stands now. */
  writes(change: Partial<Pick<Draft, "kind" | "id" | "text">>): void {
    const draft = this.open.value;
    if (draft === null) return;
    const next = { ...draft, ...change, ...(change.kind === undefined ? {} : { id: null }) };
    const isOther = next.id !== draft.id || next.kind !== draft.kind;
    const place = next.id === null ? null : { kind: next.kind, id: next.id };
    this.open.value = isOther ? { ...next, ...this.#shown(place) } : next;
    if (isOther) void this.#spends(place);
  }

  /** The person reads the open budget as it stands now. */
  anew(): void {
    const draft = this.open.value;
    if (draft !== null && draft.id !== null) this.open.value = { ...draft, ...this.#shown({ kind: draft.kind, id: draft.id }) };
  }

  close(): void {
    this.open.value = null;
    this.#follow.keeps(GAP_MS);
  }

  /** Why the form takes no press now, or `null`. */
  waits(): string | null {
    const draft = this.open.value;
    if (draft === null) return null;
    if (draft.id === null) return `Choose the ${draft.kind} whose budget it is.`;
    if (this.#stands({ kind: draft.kind, id: draft.id }) !== draft.seen) return CHANGED;
    if (draft.takes) return null;
    const read = amount(draft.text);
    return "why" in read ? read.why : null;
  }

  /** The person sends what is open. The press sends in the turn of its handler alone. */
  async send(press: Press): Promise<void> {
    const draft = this.open.value;
    if (draft === null || draft.id === null || this.waits() !== null || this.became.value?.at === "sending") return;
    const read = draft.takes ? { cap: null } : amount(draft.text);
    if ("why" in read) return;
    const { api, clock } = this.#given;
    const place = { kind: draft.kind, id: draft.id };
    this.#stood = null;
    const mine: { said: Became } = { said: { at: "sending", words: [`The command on the budget of the ${nameOf(place, this.names.value)} is on its way.`] } };
    this.became.value = mine.said;
    const sent = clock.now();
    const isMine = (): boolean => this.became.value === mine.said;
    const says = (at: "taken" | "wrong", words: string[]): void => {
      if (isMine()) this.became.value = mine.said = { at, words };
    };
    /** The daemon took it, and `own` is its event. */
    const taken = async (own: string | null, isShown: boolean, words: string[]): Promise<void> => {
      if (!isMine()) return;
      says("taken", words);
      this.#stood = { place, cap: read.cap, own, seen: draft.seen, level: this.#level(), since: clock.now(), isShown };
      const before = await this.#before(draft, place, own);
      if (before !== null) says("taken", [words[0]!, before, ...words.slice(1)]);
    };
    /** Nobody knows whether the daemon took it, until the list shows it. */
    const unsure = (why: string): void => {
      if (!isMine()) return;
      says("wrong", [`${why} ${MAY_STAND}`]);
      this.#unsure = { place, cap: read.cap, seen: draft.seen, sent, shows: (own) => void taken(own, true, [SHOWN, ...this.#took(place, read.cap)]) };
    };
    this.close();
    const late = clock.after(SEND_MS, () => {
      press.giveUp();
      unsure("The daemon did not answer.");
      this.#follow.asksNow();
    });
    try {
      const answer = (await api.command(press, "budgets.set", {}, { place: namedAs(place), cap: read.cap, unit: "money" })) as Partial<BudgetAccepted>;
      late();
      this.#follow.asksNow();
      // An answer that came late is the answer, and the list is not waited for any more.
      if (isMine()) this.#unsure = null;
      await taken(answer.event ?? null, false, [...this.#took(place, read.cap), ...beside(answer, this.names.value)]);
    } catch (error) {
      late();
      const { at, why } = standOf(error);
      if (at === "refused") {
        if (isMine()) this.#unsure = null;
        says("wrong", [`${draft.takes ? "Nothing was taken away." : "No budget was set."} ${why}`]);
      } else unsure(why);
      this.#follow.asksNow();
    }
  }

  /** What is said once the daemon took the command: the cap first, then what a budget does at the level of the router. */
  #took(place: Place, cap: number | null): string[] {
    const the = nameOf(place, this.names.value);
    if (cap === null) return [`The budget of the ${the} is taken away.`];
    const now = this.now.value;
    return [`${exact(cap)} ${perOf(place.kind)} is the cap of the ${the} now.`, ...(cap === 0 ? [ZERO] : []), ...(now.at === "read" ? doesAt(now.page, place.kind) : []), GOES_ON];
  }

  /** The level of the router, as the list says it. */
  #level(): CapPage["level"] {
    const now = this.now.value;
    return now.at === "read" ? now.page.level : null;
  }

  /** What another command had set at `place` between the answer that the person read and their own command, whose event is
   * `own`, in words, or `null` where none did. */
  async #before(draft: Draft, place: Place, own: string | null): Promise<string | null> {
    const { api, clock } = this.#given;
    let last: Event | null = null;
    try {
      let after: string | undefined;
      for (let read = 0; read < PAGES_MOST; read += 1) {
        const page = await inTime(clock, api.get("events.list", { query: { kind: ["budget.set"], limit: EVENTS_MOST, ...(after === undefined ? {} : { after }) } }));
        for (const item of page.items) {
          if (item.state !== "read" || !isAt(item.event, place)) continue;
          if (item.event.id === own) return last === null ? null : this.#replaced(last);
          if (item.event.id !== draft.seen && Date.parse(item.event.at) >= Date.parse(draft.at)) last = item.event;
        }
        if (page.next == null) break;
        after = page.next;
      }
    } catch {
      return NOT_LOOKED;
    }
    // The own event is not among those that were read, so nobody can say which came before it.
    return NOT_LOOKED;
  }

  #replaced({ data }: Event): string {
    const cap = data.cap as number | null;
    return `Another command came right before this one and ${cap === null ? "had taken the budget away" : `had set the cap to ${exact(cap)}`}. This one has taken its place.`;
  }

  /** The event of the command that stands at `place`, as the page knows it now. */
  #stands(place: Place | null): string | null {
    const now = this.now.value;
    return place === null || now.at !== "read" ? null : (commanded(now.page, place)?.set?.event ?? null);
  }

  /** What the draft holds of the budget that stands at `place`, as the person is shown it now. */
  #shown(place: Place | null): Pick<Draft, "seen" | "at"> {
    const now = this.now.value;
    return { seen: this.#stands(place), at: now.at === "read" ? now.page.at : "" };
  }

  /** The time of the daemon, in milliseconds since 1970, by the answer `page`. */
  #time(page: CapPage): number {
    return shownNow(page.at, this.#taken, this.#given.clock);
  }

  /** Reads what the place of the form spent today where the list does not say it. The API has no sum of a run with those below
   * it. What was read before stands meanwhile where `again` says so. */
  async #spends(place: Place | null, again = false): Promise<void> {
    const now = this.now.value;
    if (!again) this.spent.value = null;
    const asked = (this.#spending = this.#given.clock.now());
    if (place === null || place.kind === "run" || now.at !== "read" || figuresAt(now.page, place) !== null) return;
    const { api, clock } = this.#given;
    const day = dayOf(this.#time(now.page), this.#zone());
    const { kind, id } = place;
    const sum = await inTime(clock, api.get("cost.get", { query: { from: day, to: day, ...(kind === "project" ? { project: [id] } : { by: ["account"] }) } })).then(
      ({ rows, total }) => {
        if (kind === "project") return total.cost;
        const own = rows.find(({ key: [key] }) => key?.by === "account" && key.account?.kind === "listed" && key.account.account === id);
        return own?.amounts.cost ?? { money: 0, unpriced: 0 };
      },
      () => null,
    );
    const open = this.open.value;
    if (open?.kind === kind && open.id === id && this.#spending === asked) this.spent.value = { id, sum };
  }

  /** The place of the form, or `null`. */
  #chosen(): Place | null {
    const open = this.open.value;
    return open === null || open.id === null ? null : { kind: open.kind, id: open.id };
  }

  /** Reads the places that the form offers beside the projects, which the shell holds. One that does not read offers none. */
  async #offers(): Promise<void> {
    const { api, clock } = this.#given;
    const [accounts, runs] = await Promise.all([
      inTime(clock, api.get("accounts.list")).catch(() => null),
      inTime(clock, api.get("runs.list", { query: { ended: false, empty: false, limit: RUNS_MOST } })).catch(() => null),
    ]);
    if (accounts !== null) this.#knows(accounts.items, new Map());
    if (runs === null) return;
    this.#knows(null, new Map(runs.items.map(({ run, project_path }) => [run.id, `${run.name} of ${project_path}`])));
    this.runs.value = runs.items.map(({ run }) => run.id);
  }

  #knows(accounts: readonly AccountView[] | null, runs: ReadonlyMap<string, string>): void {
    const before = this.names.value;
    this.names.value = {
      get projects() {
        return before.projects;
      },
      accounts: accounts ?? before.accounts,
      runs: new Map([...before.runs, ...runs]),
    };
  }

  /** Reads the names that the list needs and the page does not know yet, a few at a time. The list stands meanwhile, with the id
   * of each place whose name did not come yet or that has none. */
  async #names(page: CapPage): Promise<void> {
    if (this.#naming) return;
    this.#naming = true;
    const { api, clock } = this.#given;
    const places = page.items.map(placeOf);
    const { accounts, runs } = this.names.value;
    const isNew = (id: string): boolean => !this.#asked.has(id);
    const ids = [...new Set([...places.flatMap((one) => (one?.kind === "run" ? [one.id] : [])), ...page.items.flatMap((one) => one.counts_as ?? [])])].filter((id) => isNew(id) && !runs.has(id));
    const unknown = places.flatMap((one) => (one?.kind === "account" && isNew(one.id) && !accounts.some(({ account }) => account?.id === one.id) ? [one.id] : []));
    const lists = async (): Promise<void> => {
      this.#knows((await inTime(clock, api.get("accounts.list"))).items, new Map());
      for (const id of unknown) this.#asked.add(id);
    };
    const names = async (): Promise<void> => {
      for (let id = ids.shift(); id !== undefined; id = ids.shift()) {
        try {
          const { run, project_path } = (await inTime(clock, api.get("runs.get", { values: { run: id } }))).item;
          this.#asked.add(id);
          // The daemon answers a run that was taken into another one with that one.
          if (run.id === id) this.#knows(null, new Map([[id, `${run.name} of ${project_path}`]]));
        } catch (error) {
          // One that the daemon does not know has no name. Any other fault is asked about again with the next look.
          if (error instanceof Refused && error.status === 404) this.#asked.add(id);
          // A daemon that is away answers for none of the others either.
          if (error instanceof Unreached) ids.length = 0;
        }
      }
    };
    await Promise.allSettled([...(unknown.length > 0 ? [lists()] : []), ...Array.from({ length: NAMES_AT_ONCE }, names)]);
    this.#naming = false;
  }

  /** Looks again at the next time at which something of `page` ends with no event, as the day does, and from time
   * to time, since not everything that changes the list is an event. */
  #wakes(page: CapPage): void {
    this.#wake?.();
    if (!this.#isShown) return;
    const { clock } = this.#given;
    const time = this.#time(page);
    const today = dayStart(dayOf(time, this.#zone()), this.#zone());
    const next = Math.min(dayStart(dayOf(today + 36 * 60 * MINUTE_MS, this.#zone()), this.#zone()), ...ends(page).filter((end) => end > time));
    const pause = this.#isNarrowed() && this.open.value !== null ? GAP_MS : MINUTE_MS;
    this.#wake = clock.after(Math.min(next - time, pause), () => {
      const now = this.now.value;
      if (now.at !== "read") return;
      const isOver = this.#time(now.page) >= next;
      if (isOver) this.now.value = { ...now, page: without(now.page, next) };
      if (isOver) this.spent.value = null;
      if (!this.#isHidden() && isOver) void this.#spends(this.#chosen());
      if (!this.#isHidden()) this.#follow.asksNow();
      this.#wakes(now.page);
    });
  }

  /** A look that began at `began` read `page`: where it shows a command of which nobody knew whether the daemon took it, that
   * is said. */
  #settles(page: CapPage, began: number): void {
    const unsure = this.#unsure;
    if (unsure === null || began < unsure.sent) return;
    const { place, cap, seen, shows } = unsure;
    const event = commanded(page, place)?.set?.event ?? null;
    const isThere = cap === null ? event === null && seen !== null : event !== null && event !== seen && commanded(page, place)!.cap === cap;
    if (!isThere) return;
    this.#unsure = null;
    shows(event);
  }

  /** A look that began at `began` read `page`: where it shows another state than the one of which the words on the last command
   * speak, they go. A list that came right after the answer may still be the one of before the command. */
  #passes(page: CapPage, began: number): void {
    const taken = this.#stood;
    if (taken === null || began < taken.since) return;
    const event = commanded(page, taken.place)?.set?.event ?? null;
    const isThere = taken.cap === null ? event === null : event !== null && (event === taken.own || taken.own === null);
    const isLate = !taken.isShown && event === taken.seen && began < taken.since + OPEN_GAP_MS;
    // A cap that the list leaves out may stand.
    const isLeftOut = event === null && page.left_out > 0;
    if (page.level === taken.level && (isThere || isLate || isLeftOut)) {
      taken.isShown ||= isThere;
      return;
    }
    this.#stood = null;
    this.became.value = null;
  }

  async #look(): Promise<number | null> {
    const { api, clock } = this.#given;
    const began = clock.now();
    try {
      const page = await inTime(clock, api.get("caps.list"));
      this.#taken = clock.now();
      this.now.value = { at: "read", page, late: null };
      this.#follow.renews();
      this.#settles(page, began);
      this.#passes(page, began);
      this.#wakes(page);
      void this.#names(page);
      if (this.#chosen() !== null && clock.now() >= this.#spending + GAP_MS) void this.#spends(this.#chosen(), true);
      return null;
    } catch (error) {
      // A daemon of a revision before the route knows no such path.
      if (error instanceof Refused && (error.status === 501 || error.status === 404)) {
        this.ends();
        this.now.value = { at: "not_yet" };
        return null;
      }
      const said = error instanceof Refused ? (error.problem?.message ?? `The daemon answered ${error.status}.`) : error instanceof Unreached ? "The daemon did not answer." : "The answer does not read.";
      const before = this.now.value;
      this.now.value =
        before.at === "read" ? { ...before, late: `The budgets were not read anew. ${said} What stands here is of ${timeOfDay(Date.parse(before.page.at), this.#zone())}, and the page asks again.` } : { at: "failed", why: `The budgets were not read. ${said}` };
      return this.#isHidden() ? null : Infinity;
    }
  }
}

/** The budgets of each shell. */
const OF = new WeakMap<Api, Budgets>();

/** The budgets of the page under `shell`. */
export function budgetsOf(shell: Shell): Budgets {
  let budgets = OF.get(shell.api);
  if (budgets === undefined) OF.set(shell.api, (budgets = new Budgets(shell, () => shell.projects.value, () => shell.installation.value.zone, () => shell.chosen.value !== null)));
  return budgets;
}
