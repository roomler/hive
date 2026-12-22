// The run card and the agent card as the server renders them from the words of `card.ts`: every
// line that the card names, a word that may be cut keeping its whole in its title, the name as the
// button that opens the card, a state that needs the person said by its words and its weight, and
// no size of a box set by a card; the strip of the generations, for the eye alone and said in words;
// and the form of find.

import assert from "node:assert/strict";
import { after, before, test } from "node:test";

import { agentCardOf, type AgentCardWords, runCardOf } from "../../src/tabs/graph/model/card.ts";
import { stripOf } from "../../src/tabs/graph/model/strip.ts";
import { treeOf } from "../../src/tabs/graph/model/tree.ts";
import { Renderer } from "../kit/render.ts";
import { linesOf, text } from "./text.ts";
import { ep7 } from "./trees.ts";

const AGENT = "/src/tabs/graph/parts/AgentCard.vue";
const RUN = "/src/tabs/graph/parts/RunCard.vue";
const FIND = "/src/tabs/graph/parts/Find.vue";
let renderer: Renderer;

before(async () => {
  renderer = await Renderer.start();
});
after(async () => {
  await renderer.close();
});

/** The card of the agent of ep-7 named `name`, at the start of the run. */
function cardOf(name: string): AgentCardWords {
  const tree = ep7();
  const cards = treeOf(tree, []);
  const view = tree.agents.find((agent) => agent.agent.name === name)!;
  return agentCardOf(tree, view, cards.cards.get(view.agent.id)!, { nodes: [], accounts: [] }, tree.run.run.started_at);
}

test("an agent card says its lines, and its name is the button that opens it", async () => {
  const words = cardOf("finish");
  const html = await renderer.render(AGENT, { words, findings: "", open: true, onOpen: () => {} });
  assert.match(html, new RegExp(`<button type="button" class="short opener" tabindex="-1" aria-pressed="true" title="${words.number} finish"[^>]*>${words.number} finish</button>`));
  const said = text(html);
  for (const word of [words.hosting, words.generation, words.state, words.duration, "model 1h14m", "tools 1h26m", "waiting <1m", words.requests, words.cost]) assert.ok(said.includes(word), word);
  assert.doesNotMatch(html, /in all/, "a leaf adds up nothing");
});

test("a card says where its agent runs on two lines, and its hosting after its state", async () => {
  const words: AgentCardWords = { ...cardOf("finish"), harness: "claude-code", tier: "claude-sonnet-5-5", account: "second-account", node: "build-server-12", context: "ctx 41%" };
  const lines = async (changed: Partial<AgentCardWords>): Promise<string[]> =>
    linesOf(await renderer.render(AGENT, { words: { ...words, ...changed }, findings: "", open: false, onOpen: () => {} })).slice(1);
  assert.deepEqual((await lines({})).slice(0, 4), ["claude-code claude-sonnet-5-5", "second-account build-server-12", "g10 ctx 41%", `${words.state} tasks ${words.tasks} own session`]);
  // A line of no word is left out, and an agent with no session yet still says its hosting.
  assert.deepEqual((await lines({ harness: "", tier: "", account: "", node: "", generation: "", context: null })).slice(0, 1), [`${words.state} tasks ${words.tasks} own session`]);
  // A worker in its parent's session says so once.
  assert.deepEqual((await lines({ hosting: "in-session", harness: "in-session", account: "", generation: "", context: null })).slice(0, 3), ["in-session claude-sonnet-5-5", "build-server-12", `${words.state} tasks ${words.tasks}`]);
});

test("a card with children says what it adds up to with them, and a word that may be cut keeps its whole in its title", async () => {
  const words = { ...cardOf("coordinator"), role: "a role of a length that no card holds whole" };
  const html = await renderer.render(AGENT, { words, findings: "", open: false, onOpen: () => {} });
  assert.equal(linesOf(html).at(-1), `16 agents in all ${words.inAll!.cost} running`);
  assert.ok(html.includes(`<p class="in-all" title="16 agents in all, ${words.inAll!.cost}, running"`), "the whole line is in its title");
  assert.doesNotMatch(html, /class="unseen"/);
  assert.match(html, /<span class="word" title="a role of a length that no card holds whole"/);
  assert.match(html, /aria-pressed="false"/);
});

test("a sum with requests of unknown cost is said in full to a reader and in its title, and short on the card", async () => {
  const words = cardOf("coordinator");
  const atLeast = "at least $54.49, 3 requests unpriced";
  const inAll = { ...words.inAll!, cost: "$54.49+", atLeast, whole: `16 agents in all, ${atLeast}, running` };
  const html = await renderer.render(AGENT, { words: { ...words, inAll }, findings: "", open: false, onOpen: () => {} });
  assert.match(html, /<span title="at least \$54\.49, 3 requests unpriced" aria-hidden="true"[^>]*>\$54\.49\+<\/span>/);
  assert.match(html, /<span class="unseen"[^>]*>at least \$54\.49, 3 requests unpriced<\/span>/);
  assert.ok(html.includes(`title="${inAll.whole}"`));
});

test("a line that may be too wide is drawn in parts, its figures apart from its words, with the whole in its title, and any other line as one text", async () => {
  const words: AgentCardWords = { ...cardOf("finish"), requests: "626 req", cost: "$1234.56 +120 unpriced" };
  const html = await renderer.render(AGENT, { words, findings: "", open: false, onOpen: () => {} });
  assert.ok(linesOf(html).includes("626 req $1234.56 +120 unpriced"));
  assert.match(html, /<span class="figure" title="\$1234\.56 \+120 unpriced"[^>]*>(<!--\[-->)?<span class="part"[^>]*>\$1234\.56 \+120<\/span><span class="gives part"[^>]*> unpriced<\/span>/);
  assert.match(html, /<span[^>]*>model 1h14m<\/span>/);
  assert.equal(html.match(/class="figure"/g)?.length, 2, "the two of that line alone");
});

test("a state that needs the person is said by its words and its weight, and a card sets no size of its box", async () => {
  const words: AgentCardWords = { ...cardOf("render-1"), state: "WAITING 12m", ink: "alarm", orphan: "started by an agent that is not in this answer", level: "level 9" };
  const html = await renderer.render(AGENT, { words, findings: "", open: false, onOpen: () => {} });
  assert.match(html, /<article class="agent alarm"/);
  assert.match(html, /<span class="state"[^>]*>WAITING 12m<\/span>/);
  assert.match(text(html), /level 9 started by an agent that is not in this answer/);
  assert.doesNotMatch(html, /style=/);
});

test("the run card says its run time beside its agent time, and what started it", async () => {
  const words = runCardOf(ep7().run, "UTC");
  const html = await renderer.render(RUN, { words, findings: "", open: false, onOpen: () => {} });
  const said = text(html);
  assert.ok(said.startsWith(`ep-7 ${words.state}`), said);
  assert.ok(said.includes("12h25m 24h09m of agent time"), said);
  assert.ok(said.includes(`${words.requests} 16 agents`), said);
  assert.match(html, /<button type="button" class="opener" tabindex="-1" aria-pressed="false" title="ep-7"/);
  assert.doesNotMatch(html, /style=/);
});

test("an agent of more than one generation shows its strip to the eye alone, and says it in words", async () => {
  const tree = ep7();
  const finish = tree.agents.find((agent) => agent.agent.name === "finish")!.agent.id;
  const strip = stripOf(tree.sessions, finish, tree.run.run.started_at)!;
  const html = await renderer.render(AGENT, { words: cardOf("finish"), strip, findings: "", open: false, onOpen: () => {} });
  assert.match(html, /<span class="bar" aria-hidden="true"/);
  assert.equal(html.match(/<span class="segment"/g)?.length, 10);
  assert.match(html, /title="g2, after a rotation for context"/);
  assert.match(html, /<span class="said"[^>]*>g10 of 10, 9 rotations<\/span>/);
  const plain = await renderer.render(AGENT, { words: cardOf("coordinator"), findings: "", open: false, onOpen: () => {} });
  assert.doesNotMatch(plain, /class="strip"/);
});

test("find is a search form whose count a reader hears, and goes to the next match by its button", async () => {
  const html = await renderer.render(FIND, { text: "finish g10", found: { cards: ["a"], said: "1 of 16 cards" } });
  assert.match(html, /<form class="find" role="search"/);
  assert.match(html, /<label[^>]*> Find <input type="search" value="finish g10"/);
  assert.match(html, /<span class="said" aria-live="polite"[^>]*>1 of 16 cards<\/span>/);
  assert.match(html, /<button type="submit"[^>]*>Next<\/button>/);
  const none = await renderer.render(FIND, { text: "nothing", found: { cards: [], said: "0 of 16 cards" } });
  assert.match(none, /<button type="submit" disabled/);
});
