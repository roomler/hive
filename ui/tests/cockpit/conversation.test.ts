// The link from a row of the Cockpit to the conversation of its session: whose it is, by which words a
// reader hears it, and that it is there only where the daemon serves conversations.

import assert from "node:assert/strict";
import { after, before, test } from "node:test";

import { computed, createSSRApp } from "vue";
import { renderToString } from "vue/server-renderer";

import type { Views } from "../../src/shell/views.ts";
import type { CockpitPart } from "../../src/tabs/cockpit/parts.ts";
import { Renderer } from "../kit/render.ts";

let renderer: Renderer;
before(async () => {
  renderer = await Renderer.start();
});
after(async () => {
  await renderer.close();
});

/** Draws each part of the folder with what its panel gives it, where the views are shown or not. */
async function draw(given: Record<string, unknown>, shows = true): Promise<Record<string, string>> {
  const { part } = await renderer.module<{ part: CockpitPart[] }>("/src/tabs/cockpit/conversation/part.ts");
  const { VIEWS } = await renderer.module<typeof import("../../src/shell/views.ts")>("/src/shell/views.ts");
  const views: Views = { shows: (name) => shows && name === "transcript", address: (name, within) => `/ui/${[name, ...within].join("/")}`, open: () => {}, back: computed(() => null), goBack: () => {} };
  const drawn: Record<string, string> = {};
  for (const { name, panel, place, component } of part) {
    drawn[`${name} in ${panel} beside ${place}`] = (await renderToString(createSSRApp(component, { ...given, "data-part": name }).provide(VIEWS, views))).replaceAll("<!---->", "");
  }
  return drawn;
}

test("a session that needs the person, and an agent with a live session, have a link that says whose it is", async () => {
  const link = (name: string, label: string): string => `<div class="opens" data-part="${name}"><a class="to-conversation" href="/ui/transcript/s1" aria-label="${label}">Conversation</a></div>`;
  assert.deepEqual(await draw({ id: "s1", number: 3, name: "lead", run: "shop/export", node: null }), {
    "conversation/needs in needs beside row": link("conversation/needs", "Conversation of #3 lead"),
    "conversation/runs in runs beside agent": link("conversation/runs", "Conversation of #3 lead"),
  });
  assert.equal(Object.values(await draw({ id: "s1", name: "lead", item: "i1" }))[0], link("conversation/needs", "Conversation of lead"));
  const asks = Object.values(await draw({ id: "s1", name: "developer", item: "i1", worker: "a2" }))[0]!;
  assert.ok(asks.includes('href="/ui/transcript/s1/a2" aria-label="Conversation of developer"'), asks);
});

test("beside an agent whose last session ended the link says when, and is gone with the link", async () => {
  const given = { id: "s1", number: 3, name: "lead", ended: "09:54" };
  const beside = (drawn: Record<string, string>): string => drawn["conversation/runs in runs beside agent"]!;
  assert.equal(
    beside(await draw(given)),
    '<div class="opens" data-part="conversation/runs"><a class="to-conversation" href="/ui/transcript/s1" aria-label="Conversation of #3 lead, ended 09:54">Conversation</a><span>, ended 09:54</span></div>',
  );
  assert.equal(beside(await draw(given, false)), '<div class="opens" data-part="conversation/runs"></div>');
});

test("of all parts of the Cockpit the link alone stands beside an ended session: what stops or steers one stands beside a live one", async () => {
  const { PARTS } = await renderer.module<typeof import("../../src/tabs/cockpit/parts.ts")>("/src/tabs/cockpit/parts.ts");
  assert.ok(PARTS.some((part) => part.name === "actions/runs" && part.place === "agent"));
  assert.deepEqual(PARTS.filter((part) => part.ended !== undefined).map((part) => part.name), ["conversation/runs"]);
});

test("a row with no session, and a daemon that serves no conversations, have no link", async () => {
  for (const drawn of [await draw({ id: null, name: "lead", item: "i1" }), await draw({ id: "s1", name: "lead" }, false)]) {
    for (const html of Object.values(drawn)) assert.ok(!html.includes("<a"), html);
  }
});
