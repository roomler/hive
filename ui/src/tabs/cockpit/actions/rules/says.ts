// The declared standing rules in the words in which the person reads them before they confirm them as a
// whole (`docs/concepts/needs-you.md`, Standing rules), and the command that confirms what was shown.
//
// The words are those of the command line and of the terminal UI, which write them in
// `crates/hive-tui/src/actions/rules`: the snapshot of that module holds both to the same lines. What is
// a text of a file stands in a line of its own, which the page draws as no word of Hive's, with every
// sign that a screen does not show written as its escape.

import type { ConfirmRulesRequest, DeclaredProject, DeclaredRule, DeclaredRules, Duration, FallingFolder, GoneProject, RuleDoes, RuleFolder, RuleLapse, RuleOther, RuleProject, RulesRefused, SpelledRule } from "../../../../api/generated.ts";
import { visible } from "../../../../shell/visible.ts";
import { fallsOf, formOf, hashOf, isWhole, knows, VERSION } from "./known.ts";
import { answers, gained, isMore, lost, Places } from "./places.ts";

/** A line: Hive's own words, a text of a file, or the gap between one thing and the next. */
export type Line = { says: string } | { words: string } | null;

/** The most bytes of the form that can be confirmed (`RULES_MOST` of the contract). */
const MOST = 65_536;

const SIGNS = "Take care: a text of it holds a sign that a screen does not show, a blank that looks like another one, or letters that read as the escape of one. It is written here as \\u{...}.";

export const UNSENT = {
  nothing: "No file declares a standing rule, so there is nothing to confirm.",
  refused: "The rules cannot be confirmed as they stand: what is shown says why.",
  version: (version: number): string =>
    `These rules are written in version ${version} of their form, and this build knows version ${VERSION}: it is too old for them, so nothing can be confirmed here.`,
  unknown: "The daemon says something of these rules that this build does not know, or leaves out something that this build has to show, so nothing can be confirmed here: use the hive of the daemon's version.",
  hash: "The hash that the daemon gives is not that of the rules shown here, so nothing can be confirmed here: use the hive of the daemon's version.",
};

/** What the page shows, and the command that confirms it, or why none is sent. */
export interface Shown {
  lines: Line[];
  command: ConfirmRulesRequest | null;
  why: string | null;
  yes: Yes;
  /** What the foot of the panel says of the rules, and the question before the control that sends. */
  foot: string;
  asked: string;
}

/** What a yes does, in figures: how many rules answer nothing now and begin to, how many answer in more places
 * than now, of how many what they ask ends or changes, whether the order changes, whether a rule that answers
 * already may answer more by one of these two, how many folders a yes takes out of what was confirmed, and whether
 * anything changes. */
export interface Yes {
  begins: number;
  more: number;
  asks: number;
  order: boolean;
  opens: boolean;
  falls: number;
  changes: boolean;
}

const one = (count: number, single: string, several: string): string => (count === 0 ? "" : count === 1 ? single : several.replace("#", String(count)));

/** What the page says of a yes outside of the rules, from the same figures as their last lines. Every such
 * sentence is made here, so none says something else than the rules do. What a rule asks about is kept from
 * those that answer, and the order says which rule is asked first. So where either changes, a rule can
 * answer what it does not answer now, although none begins to and none answers in more places. The same is so of
 * a folder of which a yes ends what was confirmed: a rule of the project to which it then belongs may answer
 * there. */
function inShort(yes: Yes, why: string | null): Pick<Shown, "foot" | "asked"> {
  const { begins, more, asks, order, opens, falls } = yes;
  const does = [
    one(begins, "one rule begins to answer for you", "# rules begin to answer for you"),
    one(more, "one rule answers for you in more places", "# rules answer for you in more places"),
    one(asks, "what one rule asks you about ends or changes", "what # rules ask you about ends or changes"),
    order ? "the order of the rules changes" : "",
    one(falls, "what you confirmed of one folder ends", "what you confirmed of # folders ends"),
  ].filter((part) => part !== "");
  const listed = does.length > 1 ? `${does.slice(0, -1).join(", ")} and ${does.at(-1)}` : does[0];
  const asked = [
    listed === undefined ? "" : `By a yes ${listed}, as you read.`,
    opens && falls > 0 ? "So a rule may answer for you what was kept from it until now." : opens ? "So a rule that answers already may answer for you what was kept from it until now." : falls > 0 ? `${falls > 1 ? "In at least one of them" : "There"} a rule may then answer for you what was kept from it until now.` : begins + more === 0 ? "No rule answers more for you by it." : "",
  ].filter((part) => part !== "");
  return { foot: footOf(yes, why), asked: `Confirm all of this? ${asked.join(" ")}` };
}

function footOf({ begins, more, opens, falls, changes }: Yes, why: string | null): string {
  if (why !== null) return why === UNSENT.nothing ? "" : "Your standing rules cannot be confirmed now.";
  if (!changes) return "Your standing rules are as you confirmed them.";
  const says = [
    one(begins, "One standing rule waits for your yes, and answers nothing until then.", "# standing rules wait for your yes, and answer nothing until then."),
    one(more, "One standing rule answers for you in more places after your yes.", "# standing rules answer for you in more places after your yes."),
    one(falls, "One folder no longer stands in the list as you confirmed it. After a yes, a rule of the project to which it then belongs may answer there.", "# folders no longer stand in the list as you confirmed them. After a yes, a rule of the project to which one of them then belongs may answer there."),
    opens ? "What a rule asks you about, or the order of the rules, differs from what you confirmed, so after a yes a rule may answer more." : "",
  ].filter((part) => part !== "");
  return says.length > 0 ? says.join(" ") : "Your standing rules differ from what is confirmed, and a yes lets none of them answer more.";
}

/** Reads the whole answer, as `shownOf` reads its member `item`. A member beside that one which this page does
 * not know may say something of the rules as well, so nothing is confirmed there either. */
export async function answered(answer: { item: unknown }): Promise<Shown> {
  const shown = await shownOf(answer.item as DeclaredRules);
  const known = Object.keys(answer).every((name) => ["cursor", "at", "item"].includes(name));
  return known || shown.command === null ? shown : { ...shown, ...inShort(shown.yes, UNSENT.unknown), command: null, why: UNSENT.unknown };
}

/** Reads `item`, the answer of `inbox.rules.declared` as it came. */
export async function shownOf(item: DeclaredRules): Promise<Shown> {
  const { lines, yes } = linesOf(item);
  const shown = { lines, yes, ...inShort(yes, null) };
  const none = (why: string): Shown => ({ ...shown, ...inShort(yes, why), command: null, why });
  if (item.refused != null) return none(UNSENT.refused);
  if (item.version !== VERSION) return none(UNSENT.version(item.version));
  if (!knows(item)) return none(UNSENT.unknown);
  if (item.rules.length === 0 && item.gone.length === 0) return none(UNSENT.nothing);
  const rules = await hashOf(formOf(item));
  if (rules !== item.declared || !isWhole(item)) return none(UNSENT.hash);
  const falls = item.falls ?? [];
  const command = { rules, seen: item.confirmed?.event ?? null };
  return { ...shown, command: falls.length > 0 ? { ...command, falls: await hashOf(fallsOf(falls)) } : command, why: null };
}

const escape = (one: string): string => `\\u{${one.codePointAt(0)!.toString(16)}}`;

/** A character for which Unicode has no form, so that what is drawn for it depends on the font: one of private
 * use, or one without a meaning. */
const NO_FORM = /[\p{Co}\p{Cn}]/u;

/** Where one sign that is drawn ends and the next begins. */
const SIGNS_OF = new Intl.Segmenter("en", { granularity: "grapheme" });
/** Marks, and the vowels and ends of a Hangul syllable, with nothing before them that they combine with. The
 * two marks of a half width have a place of their own. */
const ALONE = /^(?!.*[\uff9e\uff9f])[\p{Grapheme_Extend}\u1160-\u11ff\ud7b0-\ud7ff]+$/u;
/** A sign whose colour another character changes, which is drawn in no place of its own. */
const TONED = /^\p{Emoji_Modifier_Base}\p{Emoji_Modifier}/u;

/** `text` with what combines with nothing, and what changes only the look of the sign before it, in sight:
 * the terminal writes the same as escapes, since terminals draw them in different widths. */
const apart = (text: string): string =>
  Array.from(SIGNS_OF.segment(text), ({ segment }) => {
    if (ALONE.test(segment)) return [...segment].map(escape).join("");
    if (!TONED.test(segment)) return segment;
    const [first, ...rest] = segment;
    return first + rest.map(escape).join("");
  }).join("");

/** `text` with each sign in sight, among them a character without a form, and a blank that is no plain space,
 * that stands at an end or that follows another one. A backslash with which the text itself would write such an escape is written as its
 * own, so two texts never look the same for it. */
export function inSight(text: string): string {
  const signs = [...text];
  const isBlank = (one: string, at: number): boolean => /\s/u.test(one) && (one !== " " || at === 0 || at === signs.length - 1 || signs[at - 1] === " ");
  const isEscape = (one: string, at: number): boolean => one === "\\" && signs[at + 1] === "u" && signs[at + 2] === "{";
  return apart(visible(signs.map((one, at) => (isBlank(one, at) || isEscape(one, at) || NO_FORM.test(one) ? escape(one) : one)).join("")));
}

/** The lines as they are written. `ascii` writes every character past ASCII as its escape. `told` are the
 * paths and the files of which the daemon says that they may hold a sign that this page does not find: they
 * stand in more places than one, and are written so in each. */
class Page {
  readonly lines: Line[] = [];
  hidden = false;
  readonly #ascii: boolean;
  readonly #told: ReadonlySet<string>;

  constructor(told: ReadonlySet<string>, ascii = false) {
    this.#told = told;
    this.#ascii = ascii;
  }

  gap(): void {
    this.lines.push(null);
  }

  says(says: string): void {
    this.lines.push({ says });
  }

  words(text: string): void {
    const shown = inSight(text);
    this.hidden ||= shown !== text;
    this.lines.push({ words: this.#ascii || this.#told.has(text) ? shown.replace(/[^\0-\x7f]/gu, escape) : shown });
  }

  with(says: string, text: string): void {
    this.says(says);
    this.words(text);
  }

  /** What `part` writes, under a line that says so where a text of it is not shown as it is. Where the
   * daemon knows of a sign (`said`), everything past ASCII is written as its escape, so that it is in sight
   * also where this page finds none, or another one. */
  lookedThrough(said: boolean, part: (page: Page) => void): void {
    const own = new Page(this.#told, said);
    part(own);
    if (said || own.hidden) this.says(SIGNS);
    this.lines.push(...own.lines);
  }
}

type Paths = ReadonlyMap<string, string>;

/** How far a rule answers in a listed folder, which stands before the first project. A project that a folder
 * holds and that Hive has not read is in no list, so nothing else says that a yes covers it. */
const BELOW = "Where a rule answers in a listed folder, it covers everything below it, but not a folder that is listed with another project. It covers a project down there that Hive has not read yet as well: once the project file there goes, the rule answers in it. Hive reads a project when a session first starts in it.";

/** What a project says that was confirmed with one of the folders of `Places.openedByFalls`. */
const FALLS_HERE = "A folder that was confirmed with it, or beside it, stands in the list no more. From a yes on, a rule that answers in the project to which that folder then belongs may answer there too.";

function linesOf(item: DeclaredRules): Pick<Shown, "lines" | "yes"> {
  const { confirmed, refused, projects, rules, gone, gone_projects } = item;
  const signs = <T extends { hidden_signs: boolean }>(all: T[]): T[] => all.filter((one) => one.hidden_signs);
  const page = new Page(new Set([...signs(projects).map((one) => one.says.path), ...signs(rules).map((one) => one.says.file)]));
  const places = new Places(item);
  const now: Paths = new Map(projects.map(({ says }) => [says.project, says.path]));
  const then: Paths = new Map([...projects.filter((one) => !one.new).map((one) => one.was ?? one.says), ...gone_projects.map((one) => one.was)].map((one) => [one.project, one.path]));
  page.says(confirmed == null ? "Nobody has confirmed any standing rules." : `The standing rules were confirmed last at ${confirmed.at}, recorded as the event ${confirmed.event}.`);
  if (refused != null) {
    page.gap();
    page.lookedThrough(false, (own) => whyRefused(own, refused));
  }
  if (rules.length > 0) {
    page.gap();
    page.says("THE RULES, in the order in which Hive asks them");
  }
  rules.forEach((rule, at) => {
    page.gap();
    declaredRule(page, at + 1, rule, now, then, places);
  });
  if (gone.length > 0) {
    page.gap();
    page.says("CONFIRMED BEFORE, and among the rules no more");
  }
  gone.forEach((rule, at) => {
    page.gap();
    // It has the next number, by which the last lines name it.
    page.with(`Rule ${rules.length + at + 1}`, rule.rule);
    page.says(answers(rule) ? "It answers nothing any more." : "It still asks you, until a yes takes it out. A rule that answers may then answer for you what this one keeps from it.");
    page.lookedThrough(false, (own) => spelledRule(own, rule, then));
  });
  if (projects.length > 0) {
    page.gap();
    page.says("THE PROJECTS, in which alone a rule answers");
    page.says(BELOW);
  }
  const falls = places.openedByFalls(item);
  for (const project of projects) {
    page.gap();
    declaredProject(page, project, rules, then, places);
    if (places.isOf(project.says.project, falls)) page.says(FALLS_HERE);
  }
  if (gone_projects.length > 0) {
    page.gap();
    page.says("CONFIRMED BEFORE, and among the projects no more");
  }
  for (const project of gone_projects) {
    page.gap();
    goneProject(page, project);
    if (places.isOf(project.was.project, falls)) page.says(FALLS_HERE);
  }
  const last = new LastLines(page, item, places, now);
  if (refused == null && rules.length + gone.length > 0) {
    page.gap();
    last.says();
  }
  return { lines: page.lines, yes: last.yes };
}

function whyRefused(page: Page, refused: RulesRefused): void {
  page.says("NOBODY CAN CONFIRM THEM as they stand");
  switch (refused.kind) {
    case "too_long":
      page.with(`They take ${refused.bytes} bytes, and at most ${MOST} can be shown whole and confirmed, so the daemon gives none of them. The rules of this file take the most:`, refused.file);
      break;
    case "not_passed":
      page.says("The daemon's sanitizer does not pass them as they are, as where a pattern holds a secret, so the daemon gives none of them.");
      break;
    case "unread":
      page.says("These files do not load, and each may declare a rule or a project. Mend them or take them away first:");
      refused.files.forEach((file) => page.words(file));
      break;
    default:
      page.says("The daemon gives a reason that this build does not know.");
  }
}

function declaredRule(page: Page, number: number, rule: DeclaredRule, now: Paths, then: Paths, places: Places): void {
  const { says, was, line } = rule;
  page.with(`Rule ${number}`, says.rule);
  standing(page, rule, now, places);
  if (rule.moved) page.says("It stands at another place in the order than the one that was confirmed. The order can decide which rule answers, so after a yes one may answer for you what it does not answer now.");
  page.lookedThrough(rule.hidden_signs, (own) => {
    spelledRule(own, says, now);
    own.says(line == null ? "At which line is not known: Hive has not read that file since it started." : `There it stands at line ${line}.`);
  });
  if (was != null) {
    page.says("BEFORE, as it was confirmed:");
    page.lookedThrough(false, (own) => spelledRule(own, was, then));
  }
}

function standing(page: Page, rule: DeclaredRule, now: Paths, places: Places): void {
  const { lapsed } = rule;
  if (!answers(rule.says)) {
    if (!rule.in_force) page.says("It asks, and is not in force yet.");
    else if (rule.new) page.says("In force: a rule that asks needs no yes. It is not among what was confirmed.");
    else if (rule.was != null)
      page.says(
        answers(rule.was)
          ? "In force: a rule that asks needs no yes. As it was confirmed it answered for you, and that counts no more."
          : "In force: a rule that asks needs no yes. It changed, and until a yes it also asks as it was confirmed. A rule that answers may then answer for you what only those words keep from it.",
      );
    else page.says("In force, as it was confirmed.");
  } else if (lapsed != null) {
    page.says("NOT IN FORCE: it was confirmed, and that yes counts no more.");
    page.lookedThrough(false, (own) => whyLapsed(own, lapsed));
  } else if (rule.new) page.says("NOT IN FORCE: it is new, and nobody has confirmed it.");
  else if (rule.was != null && !rule.in_force) page.says("NOT IN FORCE: it says something else than what was confirmed.");
  else whereItAnswers(page, rule, now, places);
}

/** In which of its projects `rule` answers, which was confirmed as one that does: in each, or in which not. */
function whereItAnswers(page: Page, rule: DeclaredRule, now: Paths, places: Places): void {
  const [before, after] = [places.ruleBefore(rule), places.ruleAfter(rule)];
  const more = gained(before, after);
  // One in which nothing can be asked, and that stands as it was confirmed, is told at the project.
  const held = places.reachNow(rule.says).filter((id) => !places.isEmpty(id));
  if (held.length === 0) return page.says("NOT IN FORCE, though it was confirmed: no project in which it holds has a folder here that stands.");
  const whole = held.filter((id) => before.has(id) && !more.includes(id));
  if (whole.length === held.length) return page.says(`In force, as it was confirmed.${rule.was == null ? "" : " What differs since stands below."}`);
  page.says(before.size === 0 ? "NOT IN FORCE, though it was confirmed: it answers in no project now." : "In force, but NOT IN EVERY PROJECT in which it holds.");
  const those = (says: string, ids: readonly string[]): void => {
    if (ids.length > 0) page.says(says);
    ids.forEach((id) => pathOf(page, id, now));
  };
  // One that holds everywhere names those in which it does not, so that its lines stay few.
  if (rule.says.holds_in.kind === "everywhere" && whole.length > 0) page.says("It answers in every project of the list below of which a folder stands here, but for those that follow.");
  else those("It answers in these projects:", whole);
  those("It answers in these only in the folders that were confirmed, as the project says below:", held.filter((id) => before.has(id) && more.includes(id)));
  those("It answers nothing in these BEFORE A YES:", held.filter((id) => !before.has(id) && after.has(id)));
  those("It answers nothing in these, also after a yes, as the project says below:", held.filter((id) => !before.has(id) && !after.has(id)));
}

function whyLapsed(page: Page, lapse: RuleLapse): void {
  switch (lapse.kind) {
    case "taken_out":
      page.says("Its file did not declare it for a while.");
      break;
    case "changed":
      page.says("Its file declared it with other words for a while, or does so now.");
      break;
    case "project_left":
      page.with(`This project, in which it was confirmed, was gone from the projects or stood at another place among them. Its id is ${lapse.project}:`, lapse.path);
      break;
    case "asking_rule_went":
      page.with("This rule, which asks you and which nobody had confirmed yet, was taken out or changed. It had kept from this one what it asks about:", lapse.rule);
      break;
    default:
      page.says("The daemon gives a cause that this build does not know.");
  }
}

function spelledRule(page: Page, rule: SpelledRule, paths: Paths): void {
  whatItDoes(page, rule.does);
  const reach = rule.holds_in;
  if (reach.kind === "everywhere") page.says(answers(rule) ? "It holds in every project of the list below, and answers nowhere else." : "It holds everywhere.");
  else if (reach.kind !== "projects") page.says("It holds somewhere that this build does not know.");
  else if (reach.projects.length === 0) page.says("It holds in no project now.");
  else {
    page.says("It holds in these projects alone:");
    reach.projects.forEach((project) => pathOf(page, project, paths));
  }
  const known = new Set(paths.values());
  const [stand, lost] = [rule.names.filter((name) => known.has(name)), rule.names.filter((name) => !known.has(name))];
  if (stand.length > 0) page.says("Its file names these, and so those under them:");
  stand.forEach((name) => page.words(name));
  if (lost.length > 0) page.says("Its file names these too, at which no project stands, so it holds in none there:");
  lost.forEach((name) => page.words(name));
  if (rule.project == null) page.with("It is declared in the installation's own file:", rule.file);
  else {
    page.says("It is declared in the file of this project:");
    pathOf(page, rule.project, paths);
    page.with("That file is", rule.file);
  }
}

function pathOf(page: Page, project: string, paths: Paths): void {
  const path = paths.get(project);
  if (path === undefined) page.says(`a project that is not in the list, of the id ${project}`);
  else page.words(path);
}

function whatItDoes(page: Page, does: RuleDoes): void {
  const each = (texts: readonly string[]): void => texts.forEach((text) => page.words(text));
  const classes = (all: readonly string[]): void => (all.length === 0 ? page.says("none") : each(all));
  switch (does.kind) {
    case "yes":
      page.says("It SAYS YES for you to a call of a tool of these classes:");
      classes(does.classes);
      if (does.patterns.length === 0) page.says("It does so for every call of them, whatever it asks.");
      else page.says("It does so where all that the call asks fits one of these patterns, in which * stands for anything:");
      each(does.patterns);
      if (does.also.length === 0) page.says("A call that publishes, merges or deletes it leaves to you.");
      else page.says(`It ALSO says yes to a call that ${anyOf(does.also)}.`);
      break;
    case "recommended":
      page.says(`It TAKES THE RECOMMENDED ANSWER for you, ${span(does.after)} after the question was raised, of an item of these kinds:`);
      classes(does.kinds);
      break;
    case "ask": {
      page.says("It ALWAYS ASKS you, whatever another rule says.");
      const whole = does.patterns.length + does.consequences.length === 0;
      if (whole && does.classes.length === 0) {
        page.says("It does so about every item, so where it holds no rule answers any.");
        break;
      }
      if (does.classes.length === 0) page.says("It does so about a call of any tool.");
      else {
        page.says("It does so about a call of a tool of these classes:");
        each(does.classes);
      }
      if (whole) page.says("Every such call is asked about.");
      if (does.consequences.length > 0) page.says(`Such a call is asked about where it ${anyOf(does.consequences)}.`);
      if (does.patterns.length > 0) page.says(`${does.consequences.length === 0 ? "Such a call is asked about" : "It is asked about as well"} where a part of it fits one of these patterns, in which * stands for anything:`);
      each(does.patterns);
      break;
    }
    default:
      page.says("It does SOMETHING THAT THIS BUILD DOES NOT KNOW.");
  }
}

function anyOf(consequences: readonly string[]): string {
  const words = consequences.map((one) => (["publishes", "merges", "deletes"].includes(one) ? one : "does something that this build does not know"));
  return words.length < 2 ? words.join("") : `${words.slice(0, -1).join(", ")} or ${words.at(-1)}`;
}

/** A wait to its last millisecond, as `1h 30m`. */
function span(wait: Duration): string {
  const parts: string[] = [];
  let left = wait;
  for (const [unit, name] of [[86_400_000, "d"], [3_600_000, "h"], [60_000, "m"], [1_000, "s"], [1, "ms"]] as const) {
    if (left >= unit) parts.push(`${Math.floor(left / unit)}${name}`);
    left %= unit;
  }
  return parts.join(" ") || "at once";
}

function declaredProject(page: Page, project: DeclaredProject, rules: readonly DeclaredRule[], then: Paths, places: Places): void {
  const { says, was } = project;
  page.says(project.new ? "Project, NEW since what was confirmed:" : was != null ? "Project, CHANGED since it was confirmed:" : "Project, as it was confirmed:");
  page.lookedThrough(project.hidden_signs, (own) => spelledProject(own, says));
  const held = rules.filter((rule) => places.reachNow(rule.says).includes(says.project));
  if (held.length === 0) page.says("No rule holds in it. It is confirmed so that its place is known.");
  if (held.some((rule) => answers(rule.says))) whatAnswers(page, says.project, places);
  const other = [...then].filter(([id, path]) => id !== says.project && path === says.path).map(([id]) => id).sort()[0];
  if (other !== undefined) page.says(`ANOTHER PROJECT stood at this path when the rules were confirmed, of the id ${other}. What was confirmed for that one is not confirmed for this one.`);
  stopped(page, project, "as they stand in this list");
  if (was != null) {
    page.says("BEFORE, as it was confirmed:");
    page.lookedThrough(false, (own) => spelledProject(own, was));
  }
}

/** Whether a rule that holds in `project` answers in it now, where that is not so in all of it. */
function whatAnswers(page: Page, project: string, places: Places): void {
  const [before, after] = [places.before(project), places.after(project)];
  if (before.length === 0 && after.length > 0) page.says("NOT YET: no rule answers in it before a yes.");
  else if (isMore(before, after)) {
    page.says("Before a yes a rule answers in it ONLY IN THESE FOLDERS, as they were confirmed:");
    before.forEach((folder) => page.words(folder.folder));
  } else if (after.length === 0 && places.isClaimed(project)) page.says("No rule answers in it, also after a yes, while a file from elsewhere claims it or a project above it.");
}

function goneProject(page: Page, project: GoneProject): void {
  page.says("Project, as it was confirmed:");
  page.lookedThrough(false, (own) => spelledProject(own, project.was));
  page.says("No declared rule brings it into the list now, or Hive does not know it any more. No rule answers in it.");
  stopped(page, project, "which takes this project out");
}

/** What keeps every rule from answering in a project. `how` says what a yes confirms where a folder is gone. */
function stopped(page: Page, { claimed_by, not_loaded }: Pick<DeclaredProject, "claimed_by" | "not_loaded">, how: string): void {
  page.lookedThrough(false, (own) => {
    if (claimed_by != null)
      own.with("STOPPED: a file from elsewhere claims this project, its path or a folder of it, so no rule answers in it or under it, also after a yes, until you take the claim out of this file:", claimed_by);
    if (not_loaded != null)
      own.with(`STOPPED: this folder or file of it does not load, so no rule answers in it or under it. Mend a file that does not read. Bring back a folder that is gone, or confirm the rules again, ${how}:`, not_loaded);
  });
}

function spelledProject(page: Page, { project, path, parent, folders, others }: RuleProject): void {
  page.words(path);
  page.says(parent == null ? `Its id is ${project}, at the top.` : `Its id is ${project}, under the project of the id ${parent}.`);
  if (folders.length === 0) page.says("It has no folder here, so no rule answers in it.");
  folders.forEach((folder) => spelledFolder(page, folder));
  others.forEach((other) => spelledOther(page, other));
}

/** A folder that stands at the place of a project in another checkout, and that says another one. */
function spelledOther(page: Page, { folder, repository, project, path }: RuleOther): void {
  page.with("ANOTHER PROJECT stands at its place in another checkout of its repository. This folder is not one of this project:", folder);
  page.with(`The file in it says the project of the id ${project}, at this path:`, path);
  if (repository != null) {
    page.with("That folder lies in this checkout of a git repository:", repository.checkout);
    page.with("Git keeps the repository in:", repository.common);
  }
  page.says("A yes confirms that it stands there so. Where its file says something else later, that counts as a move.");
}

function spelledFolder(page: Page, { node, folder, stands, repository }: RuleFolder): void {
  if (node != null) page.with("It has a folder on another node, of this name:", node);
  if (node != null) page.says(stands ? "The folder there, in which no rule answers from here:" : "The folder there, of which Hive cannot tell here whether it stands, so that no rule answers in it:");
  else page.says(stands ? "Its folder:" : "Its folder, which does NOT STAND now, so that no rule answers in it, also once it stands, until you confirm again:");
  page.words(folder);
  if (repository != null) {
    page.with("It lies in this checkout of a git repository:", repository.checkout);
    page.with("The same place in each other worktree of that repository counts with it. Git keeps the repository in:", repository.common);
  }
}

/** The folders that the daemon names: those that leave one project for one other stand in one block, with both of them.
 * Two projects at one path are told apart by their ids. */
function falling(page: Page, falls: readonly FallingFolder[]): void {
  const blocks = new Map<string, FallingFolder[]>();
  for (const one of falls) {
    const { from, to } = one;
    const pair = JSON.stringify([from.project, from.path, to?.project, to?.path]);
    blocks.set(pair, [...(blocks.get(pair) ?? []), one]);
  }
  for (const folders of blocks.values()) {
    const { from, to } = folders[0]!;
    const stays = to?.project === from.project;
    page.says(
      stays ? "These folders stand in the list no more, and they stay with the project with which they were confirmed:"
      : to == null ? "It takes these folders out of what was confirmed, and as things stand now no rule answers in them after that:"
      : "It GIVES these folders to another project, whose rules answer in them from then on, also in one that is gone now once it is made again:",
    );
    page.lookedThrough(false, (own) => {
      folders.forEach((one) => own.words(one.folder));
      if (!stays) own.with("They were confirmed with this project, which they leave:", from.path);
      if (to == null) return;
      own.with("The rules of this project answer in them from then on:", to.path);
      if (!stays && to.path === from.path) own.says(`Both stand at one path, and they are two projects: the folders leave the one of the id ${from.project}, and go to the one of the id ${to.project}.`);
    });
  }
}

/** What a yes does, in the last lines that the person reads before they confirm: for each rule and each project,
 * what is so before the yes and is not after it, and the other way round. It is derived whole, from the two
 * states: every rule and every project that the confirmation does not hold as it stands now gets a line. A
 * rule stands by its number in the list above, and its name as every other text of a file. */
class LastLines {
  readonly yes: Yes = { begins: 0, more: 0, asks: 0, order: false, opens: false, falls: 0, changes: false };
  /** The projects in which a rule begins to answer. */
  readonly #answered = new Set<string>();
  readonly #page: Page;
  readonly #item: DeclaredRules;
  readonly #places: Places;
  readonly #now: Paths;
  readonly #names: readonly string[];

  constructor(page: Page, item: DeclaredRules, places: Places, now: Paths) {
    this.#page = page;
    this.#item = item;
    this.#places = places;
    this.#now = now;
    this.#names = [...item.rules.map((rule) => rule.says), ...item.gone].map((rule) => rule.rule);
  }

  says(): void {
    const { confirmed, rules, gone, projects, gone_projects } = this.#item;
    const page = this.#page;
    page.says("WHAT A YES DOES");
    const before = page.lines.length;
    if (confirmed == null) page.says("It is the first yes to standing rules here.");
    rules.forEach((rule, at) => this.#rule(at + 1, rule));
    gone.forEach((rule, at) => {
      const number = rules.length + at + 1;
      if (!answers(rule)) this.yes.asks += 1;
      this.#named(answers(rule) ? `It takes out rule ${number}, which is among the rules no more and answers nothing already:` : `It ENDS rule ${number}, which is among the rules no more and still asks you:`, rule);
    });
    const opened = this.#places.opened(this.#item);
    this.yes.opens = opened.length > 0;
    if (this.yes.opens) this.#projects("By that, a rule that answers already may answer for you what was kept from it until now, in these projects:", opened);
    const how = (id: string): string => (this.#answered.has(id) ? "begins" : opened.includes(id) ? "may" : "stays");
    const confirms = (says: string, as: string): void => this.#paths(says, projects.filter((one) => (one.new || one.was != null) && how(one.says.project) === as).map((one) => one.says.path));
    confirms("It confirms these projects as they are shown above, and a rule begins to answer in each:", "begins");
    confirms("It confirms these projects as they are shown above, in which a rule may answer more by what stands before this:", "may");
    confirms("It confirms these projects as they are shown above, and no rule begins to answer in a folder that is listed with one now:", "stays");
    this.#paths("It takes these projects out of what was confirmed. No rule answers in them now either:", gone_projects.map((one) => one.was.path));
    falling(page, this.#item.falls ?? []);
    this.yes.falls = this.#places.countOfFalls(this.#item);
    this.#paths("These folders were confirmed with a project, or beside one, and stand in the list no more. From a yes on, a rule that answers in the project to which one then belongs may answer in it too. Which project that is, the daemon does not say:", this.#places.fallsUnsaid(this.#item));
    this.yes.changes = page.lines.length > before;
    if (!this.yes.changes) page.says("It changes nothing: all of this was confirmed already.");
    this.#paths("After a yes, too, no rule answers in these projects or under them, since another file claims them:", projects.filter((one) => one.claimed_by != null).map((one) => one.says.path));
    page.says(
      "To take a yes back, take the rule out of its file: it then answers nothing at once, and it waits for a new yes if it is written again. For one project alone, confirm the rules again once the project does not stand in their list.",
    );
  }

  #paths(says: string, paths: readonly string[]): void {
    if (paths.length > 0) this.#page.says(says);
    paths.forEach((path) => this.#page.words(path));
  }

  /** Hive's own words, and under them the name of `rule`, with its file where another rule has that name. */
  #named(says: string, rule: SpelledRule): void {
    this.#page.with(says, rule.rule);
    if (this.#names.filter((name) => name === rule.rule).length > 1) this.#page.with("That is the one of this file:", rule.file);
  }

  #projects(says: string, ids: readonly string[]): void {
    this.#page.says(says);
    this.#places.inOrder(ids).forEach((id) => pathOf(this.#page, id, this.#now));
  }

  #rule(number: number, rule: DeclaredRule): void {
    const { says, was } = rule;
    if (answers(says)) this.#answering(number, rule);
    else if (!rule.in_force) this.#named(`It brings rule ${number} into force, which asks you:`, says);
    else if (rule.new || was != null) this.#named(`It confirms rule ${number}, which asks you already. From then on it asks until a later yes, also where its file loses it:`, says);
    if (was != null && !answers(was)) {
      this.yes.asks += 1;
      this.#named(`It ENDS what rule ${number} asked as it was confirmed, and leaves what it says now:`, says);
    }
    if (was != null && answers(was) && !answers(says)) this.#named(`It takes out what was confirmed of rule ${number}, which answered for you then and asks you now:`, says);
    if (rule.moved) {
      this.yes.order = true;
      this.#named(`It gives rule ${number} its new place in the order:`, says);
    }
  }

  #answering(number: number, rule: DeclaredRule): void {
    const { says } = rule;
    const [before, after] = [this.#places.ruleBefore(rule), this.#places.ruleAfter(rule)];
    const [more, less] = [gained(before, after), lost(before, after)];
    more.forEach((project) => this.#answered.add(project));
    if (more.length > 0 && before.size === 0) {
      this.yes.begins += 1;
      this.#named(`It lets rule ${number} ANSWER FOR YOU, which answers nothing now:`, says);
      if (this.#places.isEverywhere(says, after)) this.#page.says("It does so in every project in which it holds.");
      else if (says.holds_in.kind === "everywhere") this.#projects("It does so in every project of the list that has a folder here, but not in these, as each says above:", this.#places.leftOut(says, after));
      else this.#projects("It does so in these projects:", more);
    } else if (more.length > 0) {
      this.yes.more += 1;
      this.#named(`It lets rule ${number} answer for you in MORE PLACES than now:`, says);
      this.#projects("They are these projects, or folders of them:", more);
    }
    if (less.length > 0) {
      this.#named(`It ENDS a part of what rule ${number} answers for you now:`, says);
      this.#projects("It is these projects, or folders of them:", less);
    }
    const differs = rule.new || rule.was != null || rule.lapsed != null;
    if (more.length + less.length === 0 && differs) this.#named(after.size === 0 ? `It confirms rule ${number}, which has no place to answer in now:` : `It confirms what rule ${number} says now, in place of what it said:`, says);
  }
}
