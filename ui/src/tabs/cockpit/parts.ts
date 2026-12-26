// The parts that other blocks add to the Cockpit, found by their folders as the shell finds the
// tabs: B38 writes `actions/part.ts`, B50 `launch/part.ts`, and no file of the Cockpit names them.
// A part is drawn in the place of a panel that it names, with the id of the row it stands beside, or,
// beside an agent of a run, with the id of the agent's live session, or of its last one where the part
// says so.

import type { Component } from "vue";

/** A panel of the Cockpit. */
export type PanelName = "needs" | "runs" | "limits" | "spend" | "cache";

/** What a part tells the Cockpit. */
export interface CockpitPart {
  /** The name of its folder, or, for one part of several of a folder, that name, a `/` and a name of
   * its own, as `actions/runs`: no folder holds a `/` in its name, so no two folders clash. */
  name: string;
  /** The panel that it stands in. */
  panel: PanelName;
  /** Beside each row, given the row's `id`, and in Needs you the `id` of the session that waits and
   * the `item` of the inbox with its `state` as the API gives it, and with `went`, the word for how far its
   * answer came, by which a part leaves out what an item that waits no more does not take
   * (`takesAnswer` of `./model/went.ts`), each `null` where the row has none, and the `id` also where
   * the session of an item ended, the `worker` where an in-session worker asked in that session, with the `name` of the agent, the `run` and the `node` as below; in Runs beside each agent that has
   * a live session of its own, and beside no other agent, so that what a part does reaches no other
   * agent's session; or once at the foot of the panel. A part beside an agent is given the `id` of that session, and the
   * `number` and the `name` of the agent as the page shows them, which its buttons say in their
   * accessible names (`Stop #3 lead-legend`), and the `run` with the path of its project and the
   * `node`, `null` where the installation has no other, which a question names before it acts on the
   * session. It stands for that session alone: where the agent goes
   * on in another one, the part is drawn afresh. */
  place: "row" | "agent" | "foot";
  /** Of a part beside an agent: whether it stands beside one whose last session ended as well, given the
   * `id` of that session and when it `ended`, as the page writes a time. A part that acts on a session
   * leaves it out: nothing acts on one that is gone. */
  ended?: boolean;
  /** What is drawn, with one element at its root. The panel marks that element with `data-part`, by
   * which the flows of the Cockpit leave the parts out of the page that they hold. So each folder
   * of a part has flows of its own, `ui/tests/<folder>/ends/`. */
  component: Component;
}

/** What `part.ts` of a folder gives: its part, or its parts where it stands in more than one panel. */
export interface PartModule {
  part: CockpitPart | CockpitPart[];
}

/** The parts of the modules that a glob import found, in the order of the names of their folders, and
 * the parts of one folder in the order in which it gives them. A part named after another folder, and
 * two parts of one name, are mistakes of a build. */
export function collect(modules: Record<string, PartModule>): CockpitPart[] {
  const folders = Object.entries(modules)
    .map(([path, module]) => ({ path, folder: path.split("/").at(-2) ?? "", parts: [module.part].flat() }))
    .sort((a, b) => (a.folder < b.folder ? -1 : a.folder > b.folder ? 1 : 0));
  const names = new Set<string>();
  for (const { path, folder, parts } of folders) {
    for (const { name } of parts) {
      if (name !== folder && !(name.startsWith(`${folder}/`) && name.length > folder.length + 1)) throw new Error(`the part of ${path} is named ${name}`);
      if (names.has(name)) throw new Error(`two parts are named ${name}`);
      names.add(name);
    }
  }
  return folders.flatMap(({ parts }) => parts);
}

/** Every part that is built. */
export const PARTS: CockpitPart[] = collect(import.meta.glob<PartModule>("./*/part.ts", { eager: true }));
