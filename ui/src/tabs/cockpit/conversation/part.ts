// The link to the conversation of a session, beside each session that needs the person and beside each
// agent of a run that has a session of its own, the live one or the last that ended (`../parts.ts` finds the
// two by their folder).

import type { CockpitPart } from "../parts.ts";
import Conversation from "./Conversation.vue";

export const part: CockpitPart[] = [
  { name: "conversation/needs", panel: "needs", place: "row", component: Conversation },
  { name: "conversation/runs", panel: "runs", place: "agent", ended: true, component: Conversation },
];
