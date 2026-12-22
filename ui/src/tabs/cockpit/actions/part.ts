// The parts of B38 in the Cockpit: stop and pause beside each session of Needs you and beside each
// agent of a run that has a live session, and at the foot of both panels what became of them
// (`../parts.ts` finds them by their folder).

import { defineComponent, h } from "vue";

import type { CockpitPart, PanelName } from "../parts.ts";
import Actions from "./Actions.vue";
import Became from "./Became.vue";

const became = (panel: PanelName) => defineComponent({ setup: () => () => h(Became, { panel }) });

export const part: CockpitPart[] = [
  { name: "actions/needs", panel: "needs", place: "row", component: Actions },
  { name: "actions/needs-became", panel: "needs", place: "foot", component: became("needs") },
  { name: "actions/runs", panel: "runs", place: "agent", component: Actions },
  { name: "actions/runs-became", panel: "runs", place: "foot", component: became("runs") },
];
