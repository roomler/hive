// The parts that other blocks add to the Cockpit, found by their folders as the shell finds the
// tabs: B38 writes `actions/part.ts`, B50 `launch/part.ts`, and no file of the Cockpit names them.
// A part is drawn in the place of a panel that it names, with the id of the row it stands beside.

import type { Component } from "vue";

/** A panel of the Cockpit. */
export type PanelName = "needs" | "runs" | "limits" | "spend" | "cache";

/** What a part tells the Cockpit. */
export interface CockpitPart {
  /** The name of its folder. */
  name: string;
  /** The panel that it stands in. */
  panel: PanelName;
  /** Beside each row, given the row's `id`, or once at the foot of the panel. */
  place: "row" | "foot";
  component: Component;
}

/** The parts of the modules that a glob import found, in the order of their names. */
export function collect(modules: Record<string, { part: CockpitPart }>): CockpitPart[] {
  return Object.values(modules)
    .map((module) => module.part)
    .sort((a, b) => (a.name < b.name ? -1 : a.name > b.name ? 1 : 0));
}

/** Every part that is built. */
export const PARTS: CockpitPart[] = collect(import.meta.glob<{ part: CockpitPart }>("./*/part.ts", { eager: true }));
