// What this page knows of the declared standing rules: every member of the answer of
// `inbox.rules.declared`, each once, and the canonical form of what it shows.
//
// A person confirms the rules as a whole, so nothing may stand in the answer that the page did not
// show: a member, a kind or a word of a later revision, whichever part of the answer holds it. So the
// answer is held against its own shape, with no member more and none less ([`knows`]), and the form is
// built from the members one by one, in the order in which the contract writes them ([`formOf`]). A
// member that the contract gains is no part of either until the page shows it, and the answer that
// holds it then confirms nothing. One such member may stand there and say nothing: an empty list of what
// falls to another project ([`noneFalls`]).

import type { DeclaredRules, RuleDoes, RuleFolder, RuleProject, RuleReach, RuleRepository, SpelledRule } from "../../../../api/generated.ts";

/** The version of the canonical form that this page makes. */
export const VERSION = 2;

/** Whether a value has a shape. */
type Shape = (value: unknown) => boolean;

const text: Shape = (value) => typeof value === "string";
const flag: Shape = (value) => typeof value === "boolean";
const count: Shape = (value) => Number.isSafeInteger(value) && (value as number) >= 0;
const or = (shape: Shape): Shape => (value) => value === null || shape(value);
const list = (shape: Shape): Shape => (value) => Array.isArray(value) && value.every(shape);
const word = (...words: string[]): Shape => (value) => words.includes(value as string);

/** An object with these members and no other. */
function only(members: Record<string, Shape>): Shape {
  const names = Object.keys(members);
  return (value) => {
    if (typeof value !== "object" || value === null || Array.isArray(value)) return false;
    const held = value as Record<string, unknown>;
    return Object.keys(held).length === names.length && names.every((name) => Object.hasOwn(held, name) && members[name]!(held[name]));
  };
}

/** One of these kinds, each with its members. */
function kinds(of: Record<string, Record<string, Shape>>): Shape {
  const shapes = new Map(Object.entries(of).map(([kind, members]) => [kind, only({ kind: word(kind), ...members })]));
  return (value) => shapes.get((value as { kind?: string } | null)?.kind ?? "")?.(value) ?? false;
}

const consequences = list(word("publishes", "merges", "deletes"));
/** A class of tools: one that Hive has a word for, or that of a connector. */
const toolClass: Shape = (value) => word("read", "write", "execute", "network", "browser", "delegate")(value) || (text(value) && (value as string).startsWith("connector:"));

const repository = or(only({ common: text, checkout: text }));

const project = only({
  project: text,
  path: text,
  parent: or(text),
  folders: list(only({ node: or(text), folder: text, stands: flag, repository })),
  others: list(only({ folder: text, repository, project: text, path: text })),
});

const rule = only({
  rule: text,
  file: text,
  project: or(text),
  names: list(text),
  holds_in: kinds({ everywhere: {}, projects: { projects: list(text) } }),
  does: kinds({
    yes: { classes: list(toolClass), patterns: list(text), also: consequences },
    recommended: { kinds: list(text), after: count },
    ask: { classes: list(toolClass), patterns: list(text), consequences },
  }),
});

const answer = only({
  declared: or(text),
  version: count,
  confirmed: or(only({ event: text, at: text, rules: text })),
  refused: or(kinds({ too_long: { bytes: count, file: text }, not_passed: {}, unread: { files: list(text) } })),
  projects: list(only({ says: project, was: or(project), new: flag, claimed_by: or(text), not_loaded: or(text), hidden_signs: flag })),
  rules: list(
    only({
      says: rule,
      line: or(count),
      in_force: flag,
      lapsed: or(kinds({ taken_out: {}, changed: {}, project_left: { project: text, path: text }, asking_rule_went: { rule: text } })),
      was: or(rule),
      new: flag,
      moved: flag,
      hidden_signs: flag,
    }),
  ),
  gone_projects: list(only({ was: project, claimed_by: or(text), not_loaded: or(text) })),
  gone: list(rule),
});

/** `value` without its list `falls`, where that is empty. A later revision names there each folder that falls to
 * another project with the next confirmation, so an empty list says that none does, and there is nothing to
 * show of it. A list that names one stays, and so does whatever is no list: the page does not know those. */
function noneFalls(value: unknown): unknown {
  if (typeof value !== "object" || value === null) return value;
  const { falls, ...known } = value as Record<string, unknown>;
  return Array.isArray(falls) && falls.length === 0 ? known : value;
}

/** Whether this page knows every member of `item`, so that what it shows of it is the whole. */
export const knows: Shape = (item) => answer(noneFalls(item));

/** The order in which the form writes two texts: that of their characters, which is not that of the units of
 * a string where one of them needs two. */
function order(one: string, other: string): number {
  const [left, right] = [[...one], [...other]];
  for (const [at, sign] of left.entries()) {
    const by = sign.codePointAt(0)! - (right[at]?.codePointAt(0) ?? -1);
    if (by !== 0) return by;
  }
  return left.length - right.length;
}

/** Whether each of `all` stands before the next one, and none twice. */
const rises = (all: readonly string[]): boolean => all.every((one, at) => at === 0 || order(all[at - 1]!, one) < 0);

/** Whether two folders stand in the order of the form: the one of this node first. */
const follows = (one: RuleFolder, other: RuleFolder): boolean => {
  if (one.node !== other.node) return one.node == null || (other.node != null && order(one.node, other.node) < 0);
  return order(one.folder, other.folder) <= 0;
};

/** Whether the projects and the rules are in order, as the contract holds them (`SpelledRules::is_whole`),
 * which has to say no more and no less: every project that a rule names is there, each once, in the order
 * of the paths and under the one above it, no folder stands with two of them, and what stands beside one is
 * another one. */
export function isWhole(item: DeclaredRules): boolean {
  const [projects, rules] = [item.projects.map((one) => one.says), item.rules.map((one) => one.says)];
  const paths = new Map(projects.map((one) => [one.project, one.path]));
  const folders = projects.flatMap((one) => one.folders.map(({ node, folder }) => JSON.stringify([node ?? null, folder])));
  const isPlaced = ({ parent, path }: RuleProject): boolean => {
    const cut = path.lastIndexOf("/");
    return cut < 0 ? parent == null : parent != null && paths.get(parent) === path.slice(0, cut);
  };
  const isApart = ({ project, path, folders, others }: RuleProject): boolean =>
    rises(others.map((one) => one.folder)) && others.every((other) => (other.project !== project || other.path !== path) && !folders.some((own) => own.node == null && own.folder === other.folder));
  const isNamed = ({ project, names, holds_in }: SpelledRule): boolean => {
    const places = holds_in.kind === "projects" ? holds_in.projects.map((id) => paths.get(id)) : [];
    return (project == null || paths.has(project)) && rises(names) && places.every((path) => path !== undefined) && rises(places as string[]);
  };
  return (
    paths.size === projects.length &&
    new Set(folders).size === folders.length &&
    rises(projects.map((one) => one.path)) &&
    projects.every((one) => isPlaced(one) && isApart(one) && one.folders.every((folder, at) => at === 0 || follows(one.folders[at - 1]!, folder))) &&
    rules.every(isNamed)
  );
}

/** The canonical form of what `item` shows, as the contract writes it (`DeclaredRules.declared`). */
export function formOf(item: DeclaredRules): string {
  return JSON.stringify({
    form: "hive.standing_rules",
    version: VERSION,
    projects: item.projects.map(({ says }) => projectOf(says)),
    rules: item.rules.map(({ says }) => ruleOf(says)),
  });
}

const repositoryOf = (repository: RuleRepository | null | undefined) => (repository == null ? null : { common: repository.common, checkout: repository.checkout });

const projectOf = ({ project, path, parent, folders, others }: RuleProject) => ({
  project,
  path,
  parent,
  folders: folders.map(({ node, folder, stands, repository }) => ({
    node,
    folder,
    stands,
    repository: repositoryOf(repository),
  })),
  others: others.map(({ folder, repository, project, path }) => ({ folder, repository: repositoryOf(repository), project, path })),
});

const ruleOf = ({ rule, file, project, names, holds_in, does }: SpelledRule) => ({ rule, file, project, names, holds_in: reachOf(holds_in), does: doesOf(does) });

const reachOf = (reach: RuleReach) => (reach.kind === "projects" ? { kind: reach.kind, projects: reach.projects } : { kind: reach.kind });

function doesOf(does: RuleDoes) {
  switch (does.kind) {
    case "yes":
      return { kind: does.kind, classes: does.classes, patterns: does.patterns, also: does.also };
    case "recommended":
      return { kind: does.kind, kinds: does.kinds, after: does.after };
    case "ask":
      return { kind: does.kind, classes: does.classes, patterns: does.patterns, consequences: does.consequences };
    default:
      return { kind: does.kind };
  }
}

/** The hash of `form`, by which it is confirmed. */
export async function hashOf(form: string): Promise<string> {
  const hash = await crypto.subtle.digest("SHA-256", new TextEncoder().encode(form));
  return `sha256:${[...new Uint8Array(hash)].map((byte) => byte.toString(16).padStart(2, "0")).join("")}`;
}
