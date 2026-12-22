// The views of the page that are no tab, found by their folders, and the way into one and back.
//
// A view has an address of its own, `/ui/<name>/<name within it>`, and no link among the tabs: it is
// opened from a place of a tab, as the conversation of a session from the card of an agent, and it
// leads back there. A block that builds one writes `ui/src/<name>/view.ts`, which exports `view`, and the
// shell finds it there with a glob import, as it finds the tabs ([`./tabs.ts`]). It is shown where the
// daemon serves every resource that it needs, and whatever opens it asks first whether it is
// (`Views.shows`), so that no link leads nowhere. An address that names a view that is not shown stands
// for the first tab, as one that names such a tab does.
//
// The way back is the address that the view was opened from, which the entry of the history keeps
// ([`./router.ts`]), so a reload keeps it. It leads there with the projects as they are chosen now, and
// where one view was opened from another, on from there.

import { type Component, computed, type ComputedRef, inject, type InjectionKey, type Ref } from "vue";

import type { ProjectId, Resource } from "../api/generated.ts";
import { type Address, toProjects, toWithin, write } from "./address.ts";
import type { Router } from "./router.ts";
import type { TabEntry } from "./tabs.ts";

/** What a view tells the shell. */
export interface ViewEntry {
  /** Its name in the address, `/ui/<name>`: the name of its folder. */
  name: string;
  /** Its title over the page. */
  title: string;
  /** The resources that the daemon serves before the view is shown. */
  needs: Resource[];
  /** Its component. */
  load: () => Promise<{ default: Component }>;
}

/** The views of the modules that a glob import found. A view whose name is not the name of its folder, or
 * is the name of a tab, is a mistake of a build, and throws. */
export function collectViews(modules: Record<string, { view: ViewEntry }>, tabs: readonly TabEntry[]): ViewEntry[] {
  return Object.entries(modules).map(([path, { view }]) => {
    const folder = path.split("/").at(-2);
    if (view.name !== folder) throw new Error(`the view of ${path} is named ${view.name}`);
    if (tabs.some((tab) => tab.name === view.name)) throw new Error(`a tab and a view are named ${view.name}`);
    return view;
  });
}

/** The ways into the views and back, which the shell gives every tab and every view. */
export interface Views {
  /** Whether the view of this name is shown: it is built, and the daemon serves what it needs. */
  shows(name: string): boolean;
  /** The address of a view at a place within it, for the link that opens it. */
  address(name: string, within: readonly string[]): string;
  /** Opens a view at a place within it, as a new entry of the history that keeps the address of now
   * as the way back. */
  open(name: string, within: readonly string[]): void;
  /** The address that the view was opened from, or `null` where it was opened from none, as by a
   * link of another page. */
  back: ComputedRef<string | null>;
  /** Goes where `back` leads, or to the first tab where it is `null`. */
  goBack(): void;
}

/** The ways into the views `shown` and back, over the address of the page. */
export function viewsOf(router: Router, chosen: Ref<ProjectId[] | null>, shown: Ref<readonly ViewEntry[]>): Views {
  const at = (name: string, within: readonly string[]): Address => toWithin({ tab: name, projects: chosen.value }, within);
  const from = computed(() => {
    const last = router.trail.value.at(-1);
    return last === undefined ? null : toProjects(last, chosen.value);
  });
  return {
    shows: (name) => shown.value.some((view) => view.name === name),
    address: (name, within) => write(at(name, within)),
    open: (name, within) => router.open(at(name, within)),
    back: computed(() => (from.value === null ? null : write(from.value))),
    goBack: () => router.back(from.value ?? { tab: null, projects: chosen.value }),
  };
}

/** The key under which the shell provides the ways into the views. */
export const VIEWS: InjectionKey<Views> = Symbol("views");

/** The ways into the views in a component under the shell, or `null` where a test draws it alone. */
export function useViews(): Views | null {
  return inject(VIEWS, null);
}
