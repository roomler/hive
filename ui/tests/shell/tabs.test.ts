// The tabs of the page: found by their folders, each once, in their order, and shown only where
// the daemon serves every resource that a tab needs, so that nothing empty is drawn.

import assert from "node:assert/strict";
import { test } from "node:test";

import type { Resource } from "../../src/api/generated.ts";
import { collect, shown, type TabEntry } from "../../src/shell/tabs.ts";

function entry(name: string, order: number, needs: Resource[]): TabEntry {
  return { name, title: name, order, needs, load: () => Promise.reject(new Error("not drawn in this test")) };
}

test("the tabs of the folders stand in their order", () => {
  const tabs = collect({
    "../tabs/graph/tab.ts": { tab: entry("graph", 2, ["runs"]) },
    "../tabs/cockpit/tab.ts": { tab: entry("cockpit", 1, ["runs"]) },
    "../tabs/knowledge/tab.ts": { tab: entry("knowledge", 4, ["search"]) },
  });
  assert.deepEqual(tabs.map((tab) => tab.name), ["cockpit", "graph", "knowledge"]);
});

test("a tab named otherwise than its folder, and two tabs of one order, are mistakes of a build", () => {
  assert.throws(() => collect({ "../tabs/graph/tab.ts": { tab: entry("cockpit", 1, []) } }), /is named cockpit/);
  assert.throws(
    () => collect({ "../tabs/a/tab.ts": { tab: entry("a", 3, []) }, "../tabs/b/tab.ts": { tab: entry("b", 3, []) } }),
    /two tabs stand at 3/,
  );
});

test("a tab is shown only where the daemon serves every resource that it needs", () => {
  const tabs = [entry("cockpit", 1, ["runs", "cost"]), entry("graph", 2, ["runs"]), entry("knowledge", 4, ["search"])];
  assert.deepEqual(shown(tabs, ["runs", "cost"]).map((tab) => tab.name), ["cockpit", "graph"]);
  assert.deepEqual(shown(tabs, ["runs"]).map((tab) => tab.name), ["graph"]);
  assert.deepEqual(shown(tabs, []), [], "a daemon that serves nothing shows no tab");
});

