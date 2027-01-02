// The parts of B38 in the Cockpit: the answer to each item of Needs you and putting it aside, stop and pause beside
// each session of Needs you and beside each agent of a run that has a live session, at the foot of both panels what
// became of them, at the foot of Runs the way to a new session, at the foot of Spend the budgets, and at the foot of Needs you
// the standing rules that wait for a yes (`../parts.ts` finds them by their folder).

import { defineComponent, h } from "vue";

import type { CockpitPart, PanelName } from "../parts.ts";
import Actions from "./Actions.vue";
import Became from "./Became.vue";
import Budgets from "./budget/Budgets.vue";
import New from "./launch/New.vue";
import Needs from "./Needs.vue";
import Rules from "./rules/Rules.vue";

const became = (panel: PanelName) => defineComponent({ setup: () => () => h(Became, { panel }) });

export const part: CockpitPart[] = [
  { name: "actions/needs", panel: "needs", place: "row", component: Needs },
  { name: "actions/needs-became", panel: "needs", place: "foot", component: became("needs") },
  { name: "actions/rules", panel: "needs", place: "foot", component: Rules },
  { name: "actions/runs", panel: "runs", place: "agent", component: Actions },
  { name: "actions/runs-became", panel: "runs", place: "foot", component: became("runs") },
  { name: "actions/launch", panel: "runs", place: "foot", component: New },
  { name: "actions/budget", panel: "spend", place: "foot", component: Budgets },
];
