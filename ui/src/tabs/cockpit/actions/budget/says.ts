// The words of the budgets on the page, and the amount of a cap (`docs/concepts/cost.md`). The command line says the
// same (`hive steer budget`): the words and the rule of an amount stand in `hive_tui::actions::budget` too, and a test
// of this folder holds the two to each other.
//
// An amount is read strictly: digits, one decimal point where there is a fraction, and the currency. What a looser
// reader would guess at is refused, and nothing is rounded. A cap is said back whole, to the last millionth that it has.
// What was spent is a figure as every other, cut to the cent.

import type { AccountView, CapFigures, CapPage, CostSum, ProjectView, StandingCap } from "../../../../api/generated.ts";
import { money } from "../../../../shell/words.ts";
import { shortOf } from "../steer.ts";

/** The places after the point that an amount has at the most: Hive counts millionths of a dollar. */
const PLACES = 6;
/** For how long the daemon holds money for work that was placed. */
const HELD_MS = 600_000;

export const WRITTEN = "Write it as 250usd or 12.50usd.";

/** What a budget of a run or a project does in shadow, where the router works until the file of rules names another level. */
export const IN_SHADOW = 'The router works in shadow, where no budget is asked. So Hive starts nothing of its own under a budget of a run or a project, however much is left of it, and it stops no worker of a session that runs. That is so until the budget is taken away, or until the file of rules names the level advise: write a line [router] and right below it a line level = "advise" into the file rules.toml in the home of Hive, or change the level that it names there. Hive takes that within seconds, with no restart.';
/** What it does at the level `advise`, and at the level above, which no surface offers. */
export const ASKED = "The router asks the budgets. Hive starts sessions under a budget of a run or a project until it is used up, and none where nobody knows what is left of it. Once it is used up Hive refuses each new worker of a session that it launched as well, and your inbox says so. A session that runs goes on, and so does a worker that runs.";
export const HELD_TO = "The router holds the work to the budgets. Hive starts sessions under a budget of a run or a project until too little is left of it, and none where nobody knows what is left. Then it refuses each new worker of a session that it launched as well. Once the budget is used up your inbox says so. A session that runs goes on, and so does a worker that runs.";
/** What it does where nobody knows the level, and where the file of rules does not read. */
export const LEVEL_UNKNOWN = 'Nobody could say at which level the router works. In shadow, as it does until the file of rules names another level, Hive starts nothing of its own under a budget of a run or a project, however much is left of it, and stops no worker. At the level advise it starts sessions until the budget is used up, and none where nobody knows what is left of it, and then refuses each new worker of a session that it launched as well. To switch the router on, write a line [router] and right below it a line level = "advise" into the file rules.toml in the home of Hive, or change the level that it names there. Hive takes that within seconds, with no restart.';
export const RULES_UNREAD = "The file of rules does not read, so nobody knows at which level the router works. Until it reads, Hive starts no session at all, with a budget or without one. hive rules says what is wrong in it. Once it is mended Hive takes it within seconds, with no restart.";
/** What a budget of an account does: nothing in shadow and at `advise`, and at the level above it stops every launch. */
export const ACCOUNT_HOLDS_NONE = "No budget of an account holds a session yet, since Hive does not know on which account one runs. Hive goes on starting sessions and their workers, also once this budget is used up, and what they spend may be missing from what is shown as spent. What does hold them is a budget of their project or of their run.";
export const ACCOUNT_STOPS_ALL = "As the file of rules sets the router now, Hive starts no session at all while a budget stands on an account, in no project and however much is left of it, since it does not know on which account the session would run. That is so until the budget is taken away, or until the file of rules names the level advise, at which no budget of an account holds a session yet. It stops no worker of a session that runs. What does hold one is a budget of its project or of its run.";
export const ACCOUNT_LEVEL_UNKNOWN = "Nobody could say at which level the router works. In shadow and at the level advise no budget of an account holds a session yet, since Hive does not know on which account one runs: it goes on starting sessions, also once this budget is used up. Where the file of rules sets the router to hold more than that, Hive starts no session at all while a budget stands on an account. What does hold a session is a budget of its project or of its run.";
export const ACCOUNT_RULES_UNREAD = "The file of rules does not read, so nobody knows at which level the router works. Until it reads, Hive starts no session at all, with a budget or without one. hive rules says what is wrong in it. Once it is mended Hive takes it within seconds, with no restart. No budget of an account holds a session then, since Hive does not know on which account one runs. What does hold one is a budget of its project or of its run.";
/** What no budget does at any level. */
export const GOES_ON = "A cap is no promise that nothing more is spent. No budget of Hive ends a session: one that runs goes on turn after turn until you stop it. hive steer stop <session> stops one that Hive launched, and you end one that you started where it runs. What such a one spends is counted once Hive has read it, and Hive never holds it back.";
/** What a cap of nothing leaves. */
export const ZERO = "A cap of $0.00 leaves nothing, today and on each day after it, for as long as it stands.";
export const HARNESS = "A session that Hive launches under a budget of a run or a project gets what is left at that moment as a cap of its own, at which its harness stops it. A budget that you set or change later does not reach that cap.";
export const ONE_SORT = "There is one sort of budget: one that only warns cannot be set.";
export const NO_LIMIT = "The limits of your subscription, such as those of five hours and of a week, are the provider's, and no budget changes them. The money here is what the work costs at the list prices of the API, which nobody bills on a subscription.";
/** What is said of a budget beside what the router does with it, in the order in which it is said. */
export const WHAT = [GOES_ON, HARNESS, ONE_SORT, NO_LIMIT] as const;
/** The same of a budget of an account alone, which no launch gets as a cap of its own yet. */
export const WHAT_OF_ACCOUNT = [GOES_ON, ONE_SORT, NO_LIMIT] as const;

/** What a budget does by its place and by the level of the router: of a run or a project, and of an account. */
export const ROWS = {
  shadow: [IN_SHADOW, ACCOUNT_HOLDS_NONE],
  advise: [ASKED, ACCOUNT_HOLDS_NONE],
  enforce: [HELD_TO, ACCOUNT_STOPS_ALL],
  refused: [RULES_UNREAD, ACCOUNT_RULES_UNREAD],
  unknown: [LEVEL_UNKNOWN, ACCOUNT_LEVEL_UNKNOWN],
} as const;

/** What budgets at `kinds` do by the level at which the daemon says that the router works, a paragraph each and none twice. The
 * page reads the level and gives no way to turn it, and offers none that nobody is given. */
export function routerSays(level: CapPage["level"], kinds: Iterable<Kind>): string[] {
  const all = new Set(kinds);
  // The file of rules does not read where the level is `null`. A level of a later revision is one that nobody here knows.
  const at = level === null ? "refused" : (level ?? "unknown");
  const [held, account] = Object.hasOwn(ROWS, at) ? ROWS[at as keyof typeof ROWS] : ROWS.unknown;
  const words: string[] = [...(all.has("project") || all.has("run") ? [held] : []), ...(all.has("account") ? [account] : [])];
  // One that stops every launch leaves nothing of what the others would let start, and one that holds the other says it once.
  return words.filter((one) => one === account || !(all.has("account") && (account === ACCOUNT_STOPS_ALL || account.startsWith(one))));
}

/** The places of the caps of `page` at which a budget does something. No launch is refused for the cap of an account that stands in
 * the file of the accounts alone, which nothing asks yet, so at `enforce` it does not stop every launch as the one of a command. */
export const kindsOf = ({ level, items }: CapPage): Kind[] => items.flatMap((one) => (level === "enforce" && one.stands?.kind === "accounts_file" ? [] : (placeOf(one)?.kind ?? [])));

/** What a budget at a place of `kind` does as the router works now. Where a cap of an account stops every launch it stops those too. */
export const doesAt = (page: CapPage, kind: Kind): string[] => routerSays(page.level, page.level === "enforce" && kindsOf(page).includes("account") ? [kind, "account"] : [kind]);

/** What is said beside that of budgets at `kinds`. */
export const beside = (kinds: readonly Kind[]): readonly string[] => (kinds.some((kind) => kind !== "account") ? WHAT : WHAT_OF_ACCOUNT);

/** The amount that `text` says, in millionths of a dollar, or why it is none. */
export function amount(text: string): { cap: number } | { why: string } {
  const [, sign, number, unit] = /^(\$?)([0-9.,+\- '_]*)(.*)$/su.exec(text)!;
  const [, whole, fraction = ""] = /^(0|[1-9][0-9]*)(?:\.([0-9]+))?$/.exec(number!) ?? [];
  if (whole === undefined || (sign !== "" && unit !== "")) return { why: `That is no amount: it takes digits, with one point before the cents, and no sign, no space and no comma. ${WRITTEN}` };
  if (sign === "" && unit === "") return { why: `The amount names no currency. ${WRITTEN}` };
  if (sign === "" && unit!.toLowerCase() !== "usd") return { why: `"${unit}" is no currency that a budget counts in: it counts US dollars, at the list prices of the API. ${WRITTEN}` };
  if (fraction.length > PLACES) return { why: `The amount has more than ${PLACES} places after the point, and Hive counts no less than a millionth of a dollar. It rounds no cap. ${WRITTEN}` };
  const cap = BigInt(whole + fraction.padEnd(PLACES, "0"));
  return cap > BigInt(Number.MAX_SAFE_INTEGER) ? { why: `The amount is more than Hive counts. ${WRITTEN}` } : { cap: Number(cap) };
}

/** A cap as it is said back: `$250.00`, and `$0.000001` where it has more than cents. */
export function exact(cap: number): string {
  const places = String(cap % 1_000_000).padStart(PLACES, "0");
  return `$${Math.floor(cap / 1_000_000)}.${places.slice(0, 2)}${places.slice(2).replace(/0+$/, "")}`;
}

/** A cap as a person writes it in the field, `250usd`. */
export const written = (cap: number): string => `${exact(cap).slice(1).replace(/\.00$/, "")}usd`;

/** An amount that is known whole, cut to the cent: `$18.40`, or `less than a cent`. */
const cents = (micros: number): string => (micros > 0 && micros < 10_000 ? "less than a cent" : money({ money: micros, unpriced: 0 }));

/** What was spent, in words: `$229.12`, or `at least $229.12 (3 requests of unknown cost)`. */
export function spentOf({ money: known, unpriced }: CostSum): string {
  const sum = money({ money: known, unpriced: 0 });
  return unpriced === 0 ? sum : `at least ${sum} (${unpriced} ${unpriced === 1 ? "request" : "requests"} of unknown cost)`;
}

/** What is left, in words: `$20.87`, and `at most $20.87` beside `unpriced` requests of unknown cost. */
function leftOf(left: number, unpriced: number): string {
  if (left <= 0) return "nothing";
  return unpriced > 0 && left >= 10_000 ? `at most ${cents(left)}` : cents(left);
}

/** What is said beside the spend of a place where nobody knows what is held there. */
export const NOT_COUNTING_HELD = "not counting what running sessions still hold";

/** What is known of the spend of a place: by a cap that the list holds there, with what the router weighs beside it, or the sum
 * alone. */
export type Known = Pick<CapFigures, "spent" | "estimate" | "held"> | { spent: CostSum };

/** What a place has spent and what is left of `cap`, in whole sentences. `known` is `null` where nobody knows what was spent.
 * What is left is what the router has for new work (`CapFigures.left`), and nothing else is called so: where nobody knows what
 * is held, the spend is said alone. */
export function ofLeft(cap: number, known: Known | null, kind: Kind): string {
  if (known === null) return `What it has spent is not known here.${cap === 0 ? ` ${ZERO}` : ""}`;
  const { money: sum, unpriced } = known.spent;
  const said = `${kind === "run" ? "So far" : "Today"} it has spent ${spentOf(known.spent)}`;
  if (cap === 0) return `${said}. ${ZERO}`;
  if (cap <= sum) return `${said}, so nothing is left${kind === "run" ? ", and no new day gives it more." : " for the rest of this day. The next day has the whole cap again."}`;
  if (!("held" in known)) return `${said}, ${NOT_COUNTING_HELD}.`;
  const { estimate, held } = known;
  const beside = [
    ...(estimate === 0 ? [] : [`the requests of unknown cost are weighed at ${cents(estimate)}`]),
    ...(held == null ? [] : [`${cents(held.money)} is held for work that was placed`]),
  ];
  const left = leftOf(cap - sum - estimate - (held?.money ?? 0), unpriced);
  return `${said}${beside.length === 0 ? "" : `, and ${beside.join(", and ")}`}, so ${left} is left${left === "nothing" ? " now" : ""}.`;
}

/** A place of a budget that a command names. */
export type Kind = "project" | "run" | "account";
export interface Place {
  kind: Kind;
  id: string;
}

/** The place of a cap, or `null` for one of a later revision. */
export function placeOf({ place }: Pick<StandingCap, "place">): Place | null {
  if (place.kind === "project") return { kind: "project", id: place.project };
  if (place.kind === "run") return { kind: "run", id: place.run };
  return place.kind === "account" ? { kind: "account", id: place.account } : null;
}

/** What the page knows of the names of the places. */
export interface Names {
  projects: readonly ProjectView[];
  accounts: readonly AccountView[];
  /** The name of a run with the path of its project, by its id. */
  runs: ReadonlyMap<string, string>;
}

/** The name of `id` among those of its kind, with the last characters of its id behind it where another one is called the same. */
function called(id: string, named: readonly (readonly [string, string])[]): string | undefined {
  const name = named.find(([one]) => one === id)?.[1];
  return name !== undefined && named.some(([one, other]) => one !== id && other === name) ? `${name} (${shortOf(id)})` : name;
}

/** What `place` is called, `project media/ep-7`, and by its id where nothing names it. */
export function nameOf(place: Place | null, names: Names): string {
  if (place === null) return "a place that this page does not know";
  const { kind, id } = place;
  const named: readonly (readonly [string, string])[] =
    kind === "project"
      ? names.projects.map(({ project, path }) => [project.id, path])
      : kind === "account"
        ? names.accounts.flatMap(({ account }) => (account == null ? [] : [[account.id, account.name]]))
        : [...names.runs];
  return `${kind} ${called(id, named) ?? id}`;
}

/** The time over which a cap counts. */
export const perOf = (kind: Kind): string => (kind === "run" ? "over its whole life" : "on each day");

/** The command that stands at `place`, or `null`: what the page changes and takes away. */
export const commanded = (page: CapPage, place: Place): StandingCap | null =>
  page.items.find((one) => one.stands?.kind === "command" && placeOf(one)?.kind === place.kind && placeOf(one)?.id === place.id) ?? null;

/** Every other cap that the list holds at `place`, in whole sentences: those of files, which no command changes. */
export const besideIt = (page: CapPage, place: Place): string[] =>
  page.items.flatMap((one) => {
    const { stands } = one;
    if (stands?.kind !== "project_file" && stands?.kind !== "accounts_file") return [];
    if (placeOf(one)?.kind !== place.kind || placeOf(one)?.id !== place.id || one.unit !== "money") return [];
    return [`The file ${stands.file} holds a cap of ${exact(one.cap)} there too, ${one.per === "run" ? "for each run by itself" : perOf(place.kind)}, and no command changes it.`];
  });

/** What the router weighs a cap of `place` against, by the caps that the list holds there, or `null`. */
export const figuresAt = (page: CapPage, place: Place): CapFigures | null =>
  page.items.find((one) => placeOf(one)?.kind === place.kind && placeOf(one)?.id === place.id && one.unit === "money" && one.figures != null)?.figures ?? null;

/** The times at which what `page` says ends with no event, in milliseconds since 1970: the end of each span, from which on the
 * figures are of a time that is over, and that of what is held, which counts for ten minutes. */
export const ends = ({ items }: CapPage): number[] =>
  items.flatMap(({ figures }) => [
    ...(figures?.span == null ? [] : [Date.parse(figures.span.until)]),
    ...(figures?.held == null ? [] : [Date.parse(figures.held.since) + HELD_MS]),
  ]);

/** `page` without the figures of a span that is over at `now`: they are not those of the time that runs. */
export const without = (page: CapPage, now: number): CapPage => ({
  ...page,
  items: page.items.map((one) => (one.figures?.span != null && Date.parse(one.figures.span.until) <= now ? { ...one, figures: null, reached: null } : one)),
});

/** One cap of the list. */
export interface Row {
  /** What tells it from every other one, whatever comes or goes before it. */
  key: string;
  name: string;
  /** The place, where a command of the person set the cap, so that the page changes it, or `null`. */
  place: Place | null;
  cap: string;
  spent: string;
  left: string;
  /** Whether nothing is left, or the cap was reached. */
  alarm: boolean;
  /** What more is said of it, a sentence each. */
  notes: string[];
}

const NOT_KNOWN = "not known";

/** What more is said of a cap, a sentence each. */
function notesOf(one: StandingCap): string[] {
  const { stands } = one;
  const figures = one.unit === "money" ? one.figures : null;
  const notes: string[] = [];
  if (one.reached != null) notes.push("It was reached.");
  if (figures != null && figures.spent.unpriced > 0) {
    const models = figures.unpriced_models.map(({ model }) => model).filter((model) => model != null);
    notes.push(`The requests of unknown cost are weighed at ${cents(figures.estimate)}${models.length > 0 ? `: no table names a price for ${models.join(", ")}` : ""}.`);
  }
  if (figures?.held != null) notes.push(`${cents(figures.held.money)} is held for work that was placed and has not spent yet.`);
  if (stands?.kind === "project_file" || stands?.kind === "accounts_file") notes.push(`It stands in the file ${stands.file}, and is changed there.`);
  if (stands?.kind === "accounts_file") notes.push("No session is held to it yet.");
  else if (stands != null && stands.kind !== "command" && stands.kind !== "project_file") notes.push("It was set in a way that this page does not know.");
  if (one.per === "run" && one.place.kind === "project") notes.push("It holds each run of the project by itself.");
  return notes;
}

/** The caps as the page lists them. */
export function rowsOf(page: CapPage, names: Names): Row[] {
  const keys = new Set<string>();
  return page.items.map((one) => {
    let key = JSON.stringify([one.place, one.stands, one.per]);
    while (keys.has(key)) key += "+";
    keys.add(key);
    const { figures } = one;
    const place = placeOf(one);
    const counts = one.per === "run" ? "a run" : one.per === "day" ? "a day" : "over a time that this page does not know";
    const name = nameOf(place, names);
    return {
      key,
      name: one.counts_as == null ? name : `${name}, now part of ${nameOf({ kind: "run", id: one.counts_as }, names)}`,
      place: one.stands?.kind === "command" && one.unit === "money" ? place : null,
      cap: one.unit === "money" ? `${exact(one.cap)} ${counts}` : "in a unit that this page does not know",
      spent: figures == null || one.unit !== "money" ? NOT_KNOWN : spentOf(figures.spent),
      left: figures == null || one.unit !== "money" ? NOT_KNOWN : leftOf(figures.left, figures.spent.unpriced),
      alarm: one.reached != null || figures?.left === 0,
      notes: notesOf(one),
    };
  });
}

/** What the list leaves out, or nothing. */
export function missing(page: CapPage): string[] {
  const words: string[] = [];
  if (page.left_out > 0) words.push(`${page.left_out} more ${page.left_out === 1 ? "cap stands that is" : "caps stand that are"} not listed here, of runs that ended first.`);
  if (page.unweighed == null || page.unweighed.length > 0) words.push("Hive could not ask everything that may hold a cap, so one may be missing here.");
  return words;
}
