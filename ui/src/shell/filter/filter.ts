// The project filter: a set of projects, each standing for its subtree, that narrows every panel
// of every tab. It is part of the address ([`../address.ts`]) and holds across the tabs, a reload
// and a bookmark, and going back restores the choice before. It narrows the view and not the
// rules: limits stay whole, and the share of the chosen projects is marked beside them. The server
// expands a parent into its subtree and names the expanded set in `narrowed`; the page expands the
// tree only to show which projects a choice holds.
//
// An id that the tree does not hold is left out of the choice, and the status line says so. It names
// the id only where it has the form of one, since any page may write the address (`isId`). An
// opening by a code that names no project takes the choice that the page had last (D4), and the
// head names the projects shown, so that a narrowed view is never taken for the whole.

import type { ProjectId, ProjectView } from "../../api/generated.ts";
import { isId } from "../address.ts";

/** The ids of the address split into those that the tree holds and those that it does not. */
export function known(chosen: ProjectId[], tree: ProjectView[]): { kept: ProjectId[]; gone: ProjectId[] } {
  const ids = new Set(tree.map((view) => view.project.id));
  return { kept: chosen.filter((id) => ids.has(id)), gone: chosen.filter((id) => !ids.has(id)) };
}

/** Every project that a choice holds: each chosen one and every project below it. */
export function expand(chosen: ProjectId[], tree: ProjectView[]): Set<ProjectId> {
  const children = new Map<ProjectId, ProjectId[]>();
  for (const view of tree) {
    const parent = view.project.parent ?? null;
    if (parent !== null) children.set(parent, [...(children.get(parent) ?? []), view.project.id]);
  }
  const held = new Set<ProjectId>();
  const walk = (id: ProjectId) => {
    if (held.has(id)) return;
    held.add(id);
    for (const child of children.get(id) ?? []) walk(child);
  };
  chosen.forEach(walk);
  return held;
}

/** A choice with what another chosen project holds already taken out: each project once, and none
 * below another. */
function fewest(chosen: ProjectId[], tree: ProjectView[]): ProjectId[] {
  const once = [...new Set(chosen)];
  return once.filter((id) => !expand(once.filter((other) => other !== id), tree).has(id));
}

/** A choice with a project added or taken away. A project below a chosen one is held already, so
 * choosing it changes nothing; taking a parent away takes its subtree with it. */
export function toggle(chosen: ProjectId[] | null, id: ProjectId, tree: ProjectView[]): ProjectId[] | null {
  const now = chosen ?? [];
  const next = now.includes(id) ? now.filter((other) => other !== id) : [...now, id];
  const kept = fewest(next, tree);
  return kept.length === 0 ? null : kept;
}

/** The words of the head for a choice: `projects: all`, or the paths of the chosen ones. */
export function words(chosen: ProjectId[] | null, tree: ProjectView[]): string {
  if (chosen === null) return "projects: all";
  const paths = chosen.map((id) => tree.find((view) => view.project.id === id)?.path ?? (isId(id) ? id : "an unknown project"));
  return `projects: ${paths.join(", ")}`;
}

/** The choice that the page shows, and what the status line says of it. */
export interface Settled {
  /** The chosen projects, or `null` for every project. */
  chosen: ProjectId[] | null;
  /** The ids that the tree does not hold, left out. */
  gone: string[];
  /** Whether the choice is the one that the page had last, which an opening took. */
  restored: boolean;
}

/** The choice of an address: the ids that it names, each once and none below another, and the
 * ids that the tree does not hold left out. An opening by a code whose address names no project
 * takes `last`, the choice that the page had last, as far as the tree holds it. */
export function settle(asked: ProjectId[] | null, last: ProjectId[] | null, opening: boolean, tree: ProjectView[]): Settled {
  const restored = opening && asked === null && last !== null && last.length > 0;
  const ids = restored ? last : (asked ?? []);
  const { kept, gone } = known(ids, tree);
  const chosen = fewest(kept, tree);
  // What the page had last and the tree no longer holds is no fault of the address.
  return { chosen: chosen.length === 0 ? null : chosen, gone: restored ? [] : gone, restored: restored && chosen.length > 0 };
}

/** What the status line says of a choice that was settled, or nothing. */
export function notice(settled: Settled, tree: ProjectView[]): string {
  if (settled.gone.length > 0) {
    const them = settled.gone.length === 1 ? "a project that this installation does not hold" : "projects that this installation does not hold";
    const ids = settled.gone.filter(isId);
    const others = settled.gone.length - ids.length;
    const named = ids.length === 0 ? "" : `: ${ids.join(", ")}${others === 0 ? "" : `, and ${others} not in the form of an id`}`;
    return `The address named ${them}, left out of the choice${named}`;
  }
  if (settled.restored) return `Opened with the projects that this page chose last, ${words(settled.chosen, tree)}`;
  return "";
}

/** The choice that the page keeps for its next opening, as a text, or `null` for every project. */
export function kept(chosen: ProjectId[] | null): string | null {
  return chosen === null ? null : JSON.stringify(chosen);
}

/** The choice that the page kept, or `null` where it kept none or what it kept does not read. */
export function readKept(text: string | null): ProjectId[] | null {
  if (text === null) return null;
  try {
    const value: unknown = JSON.parse(text);
    return Array.isArray(value) && value.length > 0 && value.every((id) => typeof id === "string" && id !== "") ? (value as ProjectId[]) : null;
  } catch {
    return null;
  }
}
