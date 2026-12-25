// What the person does in the conversation of a session, which the view of the conversation finds by this folder
// (`ui/src/transcript/parts.ts`): the prompts that are on their way, after its last line, and the field in its foot.

import type { TalkPart } from "../../../../transcript/parts.ts";
import Field from "./Field.vue";
import OnTheWay from "./OnTheWay.vue";

export const parts: TalkPart[] = [
  { name: "talk/on-the-way", place: "after", component: OnTheWay },
  { name: "talk/field", place: "foot", component: Field },
];
