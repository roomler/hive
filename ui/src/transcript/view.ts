// The view of the conversation of a session, as the shell finds it (`../shell/views.ts`), at
// `/ui/transcript/<session>`, and that of an in-session worker at `/ui/transcript/<session>/<agent>`.

import type { ViewEntry } from "../shell/views.ts";

export const view: ViewEntry = {
  name: "transcript",
  title: "Conversation",
  needs: ["transcripts", "sessions", "runs", "events"],
  load: () => import("./View.vue"),
};
