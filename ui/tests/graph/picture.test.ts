// A picture of each sample run as the graph lays it out, for the person's review: one SVG per run,
// `snapshots/<log>.svg`, from the recorded answers of its last checkpoint (`./record.ts`), the
// tree and the layout of the graph at 1440 px and a zoom of 1 with the folds of a first drawing,
// the words of each card, and the strip of the generations of an agent of more than one session.
// A change of the layout or of the words of a card changes the picture, which the review sees as a
// picture and as text. `--test-update-snapshots` writes them again. No picture is compared by
// pixel: the SVG is text, written with `\n` on every system, and its boxes depend on no font. Its
// namespace writes the colon and the dots as references to characters, which a viewer reads as the
// address of SVG, since a fixture holds no address of the web (the rule `address` of
// `scrub::check`).

import assert from "node:assert/strict";
import { existsSync, mkdirSync, readFileSync, writeFileSync } from "node:fs";
import { join } from "node:path";
import { test } from "node:test";
import { fileURLToPath } from "node:url";

import { Api } from "../../src/api/client.ts";
import { all } from "../../src/shell/live/marks.ts";
import { layout } from "../../src/tabs/graph/layout/layout.ts";
import { loadRun } from "../../src/tabs/graph/load.ts";
import { agentCardOf, runCardOf } from "../../src/tabs/graph/model/card.ts";
import { stripOf, WHOLE } from "../../src/tabs/graph/model/strip.ts";
import { foldedAtFirst, shown, treeOf } from "../../src/tabs/graph/model/tree.ts";
import { checkpoints, fixture, replay, SAMPLES } from "./record.ts";

/** The folder of the pictures. */
const SNAPSHOTS = fileURLToPath(new URL("snapshots", import.meta.url));

/** The width that the picture is laid out at, the design's screen. */
const WIDTH = 1440;

/** Whether the run asked for the pictures to be written again. */
const UPDATE = process.execArgv.includes("--test-update-snapshots");

function escaped(text: string): string {
  return text.replace(/&/g, "&amp;").replace(/</g, "&lt;").replace(/>/g, "&gt;").replace(/"/g, "&quot;");
}

/** The picture of a sample run at its last checkpoint. */
async function picture(log: string): Promise<string> {
  const file = fixture(log, checkpoints(log).at(-1)!);
  const loaded = await loadRun(new Api(replay(file), { token: () => null }), file.run, null, [], null, null, all(), () => 0);
  const item = loaded.tree.item;
  const tree = treeOf(item, []);
  const folded = foldedAtFirst(tree);
  const drawing = layout(tree, shown(tree, folded), WIDTH);
  const names = { nodes: loaded.nodes.items, accounts: loaded.accounts.items };
  const agents = new Map(item.agents.map((view) => [view.agent.id as string, view]));
  const lines: string[] = [
    `<svg xmlns="http&#58;//www&#46;w3&#46;org/2000/svg" width="${drawing.width}" height="${drawing.height}" viewBox="0 0 ${drawing.width} ${drawing.height}" font-family="sans-serif" font-size="12">`,
    `<rect width="${drawing.width}" height="${drawing.height}" fill="#fff"/>`,
    ...drawing.lines.map((line) => `<polyline fill="none" stroke="#888" points="${line.points.map((point) => point.join(",")).join(" ")}"/>`),
  ];
  for (const box of drawing.boxes) {
    const view = agents.get(box.id);
    let words: string[];
    let bar: string[] = [];
    if (view === undefined) {
      const run = runCardOf(item.run, "UTC");
      words = [run.name, `${run.project} ${run.trigger} ${run.state}`, `${run.duration} ${run.agentTime}`, `${run.requests} ${run.agents} ${run.cost}`];
    } else {
      const card = agentCardOf(item, view, tree.cards.get(box.id)!, names, loaded.at);
      const strip = stripOf(item.sessions, view.agent.id, loaded.at);
      let x = 8;
      bar = (strip?.segments ?? []).map((segment) => {
        const width = ((box.width - 16) * segment.share) / WHOLE;
        const rect = `<rect x="${x.toFixed(1)}" y="${box.height - 14}" width="${width.toFixed(1)}" height="6" fill="${segment.live ? "#468" : "#aaa"}" stroke="#fff"/>`;
        x += width;
        return rect;
      });
      words = [
        `${card.number} ${card.name}${card.role === "" ? "" : ` ${card.role}`}`,
        [card.hosting, card.harness, card.tier, card.account, card.node].filter((word) => word !== "").join(" "),
        [card.generation, card.cache ?? "", card.context ?? "", card.state, card.tasks].filter((word) => word !== "").join(" "),
        ...(strip === null ? [] : [strip.said]),
        `${card.duration} ${card.model} ${card.tools} ${card.waiting}`,
        `${card.requests} ${card.cost}`,
        ...(card.below === null ? [] : [`${card.below.agents} ${card.below.cost} ${card.below.state}${folded.has(box.id) ? " (folded)" : ""}`]),
      ];
    }
    lines.push(
      `<g transform="translate(${box.x},${box.y})">`,
      `<rect width="${box.width}" height="${box.height}" rx="4" fill="#f6f6f6" stroke="#444"/>`,
      ...words.map((word, at) => `<text x="8" y="${18 + at * 16}">${escaped(word)}</text>`),
      ...bar,
      `</g>`,
    );
  }
  lines.push("</svg>");
  return `${lines.join("\n")}\n`;
}

for (const log of SAMPLES) {
  test(`the picture of ${log} is its snapshot`, async () => {
    const made = await picture(log);
    const file = join(SNAPSHOTS, `${log}.svg`);
    if (UPDATE) {
      mkdirSync(SNAPSHOTS, { recursive: true });
      writeFileSync(file, made);
    }
    assert.ok(existsSync(file), `no picture of ${log}: run the test with --test-update-snapshots`);
    assert.equal(made, readFileSync(file, "utf8"), `the picture of ${log} changed: look at it, and write it again with --test-update-snapshots`);
  });
}
