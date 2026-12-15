import assert from "node:assert/strict";
import { test } from "node:test";

import type { AgentView } from "../../src/api/generated.ts";
import { branches } from "../../src/tabs/cockpit/model/page.ts";

function agent(id: string, parent: string | null): AgentView {
  return { agent: { id, parent, name: id, hosting: "own_session", run: "r" } } as unknown as AgentView;
}

test("the branches of a tree follow its parents, as hive tree draws them", () => {
  const tree = [agent("c", null), agent("d1", "c"), agent("d2", "c"), agent("w", "d2"), agent("r", "c")];
  assert.deepEqual(branches(tree), ["", "|- ", "|- ", "|  `- ", "`- "]);
});
