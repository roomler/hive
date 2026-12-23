// The tabs of the page, found by their folders.
//
// A block that builds a tab writes `ui/src/tabs/<name>/tab.ts`, which exports `tab`, and the shell
// finds it there with a glob import: no file of the shell names a tab, so a block writes into its
// own folder only. A tab appears when its folder is there and the daemon serves every resource
// that it needs, and nothing empty is shown: a tab that is not built is not drawn, not even as a
// link that leads nowhere. The component of a tab is a chunk of its own, loaded when the tab is
// first shown. The glob import stands in [`./Shell.vue`], which Vite alone reads, so that this
// module runs under the test runner of Node as well.

import type { Component } from "vue";

import type { Resource } from "../api/generated.ts";

/** What a tab tells the shell. */
export interface TabEntry {
  /** Its name in the address, `/ui/<name>`: the name of its folder. */
  name: string;
  /** The text of its link. */
  title: string;
  /** Its place among the tabs, the least first: the Cockpit is 1. */
  order: number;
  /** The resources that the daemon serves before the tab is shown. */
  needs: Resource[];
  /** Its component. */
  load: () => Promise<{ default: Component }>;
}

/** The tabs of the modules that a glob import found, by their order. A tab whose name is not the
 * name of its folder, and two tabs of one order, are mistakes of a build, and throw. */
export function collect(modules: Record<string, { tab: TabEntry }>): TabEntry[] {
  const tabs = Object.entries(modules).map(([path, module]) => {
    const folder = path.split("/").at(-2);
    if (module.tab.name !== folder) throw new Error(`the tab of ${path} is named ${module.tab.name}`);
    return module.tab;
  });
  tabs.sort((a, b) => a.order - b.order);
  for (let i = 1; i < tabs.length; i += 1) {
    if (tabs[i]!.order === tabs[i - 1]!.order) throw new Error(`two tabs stand at ${tabs[i]!.order}`);
  }
  return tabs;
}

/** The tabs, or the views, that the daemon serves every resource of. */
export function shown<E extends { needs: Resource[] }>(tabs: readonly E[], serves: readonly Resource[]): E[] {
  return tabs.filter((tab) => tab.needs.every((resource) => serves.includes(resource)));
}
