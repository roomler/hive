// The Cockpit tab, as the shell finds it ([`../../shell/tabs.ts`]).

import type { TabEntry } from "../../shell/tabs.ts";

export const tab: TabEntry = {
  name: "cockpit",
  title: "Cockpit",
  order: 1,
  needs: ["installation", "projects", "nodes", "runs", "sessions", "accounts", "cost", "events"],
  load: () => import("./Cockpit.vue"),
};
