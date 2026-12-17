// The Execution graph tab, as the shell finds it ([`../../shell/tabs.ts`]): one run as a tree of
// cards, live, at `/ui/graph/<run>`, and a card open beside it at `/ui/graph/<run>/<card>`.

import type { TabEntry } from "../../shell/tabs.ts";

export const tab: TabEntry = {
  name: "graph",
  title: "Execution graph",
  order: 2,
  needs: ["runs", "agents", "sessions", "events", "nodes", "accounts"],
  load: () => import("./Graph.vue"),
};
