// One run as one load gave it, drawn on the server from answers made in the test: a run outside the
// chosen projects is not drawn and is offered with every project, a kind of card that did not load
// is named, the run card, the agent cards and the cards of another kind say their words, a card of
// a kind that gives a component is drawn by it, each card counts its findings, and the open card
// says what it loaded and lists its findings.

import assert from "node:assert/strict";
import { readFileSync } from "node:fs";
import { join } from "node:path";
import { after, before, test } from "node:test";

import { defineComponent, h, type PropType } from "vue";

import { all } from "../../src/shell/live/marks.ts";
import type { CardKind } from "../../src/tabs/graph/kinds.ts";
import { loadRun } from "../../src/tabs/graph/load.ts";
import { Renderer, UI } from "../kit/render.ts";
import { answering, made } from "./answers.ts";

const VIEW = "/src/tabs/graph/parts/RunView.vue";
let renderer: Renderer;

before(async () => {
  renderer = await Renderer.start();
});
after(async () => {
  await renderer.close();
});

test("a run outside the chosen projects is offered with every project, and not drawn", async () => {
  const loaded = await loadRun(answering(made({ narrowed: ["p2"] })).api, "r1", null, [], ["p2"], null, all(), () => 0);
  const html = await renderer.render(VIEW, { kinds: [], loaded, zone: "UTC", card: null });
  assert.match(html, /The run nightly-docs lies outside the chosen projects, and is not drawn\./);
  assert.match(html, /<a href="\/ui\/graph\/r1">Show it with every project<\/a>/);
  assert.doesNotMatch(html, /worker-a1/);
});

test("a kind of card that did not load is named, and the agents are drawn", async () => {
  const kinds: CardKind[] = [{ name: "plan", load: async () => Promise.reject(new Error("no plans")), component: {} }];
  const loaded = await loadRun(answering(made()).api, "r1", null, kinds, null, null, all(), () => 0);
  const html = await renderer.render(VIEW, { kinds: [], loaded, zone: "UTC", card: null });
  assert.match(html, /The cards of plan did not load\./);
  assert.match(html, /worker-a1/);
  assert.doesNotMatch(html, /Show it with every project/);
});

test("the open card says what it loaded", async () => {
  const loaded = await loadRun(answering(made()).api, "r1", "a2", [], null, null, all(), () => 0);
  const html = await renderer.render(VIEW, { kinds: [], loaded, zone: "UTC", card: "a2" });
  assert.match(html, /<h3>worker-a2<\/h3>[\s\S]*It called no tool\.[\s\S]*What this agent was given is not recorded/);
  assert.match(html, /aria-pressed="true"[^>]*>#2 worker-a2</);
});

test("the open card says that the agent called no tool and loaded no skill only where that is known", async () => {
  const loaded = await loadRun(answering(made()).api, "r1", "a2", [], null, null, all(), () => 0);
  const none = [/It called no tool\./, /It called no tool of an MCP server\./, /It loaded no skill\./];
  const unknown = [/Which tools it called is not known: the log holds no call of it\./, /Which tools of MCP servers it called is not known\./, /Which skills it loaded is not known\./];
  for (const [tools_unknown, said, unsaid] of [[undefined, none, unknown], [false, none, unknown], [true, unknown, none]] as const) {
    const view = loaded.tree.item.agents.find((one) => one.agent.id === "a2")!;
    if (tools_unknown === undefined) delete view.time.tools_unknown;
    else view.time.tools_unknown = tools_unknown;
    const html = await renderer.render(VIEW, { kinds: [], loaded, zone: "UTC", card: "a2" });
    for (const words of said) assert.match(html, words);
    for (const words of unsaid) assert.doesNotMatch(html, words);
  }
});

test("the run card, each agent card and a card of another kind say their words", async () => {
  const plan = { id: "plan:p1", kind: "plan", parent: "a1", at: "2026-03-02T09:30:00Z", ended: false, words: ["plan of the docs", "3 steps"], data: null };
  const kinds: CardKind[] = [{ name: "plan", load: async () => [plan], component: {} }];
  const loaded = await loadRun(answering(made()).api, "r1", null, kinds, null, null, all(), () => 0);
  const html = await renderer.render(VIEW, { kinds: [], loaded, zone: "UTC", card: null });
  assert.match(html, /<article class="run running" data-id="r1"/);
  assert.match(html, />&lt;1m of agent time<\/span>/);
  assert.equal(html.match(/<article class="agent /g)?.length, 2);
  assert.match(html, /title="#1 worker-a1"[^>]*>#1 worker-a1<\/button>/);
  assert.match(html, /aria-label="#1 worker-a1, [^"]+"/);
  assert.match(html, /aria-pressed="false"[^>]*>plan of the docs<\/button>/);
  assert.match(html, /<p[^>]*>3 steps<\/p>/);
  assert.doesNotMatch(html, /<p[^>]*>plan of the docs<\/p>/, "the title of a card of another kind is not one of its lines");
  assert.doesNotMatch(html, /NaN|undefined/);
  assert.match(html, /<form class="find" role="search"/);
});

/** A finding about the run `r1` made in the test, about the agent `agent` or about the run. */
function finding(event: string, agent: string | null, shown = true) {
  return {
    event,
    at: "2026-03-02T10:00:00Z",
    run: "r1",
    project: "p1",
    detector: "cost.retries",
    about: "cost",
    agent,
    session: null,
    subject: null,
    numbers: [],
    rests_on: 2,
    statement: `the sentence of ${event}`,
    shown,
  };
}

test("each card counts the findings that stand on it, and the open card lists them", async () => {
  const findings = [finding("e4", "a1"), finding("e3", "a2", false), finding("e2", null), finding("e1", "a1")];
  const loaded = await loadRun(answering(made({ findings })).api, "r1", "a1", [], null, null, all(), () => 0);
  const html = await renderer.render(VIEW, { kinds: [], loaded, zone: "UTC", card: "a1" });
  const card = (id: string) => html.slice(html.indexOf(`data-id="${id}"`), html.indexOf("</article>", html.indexOf(`data-id="${id}"`)));
  assert.match(card("r1"), /<span class="findings"[^>]*>1 finding<\/span>/);
  assert.match(card("a1"), /<span class="findings"[^>]*>2 findings<\/span>/);
  assert.doesNotMatch(card("a2"), /finding/, "a card counts the findings of shown detectors alone");
  const open = html.slice(html.indexOf('aria-label="Findings"'));
  assert.match(open, /the sentence of e4[\s\S]*the sentence of e1/);
  assert.doesNotMatch(open, /the sentence of e2|the sentence of e3/);
  const run = await renderer.render(VIEW, { kinds: [], loaded, zone: "UTC", card: "r1" });
  assert.match(run.slice(run.indexOf('aria-label="Findings"')), /the sentence of e2/);
  const closed = await renderer.render(VIEW, { kinds: [], loaded, zone: "UTC", card: null });
  assert.doesNotMatch(closed, /aria-label="Findings"/, "no card is open, and no findings are listed");
  const plan = { id: "plan:p1", kind: "plan", parent: "a1", at: "2026-03-02T09:30:00Z", ended: false, words: ["plan of the docs"], data: null };
  const kinds: CardKind[] = [{ name: "plan", load: async () => [plan], component: {} }];
  const planned = await loadRun(answering(made({ findings })).api, "r1", null, kinds, null, null, all(), () => 0);
  const other = await renderer.render(VIEW, { kinds: [], loaded: planned, zone: "UTC", card: "plan:p1" });
  assert.match(other, /aria-pressed="true"[^>]*>plan of the docs</);
  assert.doesNotMatch(other, /aria-label="Findings"/, "a card of another kind lists none");
});

test("a quiet run says when it went quiet and when it closes, on its heading and its card, in the zone of the installation", async () => {
  const quiet = { since: "2026-03-02T09:30:00Z", closes: "2026-03-02T10:30:00Z" };
  const loaded = await loadRun(answering(made({ quiet })).api, "r1", null, [], null, null, all(), () => 0);
  const html = await renderer.render(VIEW, { kinds: [], loaded, card: null, zone: "Europe/Berlin" });
  assert.match(html, /<span class="state">quiet since 10:30, closes 11:30<\/span><\/h2>/);
  assert.match(html, /<article class="run quiet" data-id="r1"/);
  assert.match(html, /aria-label="Run nightly-docs, quiet since 10:30, closes 11:30"/);
});

test("a card of a kind that gives a component is drawn by it with its card, under the title that opens it", async () => {
  const plan = { id: "plan:p1", kind: "plan", parent: "a1", at: "2026-03-02T09:30:00Z", ended: false, words: ["plan of the docs", "3 steps"], data: { steps: 3 } };
  const body = defineComponent({
    props: { card: { type: Object as PropType<typeof plan>, required: true } },
    setup: (props) => () => h("p", { class: "plan-body" }, `${props.card.id} of ${props.card.data.steps} steps`),
  });
  const kinds: CardKind[] = [{ name: "plan", load: async () => [plan], component: body }];
  const loaded = await loadRun(answering(made()).api, "r1", null, kinds, null, null, all(), () => 0);
  const html = await renderer.render(VIEW, { kinds, loaded, zone: "UTC", card: "plan:p1" });
  assert.match(html, /aria-pressed="true" title="plan of the docs"[^>]*>plan of the docs<\/button><p class="plan-body"[^>]*>plan:p1 of 3 steps<\/p>/);
  assert.doesNotMatch(html, /<p[^>]*>3 steps<\/p>/, "the kind's component draws the card, not its words");
});

test("a card of another kind keeps a cut title and line whole in their titles, and two equal lines are both drawn", async () => {
  const html = await renderer.render("/src/tabs/graph/parts/NameCard.vue", { title: "a title", lines: ["the same line", "the same line"], open: false, onOpen: () => {} });
  assert.match(html, /<button[^>]* title="a title"[^>]*>a title<\/button>/);
  assert.equal(html.match(/<p title="the same line"[^>]*>the same line<\/p>/g)?.length, 2);
});

// No kind of card is built yet, so no flow draws one to measure: its title is held to the room that
// the canvas leaves its button to fold, `--fold-room`, by the rule of its style, as the first line of
// the run card and of the agent card is in the box flow.
test("the title of a card of another kind leaves the room of the button to fold", () => {
  const source = readFileSync(join(UI, "src", "tabs", "graph", "parts", "NameCard.vue"), "utf8");
  const style = source.slice(source.indexOf("<style"));
  const title = /\.opener\s*\{([^}]*)\}/.exec(style)?.[1] ?? "";
  assert.match(title, /max-inline-size:\s*calc\(100% - var\(--fold-room, 0px\)\);/);
  assert.match(title, /overflow:\s*hidden;/);
  assert.match(title, /text-overflow:\s*ellipsis;/);
});
