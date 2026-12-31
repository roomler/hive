// The links from the open card of an agent to its conversation and to that of each of its sessions: whose
// they are, by which words a reader hears them, and that they are there only where the daemon serves
// conversations. The way there and back is held by a flow (`ends/conversation.ends.ts`).

import assert from "node:assert/strict";
import { after, before, test } from "node:test";

import { computed, createSSRApp, type Component } from "vue";
import { renderToString } from "vue/server-renderer";

import type { Views } from "../../src/shell/views.ts";
import { Renderer } from "../kit/render.ts";

let renderer: Renderer;
before(async () => {
  renderer = await Renderer.start();
});
after(async () => {
  await renderer.close();
});

const AT = "2030-01-04T22:14:30.000Z";
const session = (id: string, agent: string, generation: number) => ({
  session: { id, agent, generation, rotation: null, placement: { kind: "observed", model: null, account: null, node: "n1" }, started_at: `2030-01-04T2${generation}:00:00.000Z`, end: null },
  compactions: 0,
  context: null,
  requests: 0,
  cost: { known: null, unknown: 0 },
});
const agent = (id: string, parent: string | null, hosting: string) => ({ agent: { id, name: id, parent, hosting }, started_at: "2030-01-04T21:30:00.000Z", time: { total: 0, model: 0, tools: 0, waiting: 0 }, tokens: { input: 0, output: 0, cache_read: 0, cache_write: [] } });
const AGENTS = [agent("lead", null, "own_session"), agent("counter", "lead", "in_session")];

/** The open card of an agent of a run of a lead with two sessions, and of a worker that it started in the
 * first of them. */
async function drawn(of: (typeof AGENTS)[number], shows: boolean): Promise<string> {
  const { default: card } = await renderer.module<{ default: Component }>("/src/tabs/graph/parts/Inside.vue");
  const { VIEWS } = await renderer.module<typeof import("../../src/shell/views.ts")>("/src/shell/views.ts");
  const views: Views = { shows: () => shows, address: (name, within) => `/ui/${[name, ...within].join("/")}`, open: () => {}, back: computed(() => null), goBack: () => {} };
  const loaded = { at: AT, tree: { item: { agents: AGENTS, sessions: [session("s1", "lead", 1), session("s2", "lead", 2)] } }, nodes: { items: [] }, accounts: { items: [] } };
  const inside = { uses: { item: { tools: [] } }, events: { items: [], next: null }, given: { items: [], next: null } };
  return renderToString(createSSRApp(card, { loaded, inside, view: of, zone: "UTC" }).provide(VIEWS, views));
}

async function links(of: (typeof AGENTS)[number], shows: boolean): Promise<string[]> {
  const html = await drawn(of, shows);
  return html.split("<a ").slice(1).map((one) => one.slice(0, one.indexOf(">")).replace('class="to-conversation" ', ""));
}

test("the open card of an agent opens the conversation of its last session, and each row that of its own", async () => {
  assert.deepEqual(await links(AGENTS[0]!, true), [
    'href="/ui/transcript/s2" aria-label="Conversation of lead"',
    'href="/ui/transcript/s1" aria-label="Conversation of g1 of lead"',
    'href="/ui/transcript/s2" aria-label="Conversation of g2 of lead"',
  ]);
});

test("the open card of an in-session worker opens its own conversation", async () => {
  assert.deepEqual(await links(AGENTS[1]!, true), ['href="/ui/transcript/s1/counter" aria-label="Conversation of counter"']);
});

test("a daemon that serves no conversations gives the card no link", async () => {
  for (const of of AGENTS) assert.deepEqual(await links(of, false), []);
});

test("each row of the sessions has a cell for each heading, with the links and without them", async () => {
  const count = (html: string, tag: string): number => html.split(`<${tag}>`).length + html.split(`<${tag} `).length - 2;
  for (const shows of [true, false]) {
    const table = (await drawn(AGENTS[0]!, shows)).split("<table").find((one) => one.includes("Generation</th>"));
    const [head, ...rows] = table!.slice(0, table!.indexOf("</table>")).split("<tr").slice(1);
    assert.equal(rows.length, 2);
    assert.equal(head!.includes(">Conversation<"), shows);
    for (const row of rows) assert.equal(count(row, "td") + count(row, "th"), count(head!, "th"));
  }
});
