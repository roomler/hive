// Where a rule that answers does so, before a yes and after it: in which projects, and in which of their
// folders (`crates/hive-tui/src/actions/rules/places.rs`, whose words the page says).
//
// Before a yes a rule answers in a folder where the confirmation in force holds the rule, the project and
// the folder, where that project and each above it stand at the place at which they were confirmed, and
// where nothing stops them. After it the rule answers in each folder that stands and that is confirmed
// with it, but in no project that a file from elsewhere claims, nor in one under that. A folder of another
// node counts for nothing. Where an answer leaves something open, what a rule answers now is the less and
// what it answers after a yes is the more, so nothing that a yes brings is left unsaid.

import type { DeclaredProject, DeclaredRule, DeclaredRules, RuleFolder, RuleProject, SpelledRule } from "../../../../api/generated.ts";

/** The folders in which a rule answers, by their projects. A project without one is not in it. */
export type Answers = ReadonlyMap<string, readonly RuleFolder[]>;

/** Whether a rule answers for the person. What this page does not know counts as one that does. */
export const answers = (rule: SpelledRule): boolean => rule.does.kind !== "ask";

/** Whether a rule can answer in `folder`: one of this node that stands. */
const isHere = ({ node, stands }: RuleFolder): boolean => node == null && stands;

/** Whether two folders are the same, with the places in the other worktrees that count with them. */
const same = (one: RuleFolder, other: RuleFolder): boolean =>
  one.folder === other.folder && one.repository?.common === other.repository?.common && one.repository?.checkout === other.repository?.checkout;

/** The folders of this node that the form names with a project: its own, and those beside it. */
const named = ({ folders, others }: RuleProject): string[] => [...folders.filter((one) => one.node == null), ...others].map((one) => one.folder);

/** How the projects stood in the confirmation in force, and how they stand now. */
export class Places {
  readonly #then: ReadonlyMap<string, RuleProject>;
  readonly #now: ReadonlyMap<string, DeclaredProject>;
  /** The projects of the list, in its order. */
  readonly #order: readonly string[];

  constructor({ projects, gone_projects }: DeclaredRules) {
    const stood = projects.filter((one) => !one.new).map((one) => one.was ?? one.says);
    this.#then = new Map([...stood, ...gone_projects.map((one) => one.was)].map((one) => [one.project, one]));
    this.#now = new Map(projects.map((one) => [one.says.project, one]));
    this.#order = projects.map((one) => one.says.project);
  }

  /** The folders of `project` in which a rule that was confirmed for it answers now. */
  before(project: string): RuleFolder[] {
    const met = new Set<string>();
    for (let next: string | null = project; next != null; ) {
      const was: RuleProject | undefined = this.#then.get(next);
      const now = this.#now.get(next);
      if (was === undefined || now === undefined || met.has(next)) return [];
      const stays = was.path === now.says.path && (was.parent ?? null) === (now.says.parent ?? null);
      if (!stays || now.claimed_by != null || now.not_loaded != null) return [];
      met.add(next);
      next = was.parent ?? null;
    }
    const stand = this.#now.get(project)!.says.folders.filter(isHere);
    return this.#then.get(project)!.folders.filter((one) => isHere(one) && stand.some((other) => other.folder === one.folder));
  }

  /** The folders of `project` in which a rule that holds in it answers after a yes. */
  after(project: string): RuleFolder[] {
    return this.isClaimed(project) ? [] : (this.#now.get(project)?.says.folders.filter(isHere) ?? []);
  }

  /** Whether a file from elsewhere claims `project` or one above it. */
  isClaimed(project: string): boolean {
    const met = new Set<string>();
    for (let now = this.#now.get(project); now !== undefined && !met.has(now.says.project); now = this.#now.get(now.says.parent ?? "")) {
      if (now.claimed_by != null) return true;
      met.add(now.says.project);
    }
    return false;
  }

  /** Where `rule` answers now. */
  ruleBefore(rule: DeclaredRule): Answers {
    const confirmed = rule.was ?? rule.says;
    if (!rule.in_force || rule.new || rule.lapsed != null || !answers(rule.says) || !answers(confirmed)) return new Map();
    return gathered(reach(confirmed, [...this.#then.keys()]), (project) => this.before(project));
  }

  /** Where `rule` answers after a yes. */
  ruleAfter(rule: DeclaredRule): Answers {
    return answers(rule.says) ? gathered(this.reachNow(rule.says), (project) => this.after(project)) : new Map();
  }

  /** The projects of the list in which `rule` holds. */
  reachNow(rule: SpelledRule): string[] {
    return reach(rule, [...this.#order]);
  }

  /** The projects `ids` in the order of the list, and those after it that it does not hold. */
  inOrder(ids: readonly string[]): string[] {
    return [...this.#order.filter((id) => ids.includes(id)), ...ids.filter((id) => !this.#now.has(id))];
  }

  /** The projects in which `rule` holds and does not answer, where it answers in those of `held`. One that
   * has no folder of this node and that nothing stops counts for none. */
  leftOut(rule: SpelledRule, held: Answers): string[] {
    const hasNone = (id: string): boolean => this.#now.get(id)?.says.folders.every((folder) => folder.node != null) === true && !this.isClaimed(id);
    return this.reachNow(rule).filter((id) => !held.has(id) && !hasNone(id));
  }

  /** Whether `rule` answers in each project in which it holds and that has a folder of this node, where it
   * answers in those of `held`. */
  isEverywhere(rule: SpelledRule, held: Answers): boolean {
    return this.leftOut(rule, held).length === 0;
  }

  /** The projects in which a rule that answers there before a yes and after it may answer more by it, though no
   * place of it changes: those in which an asking rule that was confirmed goes or says something else, and
   * those in which a rule holds that gets another place in the order. */
  opened({ rules, gone }: DeclaredRules): string[] {
    const ends = [...gone, ...rules.flatMap((rule) => (rule.was == null ? [] : [rule.was]))].filter((rule) => !answers(rule));
    const touched = new Set([...ends.flatMap((rule) => reach(rule, [...this.#then.keys()])), ...rules.filter((rule) => rule.moved).flatMap((rule) => this.reachNow(rule.says))]);
    const answered = new Set(
      rules.flatMap((rule) => {
        const after = this.ruleAfter(rule);
        return [...this.ruleBefore(rule).keys()].filter((id) => after.has(id));
      }),
    );
    return this.#order.filter((id) => touched.has(id) && answered.has(id));
  }

  /** The folders of this node that the confirmation in force names, of a project or beside one, and that the list
   * names nowhere now, where a rule answers after a yes. Until the yes no rule of another project answers in one.
   * From then on a rule of the project to which it then belongs may answer: the one around it, the one of its place
   * in the repository, or the one that its own file says. Which one that is the page cannot tell from the paths. So
   * each one is given, and none of these projects is named. */
  falls({ projects, rules, gone_projects }: DeclaredRules): string[] {
    if (!rules.some((rule) => this.ruleAfter(rule).size > 0)) return [];
    const now = new Set(projects.flatMap((one) => named(one.says)));
    const then = [...this.#order, ...gone_projects.map((one) => one.was.project)].flatMap((id) => this.#confirmed(id));
    return [...new Set(then.filter((folder) => !now.has(folder)))];
  }

  /** Those of `falls` of which the daemon does not say to which project they fall (`DeclaredRules.falls`). */
  fallsUnsaid(item: DeclaredRules): string[] {
    const said = new Set((item.falls ?? []).map((one) => one.folder));
    return this.falls(item).filter((folder) => !said.has(folder));
  }

  /** Those of `falls` in which a rule may answer after a yes: not one of which the daemon says that none does. */
  openedByFalls(item: DeclaredRules): string[] {
    const isClosed = (folder: string): boolean => {
      const said = (item.falls ?? []).filter((one) => one.folder === folder);
      return said.length > 0 && said.every((one) => one.to == null);
    };
    return this.falls(item).filter((folder) => !isClosed(folder));
  }

  /** How many folders a yes takes out of what was confirmed, those that the daemon names and the others, or none
   * where no rule answers in any of them then. */
  countOfFalls(item: DeclaredRules): number {
    const said = item.falls ?? [];
    const opens = said.some((one) => one.to != null) || this.fallsUnsaid(item).length > 0;
    return opens ? new Set([...said.map((one) => one.folder), ...this.falls(item)]).size : 0;
  }

  /** Whether one of the folders `falls` was confirmed with `project`. */
  isOf(project: string, falls: readonly string[]): boolean {
    return this.#confirmed(project).some((folder) => falls.includes(folder));
  }

  #confirmed(project: string): string[] {
    const then = this.#then.get(project);
    return then === undefined ? [] : named(then);
  }

  /** Whether `project` is one in which nothing can be asked here, and stands as it was confirmed: it has no
   * folder of this node that stands, and nothing of it differs or is stopped. */
  isEmpty(project: string): boolean {
    const now = this.#now.get(project);
    return now !== undefined && !now.new && now.was == null && now.not_loaded == null && !this.isClaimed(project) && !now.says.folders.some(isHere);
  }
}

/** The projects in which `rule` holds, of the projects `all`. */
const reach = ({ holds_in }: SpelledRule, all: string[]): string[] => (holds_in.kind === "projects" ? holds_in.projects : all);

const gathered = (projects: readonly string[], of: (project: string) => RuleFolder[]): Answers => new Map(projects.map((id) => [id, of(id)] as const).filter(([, folders]) => folders.length > 0));

/** The projects of `after` in which a rule answers in a folder in which it does not by `before`. */
export const gained = (before: Answers, after: Answers): string[] =>
  [...after].filter(([id, folders]) => folders.some((folder) => !(before.get(id) ?? []).some((one) => same(one, folder)))).map(([id]) => id);

/** The projects of `before` in which a rule answers in a folder in which it does not by `after`. */
export const lost = (before: Answers, after: Answers): string[] =>
  [...before].filter(([id, folders]) => folders.some((folder) => !(after.get(id) ?? []).some((one) => one.folder === folder.folder))).map(([id]) => id);

/** Whether a rule answers in a folder of `after` in which it does not in one of `before`. */
export const isMore = (before: readonly RuleFolder[], after: readonly RuleFolder[]): boolean => after.some((folder) => !before.some((one) => same(one, folder)));
