// The cards of other kinds that the graph finds by a glob of `src/tabs/graph/cards/`: their names,
// their order, and the mistakes of a build that throw.

import assert from "node:assert/strict";
import { test } from "node:test";

import { type CardKind, collect } from "../../src/tabs/graph/kinds.ts";

const kind = (name: string): { kind: CardKind } => ({ kind: { name, load: async () => [], component: {} } });

test("the kinds come in the order of their names", () => {
  const kinds = collect({ "./cards/wait/card.ts": kind("wait"), "./cards/gate/card.ts": kind("gate"), "./cards/plan/card.ts": kind("plan") });
  assert.deepEqual(kinds.map((one) => one.name), ["gate", "plan", "wait"]);
});

test("a kind whose name is not the name of its folder throws", () => {
  assert.throws(() => collect({ "./cards/gate/card.ts": kind("wait") }), /the kind of \.\/cards\/gate\/card\.ts is named wait/);
});

test("two kinds of one name throw", () => {
  assert.throws(() => collect({ "./cards/gate/card.ts": kind("gate"), "./x/gate/card.ts": kind("gate") }), /two kinds are named gate/);
});

test("no folder of kinds gives no kind", () => {
  assert.deepEqual(collect({}), []);
});
