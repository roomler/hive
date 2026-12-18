// The cards that are not agents: plan, script, gate, wait and analysis, which B50 adds, each in a
// folder of its own under `./cards/`, which is B50's. A folder holds `card.ts`, which exports
// `kind`, and the graph finds it by a glob import, which stands in [`./Graph.vue`] since Vite alone
// reads it: no file of the graph names a kind, so the block that adds one writes into its own
// folder only, as the shell finds the tabs (B17).
//
// A kind loads its own cards of one run, through the client of the API, at every load of the tree
// and with the same marks. Its cards stand in the tree beside the agents: under the agent that
// they belong to, or under the run, among their siblings by their time. Each is drawn in the box
// of an agent card, so that the layout of the tree does not know the kinds, and find searches the
// words that a card gives.

import type { Component } from "vue";

import type { Api } from "../../api/client.ts";
import type { AgentId, RunId } from "../../api/generated.ts";

/** One card of another kind, in the tree of one run. */
export interface OtherCard {
  /** Its id within the run, which no agent bears: the kind's name, a colon, and its own id. */
  id: string;
  /** The name of its kind. */
  kind: string;
  /** The agent that it stands under, or `null` for the run. */
  parent: AgentId | null;
  /** Its start, which orders it among its siblings. */
  at: string;
  /** Whether it has ended, which the folding of a finished subtree reads. */
  ended: boolean;
  /** The words that it shows, which find searches and the picture of a run holds. */
  words: string[];
  /** What its component draws. */
  data: unknown;
}

/** A kind of card, as a block tells the graph. */
export interface CardKind {
  /** The name of its folder. */
  name: string;
  /** Its cards of one run, through the client of the API. */
  load(api: Api, run: RunId, signal?: AbortSignal): Promise<OtherCard[]>;
  /** Its component, which takes `{ card: OtherCard }` and draws the card's body under its title.
   * It draws no control of its own: the title, which the graph draws, opens the card, and the tree
   * holds the card's one stop of the Tab key. */
  component: Component;
}

/** The kinds of the modules that a glob import found, in the order of their names. A kind whose
 * name is not the name of its folder, and two kinds of one name, are mistakes of a build, and
 * throw. */
export function collect(modules: Record<string, { kind: CardKind }>): CardKind[] {
  const kinds = Object.entries(modules).map(([path, module]) => {
    const folder = path.split("/").at(-2);
    if (module.kind.name !== folder) throw new Error(`the kind of ${path} is named ${module.kind.name}`);
    return module.kind;
  });
  kinds.sort((a, b) => (a.name < b.name ? -1 : a.name > b.name ? 1 : 0));
  for (let i = 1; i < kinds.length; i += 1) {
    if (kinds[i]!.name === kinds[i - 1]!.name) throw new Error(`two kinds are named ${kinds[i]!.name}`);
  }
  return kinds;
}
