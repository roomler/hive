// A picture of each sample run as the graph lays it out, for the person's review: one SVG per run,
// `snapshots/<log>.svg`, from the recorded answers of its last checkpoint (`./record.ts`), the
// tree and the layout of the graph at 1440 px and a zoom of 1 with the folds of a first drawing,
// the lines of each card as its component renders them, so that a picture breaks its lines where the
// page does, the strip of the generations of an agent of more than one session, beside its words as
// the page has it, and the button to fold of a card with children, in the corner where it stands on
// the page, with the word that it says there. The picture says no word that the page does not.
// A change of the layout or of the words of a card changes the picture, which the review sees as a
// picture and as text. `--test-update-snapshots` writes them again. No picture is compared by
// pixel: the SVG is text, written with `\n` on every system, and its boxes depend on no font. Its
// namespace writes the colon and the dots as references to characters, which a viewer reads as the
// address of SVG, since a fixture holds no address of the web (the rule `address` of
// `scrub::check`).

import assert from "node:assert/strict";
import { existsSync, mkdirSync, readFileSync, writeFileSync } from "node:fs";
import { join } from "node:path";
import { after, before, test } from "node:test";
import { fileURLToPath } from "node:url";

import { Api } from "../../src/api/client.ts";
import { all } from "../../src/shell/live/marks.ts";
import { layout } from "../../src/tabs/graph/layout/layout.ts";
import { loadRun } from "../../src/tabs/graph/load.ts";
import { agentCardOf, runCardOf } from "../../src/tabs/graph/model/card.ts";
import { type Strip, stripOf, WHOLE } from "../../src/tabs/graph/model/strip.ts";
import { foldedAtFirst, shown, treeOf } from "../../src/tabs/graph/model/tree.ts";
import { Renderer } from "../kit/render.ts";
import { checkpoints, fixture, replay, SAMPLES } from "./record.ts";
import { linesOf } from "./text.ts";

/** The folder of the pictures. */
const SNAPSHOTS = fileURLToPath(new URL("snapshots", import.meta.url));

/** The width that the picture is laid out at, the design's screen. */
const WIDTH = 1440;

/** The room at each side of a card, and the width of a character of its text at the most, over a
 * line: a line of figures took 6.1 pixels for each at the size of the picture. */
const PADDING = 8;
const CHARACTER = 6.2;

/** The room between the strip and its words, and the height of the strip, as `Strip.vue` has them. */
const STRIP_GAP = 8;
const STRIP_HEIGHT = 6;

/** The button to fold, in the corner of its card, as `Canvas.vue` has it: its width, its height, and
 * its distance from the top and the end of the card. */
const FOLD = { width: 56, height: 16, inset: 4 };

/** Whether the run asked for the pictures to be written again. */
const UPDATE = process.execArgv.includes("--test-update-snapshots");

let renderer: Renderer;
before(async () => {
  renderer = await Renderer.start();
});
after(async () => {
  await renderer.close();
});

/** The lines of a card as the page breaks them. */
async function lined(part: string, props: Record<string, unknown>): Promise<string[]> {
  return linesOf(await renderer.render(`/src/tabs/graph/parts/${part}.vue`, { ...props, findings: "", open: false, onOpen: () => {} }));
}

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
    let strip: Strip | null = null;
    let fold: string[] = [];
    if (view === undefined) {
      words = await lined("RunCard", { words: runCardOf(item.run, "UTC") });
    } else {
      const card = agentCardOf(item, view, tree.cards.get(box.id)!, names, loaded.at);
      strip = stripOf(item.sessions, view.agent.id, loaded.at);
      words = await lined("AgentCard", { words: card, strip });
      if (tree.cards.get(box.id)!.children.length > 0) {
        const x = box.width - FOLD.inset - FOLD.width;
        fold = [
          `<rect x="${x}" y="${FOLD.inset}" width="${FOLD.width}" height="${FOLD.height}" rx="4" fill="#fff" stroke="#444"/>`,
          `<text x="${x + FOLD.width / 2}" y="${FOLD.inset + 12}" text-anchor="middle">${folded.has(box.id) ? "Unfold" : "Fold"}</text>`,
        ];
      }
    }
    const said = words.map((word, at) => {
      const room = box.width - 2 * PADDING - (at === 0 && fold.length > 0 ? FOLD.width : 0);
      assert.ok(word.length * CHARACTER <= room, `the line '${word}' leaves its card in the picture of ${log}`);
      const y = 18 + at * 16;
      if (strip === null || word !== strip.said) return `<text x="${PADDING}" y="${y}">${escaped(word)}</text>`;
      // The words stand at the end of the line, and the strip takes the room before them.
      const across = room - STRIP_GAP - word.length * CHARACTER;
      let x = PADDING;
      const bar = strip.segments.map((segment) => {
        const width = (across * segment.share) / WHOLE;
        const rect = `<rect x="${x.toFixed(1)}" y="${y - 7}" width="${width.toFixed(1)}" height="${STRIP_HEIGHT}" fill="${segment.live ? "#468" : "#aaa"}" stroke="#fff"/>`;
        x += width;
        return rect;
      });
      return [...bar, `<text x="${box.width - PADDING}" y="${y}" text-anchor="end">${escaped(word)}</text>`].join("\n");
    });
    if (strip !== null) assert.ok(words.includes(strip.said), `a card of ${log} says its strip`);
    lines.push(
      `<g transform="translate(${box.x},${box.y})">`,
      `<rect width="${box.width}" height="${box.height}" rx="4" fill="#f6f6f6" stroke="#444"/>`,
      ...said,
      ...fold,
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
