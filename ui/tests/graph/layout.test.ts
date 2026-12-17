// The layout: the outline with its leaves packed in rows, its width, and what holds it still under a
// live update. Each rule is held on ep-7, on the run of forty cards, and on two hundred trees drawn
// from seeds, and a failure names its seed.

import assert from "node:assert/strict";
import { test } from "node:test";

import type { RunTree } from "../../src/api/generated.ts";
import { cardWidth, columns, type Drawing, indent, layout, moved } from "../../src/tabs/graph/layout/layout.ts";
import { AGENT_HEIGHT, CARD_WIDTH, CARD_WIDTH_LEAST, GAP, INDENT, INDENTED_DEPTH_MOST, MARGIN, RUN_HEIGHT } from "../../src/tabs/graph/layout/sizes.ts";
import { type CardTree, shown, treeOf } from "../../src/tabs/graph/model/tree.ts";
import { agentId, answerOf, drawnShape, ep7, fortyCards, type Shape } from "./trees.ts";

/** The drawing of every card of an answer. */
function drawn(answer: RunTree, width: number, folded: ReadonlySet<string> = new Set()): { tree: CardTree; drawing: Drawing } {
  const tree = treeOf(answer, []);
  return { tree, drawing: layout(tree, shown(tree, folded), width) };
}

/** The box of a card. */
function box(drawing: Drawing, id: string) {
  const found = drawing.boxes.find((one) => one.id === id);
  if (found === undefined) throw new Error(`no box for ${id}`);
  return found;
}

/** Whether every box stands within the width, and no two boxes overlap. */
function holds(drawing: Drawing): string | null {
  for (const one of drawing.boxes) {
    if (one.x < 0 || one.x + one.width > drawing.width - MARGIN) return `${one.id} leaves the width`;
  }
  for (let i = 0; i < drawing.boxes.length; i += 1) {
    for (let j = i + 1; j < drawing.boxes.length; j += 1) {
      const a = drawing.boxes[i]!;
      const b = drawing.boxes[j]!;
      if (a.x < b.x + b.width && b.x < a.x + a.width && a.y < b.y + b.height && b.y < a.y + a.height) return `${a.id} overlaps ${b.id}`;
    }
  }
  return null;
}

const SEEDS = Array.from({ length: 200 }, (_, index) => index + 1);
const seededAnswer = (seed: number): RunTree => answerOf(drawnShape(seed, 1 + (seed % 60), 1 + (seed % 11)));

test("the run card takes the width and stands at the top", () => {
  const { drawing } = drawn(ep7(), 1440);
  const run = drawing.boxes[0]!;
  assert.deepEqual([run.x, run.y, run.width, run.height, run.depth], [MARGIN, MARGIN, 1440 - 2 * MARGIN, RUN_HEIGHT, 0]);
  assert.equal(drawing.boxes.length, 17);
});

test("children with no child shown are packed in rows of as many cards as the width holds", () => {
  const shape: Shape = { agents: [{ parent: null, generations: 1, ended: false }, ...Array.from({ length: 7 }, () => ({ parent: 0, generations: 1, ended: false }))], ended: false };
  const { drawing } = drawn(answerOf(shape), 1440);
  const most = columns(1440, 2);
  assert.equal(most, 4, "1440 pixels hold four cards at the second level");
  const rows = new Set(Array.from({ length: 7 }, (_, index) => box(drawing, agentId(index + 1)).y));
  assert.equal(rows.size, 2);
  const first = box(drawing, agentId(1));
  const second = box(drawing, agentId(2));
  assert.equal(second.x - first.x, CARD_WIDTH + GAP);
  assert.equal(box(drawing, agentId(5)).y, first.y + AGENT_HEIGHT + GAP);
  assert.equal(box(drawing, agentId(5)).x, first.x);
});

test("a child with children starts a row of its own and its subtree follows under it", () => {
  const shape: Shape = {
    agents: [
      { parent: null, generations: 1, ended: false },
      { parent: 0, generations: 1, ended: false },
      { parent: 0, generations: 1, ended: false },
      { parent: 2, generations: 1, ended: false },
      { parent: 0, generations: 1, ended: false },
    ],
    ended: false,
  };
  const { drawing } = drawn(answerOf(shape), 1440);
  const leaf = box(drawing, agentId(1));
  const branch = box(drawing, agentId(2));
  const under = box(drawing, agentId(3));
  const after = box(drawing, agentId(4));
  assert.equal(branch.x, leaf.x);
  assert.equal(branch.y, leaf.y + AGENT_HEIGHT + GAP);
  assert.equal(under.y, branch.y + AGENT_HEIGHT + GAP);
  assert.equal(under.x, branch.x + INDENT);
  assert.equal(after.y, under.y + AGENT_HEIGHT + GAP, "the next sibling starts a new row");
  assert.equal(after.x, branch.x);
});

test("no box leaves the width and no two overlap, at every depth, while a card fits", () => {
  for (const seed of SEEDS) {
    for (const width of [320, 768, 1440, 2560]) {
      const { drawing } = drawn(seededAnswer(seed), width);
      assert.equal(holds(drawing), null, `seed ${seed} at ${width}`);
    }
  }
});

test("forty cards and a worker of ten generations stand within 1440 pixels at every zoom", () => {
  for (const zoom of [0.5, 0.67, 0.8, 1, 1.25, 1.5]) {
    const width = Math.floor(1440 / zoom);
    const { drawing } = drawn(answerOf(fortyCards()), width);
    assert.equal(drawing.boxes.length, 41);
    assert.equal(holds(drawing), null, `zoom ${zoom}`);
    assert.equal(drawing.width, width);
  }
});

test("ep-7 at its last checkpoint stands within 1440 pixels", () => {
  const { drawing } = drawn(ep7(), 1440);
  assert.equal(holds(drawing), null);
});

test("a change of a figure, a state or a finding moves no box", () => {
  for (const seed of SEEDS) {
    const answer = seededAnswer(seed);
    const before = drawn(answer, 1440).drawing;
    const changed = structuredClone(answer);
    for (const view of changed.agents) {
      view.cost = { money: view.cost.money * 7 + 1, unpriced: 3 };
      view.requests += 100;
      view.agent.end = view.agent.end == null ? { at: "2026-03-02T12:00:00Z", outcome: "done" } : null;
    }
    for (const session of changed.sessions) session.state = "waiting";
    assert.deepEqual(moved(before, drawn(changed, 1440).drawing), [], `seed ${seed}`);
  }
});

test("adding a later sibling moves no card before it in the order of the tree", () => {
  for (const seed of SEEDS) {
    const shape = drawnShape(seed, 1 + (seed % 60), 1 + (seed % 11));
    const parent = seed % 3 === 0 ? null : Math.floor((seed * 7) % shape.agents.length);
    const before = drawn(answerOf(shape), 1440);
    const grown: Shape = { ...shape, agents: [...shape.agents, { parent, generations: 1, ended: false }] };
    const after = drawn(answerOf(grown), 1440);
    const added = agentId(shape.agents.length);
    const at = after.tree.order.indexOf(added);
    // The parent gains its first child where it had none: then the parent is the first card that changed.
    const first = parent !== null && before.tree.cards.get(agentId(parent))!.children.length === 0 ? after.tree.order.indexOf(agentId(parent)) : at;
    const earlier = new Set(after.tree.order.slice(0, first));
    const wrong = moved(before.drawing, after.drawing).filter((id) => earlier.has(id));
    assert.deepEqual(wrong, [], `seed ${seed}`);
  }
});

test("a new child of a leaf moves only the cards from that leaf on in the order of the tree", () => {
  const shape = fortyCards();
  const before = drawn(answerOf(shape), 1440);
  const leaf = 20;
  const after = drawn(answerOf({ ...shape, agents: [...shape.agents, { parent: leaf, generations: 1, ended: false }] }), 1440);
  const from = after.tree.order.indexOf(agentId(leaf));
  const earlier = new Set([before.drawing.boxes[0]!.id, ...after.tree.order.slice(0, from)]);
  const shifted = moved(before.drawing, after.drawing);
  assert.ok(shifted.length > 0);
  assert.deepEqual(shifted.filter((id) => earlier.has(id)), []);
});

test("folding a subtree moves only the cards after it", () => {
  const shape = fortyCards();
  const open = drawn(answerOf(shape), 1440);
  const folded = drawn(answerOf(shape), 1440, new Set([agentId(3)]));
  const from = open.tree.order.indexOf(agentId(3));
  const earlier = new Set(open.tree.order.slice(0, from));
  assert.deepEqual(moved(open.drawing, folded.drawing).filter((id) => earlier.has(id)), []);
  assert.equal(folded.drawing.boxes.length, 35);
});

test("the indent stops at level eight and narrows where the width is short", () => {
  const deep: Shape = { agents: Array.from({ length: 12 }, (_, index) => ({ parent: index === 0 ? null : index - 1, generations: 1, ended: false })), ended: false };
  const { drawing } = drawn(answerOf(deep), 1440);
  const xs = Array.from({ length: 12 }, (_, index) => box(drawing, agentId(index)).x);
  assert.equal(xs[1]! - xs[0]!, INDENT);
  assert.equal(xs[INDENTED_DEPTH_MOST - 1], MARGIN + INDENT * INDENTED_DEPTH_MOST);
  assert.equal(xs[11], xs[INDENTED_DEPTH_MOST - 1], "no level stands in beyond the eighth");
  assert.equal(box(drawing, agentId(11)).depth, 12);
  assert.equal(indent(320), Math.floor((320 - 2 * MARGIN - CARD_WIDTH) / INDENTED_DEPTH_MOST));
  assert.equal(indent(CARD_WIDTH_LEAST + 2 * MARGIN), 0);
});

test("at 320 pixels a card keeps within the page and the drawing grows down only", () => {
  const { drawing } = drawn(answerOf(fortyCards()), 320);
  assert.equal(cardWidth(320), CARD_WIDTH);
  assert.equal(cardWidth(CARD_WIDTH_LEAST), CARD_WIDTH_LEAST);
  assert.equal(columns(320, 3), 1);
  assert.equal(holds(drawing), null);
  assert.ok(drawing.height > 40 * AGENT_HEIGHT);
});

test("the lines run from each card with children shown down the left of its children", () => {
  const { tree, drawing } = drawn(answerOf(fortyCards()), 1440);
  const parents = [tree.run.run.id, ...tree.order.filter((id) => tree.cards.get(id)!.children.length > 0)];
  assert.deepEqual(drawing.lines.map((line) => line.from).sort(), parents.sort());
  for (const line of drawing.lines) {
    const from = box(drawing, line.from);
    const [x, y] = line.points[0]!;
    assert.equal(y, from.y + from.height, line.from);
    assert.ok(x >= from.x && x < from.x + INDENT * 2, line.from);
  }
});

test("moved names every card whose box differs or that one drawing lacks", () => {
  const a: Drawing = { width: 100, height: 100, boxes: [{ id: "r", x: 0, y: 0, width: 10, height: 10, depth: 0 }, { id: "x", x: 0, y: 20, width: 10, height: 10, depth: 1 }, { id: "y", x: 0, y: 40, width: 10, height: 10, depth: 1 }], lines: [] };
  const b: Drawing = { ...a, boxes: [a.boxes[0]!, { ...a.boxes[1]!, y: 21 }, { id: "z", x: 0, y: 60, width: 10, height: 10, depth: 1 }] };
  assert.deepEqual(moved(a, b), ["x", "z", "y"]);
  assert.deepEqual(moved(a, a), []);
});
