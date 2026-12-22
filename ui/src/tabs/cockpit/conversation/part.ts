// The link to the conversation of a session, beside each session that needs the person and beside each
// agent of a run that has a live session (`../parts.ts` finds the two by their folder). A row that names
// no live session has none: the graph opens the conversation of a session that ended.

import type { CockpitPart } from "../parts.ts";
import Conversation from "./Conversation.vue";

export const part: CockpitPart[] = [
  { name: "conversation/needs", panel: "needs", place: "row", component: Conversation },
  { name: "conversation/runs", panel: "runs", place: "agent", component: Conversation },
];
