// An item as the server of Vite renders it: a hostile text is a node of text in the box that Hive names, a
// character that hides stands as its escape, a long text of a tool shows its start and its true length, and
// no source of the view writes a text of the conversation anywhere but into such a box. The tree that the
// engines make of it, and what a person sees, is held by the flows (`ends/`).

import assert from "node:assert/strict";
import { readdirSync, readFileSync } from "node:fs";
import { join } from "node:path";
import { after, before, test } from "node:test";

import type { Shown, TranscriptItem } from "../../src/api/generated.ts";
import { Renderer, UI } from "../kit/render.ts";
import { item, shown } from "./items.ts";

let renderer: Renderer;
before(async () => {
  renderer = await Renderer.start();
});
after(async () => {
  await renderer.close();
});

const render = (item: TranscriptItem, more: { open?: boolean; tool?: Shown | null; today?: string } = {}): Promise<string> =>
  renderer.render("/src/transcript/list/Item.vue", { item, tool: null, place: 4, open: false, zone: "UTC", today: "2030-01-04", ...more });

/** How often `part` stands in `whole`. */
const count = (whole: string, part: string): number => whole.split(part).length - 1;

test("markup, escapes of a terminal and marks of direction are letters in the box of the text", async () => {
  const html = await render(item("7.0", { kind: "words", text: shown('</p></div><script>go()</script><img src=x onerror="go()"> \u{1b}[31mred \u{202e}txt.eci\u{202c} a\u{200b}b') }));
  assert.ok(html.includes("&lt;/p&gt;&lt;/div&gt;&lt;script&gt;go()&lt;/script&gt;&lt;img src=x onerror=&quot;go()&quot;&gt; \\u{1b}[31mred \\u{202e}txt.eci\\u{202c} a\\u{200b}b"), html);
  assert.equal(count(html, "<script"), 0);
  assert.equal(count(html, "<img"), 0);
  for (const hidden of ["\u{1b}", "\u{202e}", "\u{200b}"]) assert.equal(count(html, hidden), 0);
  assert.equal(count(html, "<a "), 0, "a link of a text opens nothing");
});

test("an item says who, when and its place, and its text stands in a group that Hive names", async () => {
  const html = await render(item("7.0", { kind: "words", text: shown("Count them.") }, "person"));
  for (const part of ['data-item="7.0"', 'aria-labelledby="item-7.0"', 'id="item-7.0"', 'aria-posinset="4"', 'aria-setsize="-1"', ">You<", ">22:14<", 'role="group" aria-label="what was said"', ">Count them.<"]) assert.ok(html.includes(part), part);
  assert.ok((await render(item("7.0", { kind: "words", text: shown("x") }), { today: "2030-01-05" })).includes(">Fri 4 Jan  22:14<"), "the day where it is not today");
  assert.equal(count(await render({ ...item("7.0", { kind: "words", text: shown("x") }), at: null }), "<time"), 0, "a line with no time says none");
});

test("a long result shows its start and its true length, and the button opens it", async () => {
  const long = item("9.0", { kind: "result", call: "c", outcome: "ok", text: shown(Array.from({ length: 40 }, (_, n) => `row ${n + 1} of it`).join("\n")) }, "tool");
  const folded = await render(long, { tool: shown("Bash") });
  assert.ok(folded.includes("row 6 of it") && !folded.includes("row 7 of it"));
  assert.ok(folded.includes('aria-expanded="false"') && folded.includes("Show all of what the tool gave back: 40 lines, 510 bytes"), folded);
  assert.ok(folded.includes('aria-label="the tool"') && folded.includes(">Bash<"));
  const open = await render(long, { open: true });
  assert.ok(open.includes("row 40 of it") && open.includes('aria-expanded="true"') && open.includes("Show less of"));
  assert.equal(count(await render(item("9.0", { kind: "result", call: "c", outcome: "ok", text: shown("short") }, "tool")), "<button"), 0);
});

test("a text of the conversation reaches the page in the box of a text alone", () => {
  const folder = join(UI, "src", "transcript");
  const sources = readdirSync(folder, { recursive: true, encoding: "utf8" }).filter((name) => name.endsWith(".vue")).map((name) => ({ name: name.replaceAll("\\", "/"), text: readFileSync(join(folder, name), "utf8") }));
  assert.deepEqual(sources.map((one) => one.name).sort(), ["Conversation.vue", "Door.vue", "View.vue", "list/Fields.vue", "list/Item.vue", "list/List.vue", "list/Said.vue"]);
  const template = (text: string): string => text.slice(text.indexOf("\n<template>"), text.lastIndexOf("</template>"));
  const boxes = ["list/Fields.vue", "list/Said.vue"];
  for (const { name, text } of sources.filter((one) => !boxes.includes(one.name))) assert.ok(!template(text).includes(".text"), `${name} writes a text itself`);
  // Beside the texts the boxes hold what Hive says of them, in words of its own.
  const written = boxes.map((box) => template(sources.find((one) => one.name === box)!.text).split("{{").slice(1).map((one) => one.slice(0, one.indexOf("}}")).trim()));
  assert.deepEqual(written, [["readable(field.name)", "readable(field.text)", "field.hint"], ["readable(shows.text)", 'many(shows.hidden, "field")']]);
});

test("what a tool was given stands as names and values, and what an escape in the JSON hides is seen", async () => {
  const input = String.raw`{"command":"cd shop\nls </dd><dt>quiet</dt> \u202etxt.eci\u001b[31m","a\u200bb‮":"\u200b","description":"List <b>all</b>"}`;
  const call = item("7.0", { kind: "call", call: "c", tool: shown("Bash"), input: shown(input) });
  const html = await render(call);
  const [purpose, command] = [html.indexOf(">description</dt>"), html.indexOf(">command</dt>")];
  assert.ok(purpose !== -1 && purpose < command, html);
  assert.ok(html.includes('aria-label="what the tool was given"') && html.includes(">List &lt;b&gt;all&lt;/b&gt;</p>"), html);
  assert.ok(html.includes(">cd shop\nls &lt;/dd&gt;&lt;dt&gt;quiet&lt;/dt&gt; \\u{202e}txt.eci\\u{1b}[31m</p>"), html);
  assert.ok(html.includes(">a\\u200bb\\u{202e}</dt>") && html.includes(">\\u{200b}</p>"), html);
  for (const hidden of ["\u{1b}", "\u{202e}", "\u{200b}"]) assert.equal(count(html, hidden), 0);
  assert.equal(count(html, "<dt"), 3);
  assert.equal(count(html, "<button"), 0, "a call of four lines is short");
});

test("a long call shows its start and its true length, and a call that does not read stands as it is", async () => {
  const input = JSON.stringify({ command: Array.from({ length: 40 }, (_, n) => `step ${n + 1} of it`).join("\n"), description: "Run the steps" });
  const long = item("7.0", { kind: "call", call: "c", tool: shown("Bash"), input: shown(input) });
  const folded = await render(long);
  assert.ok(folded.includes("step 5 of it") && !folded.includes("step 6 of it") && folded.includes('role="note">goes on, 40 lines in all</span>'), folded);
  assert.ok(folded.includes(`Show all of what the tool was given: 41 lines, ${input.length} bytes`), folded);
  assert.ok((await render(long, { open: true })).includes("step 40 of it</p>"));
  const cut = await render(item("7.0", { kind: "call", call: "c", tool: shown("Write"), input: shown('{"text":"one\\ntw', { cut: true, bytes: 90_000 }) }));
  assert.ok(cut.includes(">one\ntw</p>") && cut.includes("Hive gives the first 16 of 90,000 bytes."), cut);
  assert.ok((await render(item("7.0", { kind: "call", call: "c", tool: shown("x"), input: shown("no <json>") }))).includes(">no &lt;json&gt;</p>"));
});

test("a letter that is written from right to left turns no line of a call or of what a tool gave back, and turns the words of a person as before", async () => {
  const input = JSON.stringify({ command: "\u05d0 && rm -r old", "\u0627": "\u0627 b" });
  const html = await render(item("7.0", { kind: "call", call: "c", tool: shown("Bash"), input: shown(input) }));
  assert.ok(html.includes('<p dir="ltr">\u05d0 &amp;&amp; rm -r old</p>') && html.includes('<dt dir="ltr">\u0627</dt>') && html.includes('<p dir="ltr">\u0627 b</p>'), html);
  assert.ok((await render(item("7.0", { kind: "result", call: "c", outcome: "ok", text: shown("\u05d0 b") }, "tool"))).includes('<p dir="ltr">\u05d0 b</p>'));
  assert.ok((await render(item("7.0", { kind: "words", text: shown("\u05d0 b") }))).includes('<p dir="auto">\u05d0 b</p>'));
});

test("a list within a call is a list within its value, and what is left out of a start is said", async () => {
  const call = (input: object): TranscriptItem => item("7.0", { kind: "call", call: "c", tool: shown("Edit"), input: shown(JSON.stringify(input)) });
  const html = (await render(call({ edits: [{ old: "a", new: "" }] }))).replaceAll("<!--[-->", "").replaceAll("<!--]-->", "").replaceAll("<!---->", "");
  const nested = '<dt dir="ltr">edits</dt><dd><dl><div class="nests field"><dt dir="ltr">1</dt><dd><dl><div class="field"><dt dir="ltr">old</dt><dd><p dir="ltr">a</p></dd></div>';
  assert.ok(html.replaceAll('class="field nests"', 'class="nests field"').includes(nested), html);
  assert.ok(html.includes('<dt dir="ltr">new</dt><dd><span class="hint" role="note">empty</span></dd>'), html);
  assert.ok((await render(call(Object.fromEntries(Array.from({ length: 9 }, (_, n) => [`f${n}`, n]))))).includes('role="note">3 fields not shown</span>'));
});
