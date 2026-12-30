// What the person does in the conversation of a session, which the view of the conversation finds by this folder
// (`ui/src/transcript/parts.ts`): the prompts that are on their way and what the session asks, after its last line, and
// in its foot what a launch from this page became and the field.

import type { TalkPart } from "../../../../transcript/parts.ts";
import Asks from "./Asks.vue";
import Field from "./Field.vue";
import Launched from "./Launched.vue";
import OnTheWay from "./OnTheWay.vue";

export const parts: TalkPart[] = [
  { name: "talk/on-the-way", place: "after", component: OnTheWay },
  { name: "talk/asks", place: "after", component: Asks },
  { name: "talk/launched", place: "foot", component: Launched },
  { name: "talk/field", place: "foot", component: Field },
];
