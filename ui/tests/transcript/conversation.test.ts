// What the view of a conversation says of whose it is, and at its foot where the daemon refuses the stream of
// new lines, as Vue draws it once the answers came. The rules of the stream are held without a page (`follow.test.ts`), and
// what the view does in a browser by its flows (`ends/`).

import assert from "node:assert/strict";
import { after, before, test } from "node:test";

import { computed, createSSRApp, h, ref, type Component } from "vue";
import { renderToString } from "vue/server-renderer";

import type { TalkGiven, TalkPart } from "../../src/transcript/parts.ts";
import { HandClock } from "../kit/clock.ts";
import { Renderer } from "../kit/render.ts";
import { lines, page } from "./items.ts";

let renderer: Renderer;
const window = Object.getOwnPropertyDescriptor(globalThis, "window");
before(async () => {
  renderer = await Renderer.start();
  // What the view asks of the window outside a browser: whether the page is hidden.
  Object.defineProperty(globalThis, "window", { configurable: true, value: { document: { hidden: false, addEventListener: () => {} }, navigator: {} } });
});
after(async () => {
  if (window === undefined) Reflect.deleteProperty(globalThis, "window");
  else Object.defineProperty(globalThis, "window", window);
  await renderer.close();
});

/** The view of a conversation of two lines, drawn once `stream` answered the request of its stream. `rest` answers
 * what is asked beside the conversation, and gives nothing where no answer comes. `parts` are what other blocks draw
 * in it, none unless a test gives some. */
async function drawn(stream: () => Response, rest: (path: string) => object | null = () => null, agent: string | null = null, parts: TalkPart[] = [], items: () => Response = () => new Response(JSON.stringify(page(lines(1, 2), { newer: "2.a" })))): Promise<string> {
  const { default: view } = await renderer.module<{ default: Component }>("/src/transcript/Conversation.vue");
  const { SHELL } = await renderer.module<typeof import("../../src/shell/context.ts")>("/src/shell/context.ts");
  const { Api } = await renderer.module<typeof import("../../src/api/client.ts")>("/src/api/client.ts");
  const { LiveHub } = await renderer.module<typeof import("../../src/shell/live/store.ts")>("/src/shell/live/store.ts");
  const clock = new HandClock();
  const never = new Promise<never>(() => {});
  const api = new Api(async (target) => {
    if (target.startsWith("/v1/transcripts/s1/live")) return stream();
    if (target.startsWith("/v1/transcripts/s1")) return items();
    const answer = rest(target.split("?")[0]!);
    const holds = target.startsWith("/v1/titles") ? { items: answer } : { item: answer };
    return answer === null ? never : new Response(JSON.stringify({ at: "2030-01-04T22:17:00.000Z", cursor: "c.1", ...holds }));
  }, { token: () => "t" });
  const shell = { api, live: new LiveHub(clock, () => never), clock, installation: ref({ zone: "UTC", serves: ["titles"] }), projects: ref([]), chosen: ref(null), within: computed(() => []), goWithin: () => {} };
  const app = createSSRApp(view, { whose: { session: "s1", agent }, parts }).provide(SHELL, shell as never);
  // Vue waits for this before it draws a component, and the answers come meanwhile.
  app.mixin({
    async serverPrefetch() {
      // What the page follows beside the conversation is asked for at the first move of its clock.
      clock.move(0);
      for (let turn = 0; turn < 20; turn += 1) await new Promise((done) => setImmediate(done));
    },
  });
  return renderToString(app);
}

const REFUSED = '<p class="problem refused" role="status">The daemon refused to give new lines: The cursor does not read. Load the page again to ask once more.</p>';

test("where the daemon refuses the stream, the foot says so with the reason, the list stays, and no line is promised", async () => {
  const html = await drawn(() => new Response(JSON.stringify({ error: "cursor_malformed", message: "The cursor does not read." }), { status: 400 }));
  assert.ok(html.includes(REFUSED), html.slice(html.indexOf("<footer")));
  assert.ok(html.includes('data-item="1.0"') && html.includes('data-item="2.0"'));
  assert.ok(!html.includes('class="stream"'));
});

test("where the daemon has no place for the stream, the foot says that and no refusal", async () => {
  const html = await drawn(() => new Response(JSON.stringify({ error: "busy", message: "No place." }), { status: 503 }));
  assert.ok(html.includes('<p class="stream">Hive serves as many conversations at once as it can.'), html.slice(html.indexOf("<footer")));
  assert.ok(!html.includes("The daemon refused"));
});

const LIVE = (): Response => new Response(JSON.stringify({ error: "busy", message: "No place." }), { status: 503 });

/** The run of the session, whose log never answers. */
function run(project: string, name: string, placement: object, state = "running", lead = "lead", day = "2030-01-04") {
  const session = { session: { id: "s1", agent: "a1", generation: 2, started_at: `${day}T21:40:00.000Z`, end: null, placement }, run: "r1", state, since: `${day}T22:14:00.000Z` };
  const time = { total: 0, model: 0, tools: 0, waiting: 0 };
  const tree = { run: { run: { id: "r1", name }, project_path: project }, sessions: [session], agents: [{ agent: { id: "a1", name: lead }, time }, { agent: { id: "a2", name: "counter", end: null }, started_at: "2030-01-04T22:02:00.000Z", time }] };
  return (path: string): object | null => (path === "/v1/sessions/s1" ? session : path === "/v1/runs/r1/tree" ? tree : null);
}
/** The text of the part of the page between two marks, without its tags. */
const said = (html: string, from: string, to: string): string => {
  const part = html.slice(html.indexOf(from), html.indexOf(to, html.indexOf(from)));
  return part.split("<").map((piece) => piece.slice(piece.indexOf(">") + 1)).join("").trim();
};
const top = (html: string): string => said(html, '<div class="top">', '<header class="about">');
const about = (html: string): string => said(html, '<p class="of">', "</p>");

test("the head says whose conversation it is as soon as the run is there, while the log is still read", async () => {
  const html = await drawn(LIVE, run("shop/backend", "export-214", { kind: "observed", model: "model-a" }));
  assert.equal(top(html), "shop/backend / export-214 leadin a turn since 22:14");
  assert.equal(about(html), "session 2 of lead run shop/backend/export-214 started 21:40 with model-a");
  assert.ok(said(html, '<p class="now">', "</p>").startsWith("The agent works since 22:14, 3m"), html.slice(html.indexOf("<footer")));
  const other = await drawn(LIVE, run("shop", "export", { kind: "observed", model: null }, "idle"));
  assert.ok(top(other).endsWith("idle since 22:14") && about(other).endsWith("started 21:40"), "a model that is not known is not said");
});

test("the head of a worker names the worker and its own start, and no model of its host", async () => {
  const html = await drawn(LIVE, run("shop", "export", { kind: "observed", model: "model-a" }, "idle"), "a2");
  assert.ok(top(html).startsWith("shop / export counterworks since 22:02"), top(html));
  assert.equal(about(html), "in-session worker of lead run shop/export started 22:02");
});

test("a time of another day is said with its day, and an end with the time at which it was", async () => {
  const html = await drawn(LIVE, run("shop", "export", { kind: "observed", model: null }, "ended", "lead", "2030-01-03"));
  assert.ok(top(html).endsWith("ended at Thu 3 Jan  22:14"), top(html));
  assert.ok(about(html).endsWith("started Thu 3 Jan  21:40"), about(html));
  assert.ok(said(html, '<p class="now">', "</p>").startsWith("The session ended at Thu 3 Jan  22:14, 24h03m ago"), said(html, '<p class="now">', "</p>"));
});

test("a conversation that is over promises no new line, and one that goes on does", async () => {
  const open = (): Response => new Response(new ReadableStream({ start: (to) => to.enqueue(new TextEncoder().encode('id: 2.a\nevent: transcript_caught_up\ndata: {"cursor":"2.a"}\n\n')) }), { headers: { "content-type": "text/event-stream" } });
  const placement = { kind: "observed", model: null };
  assert.ok((await drawn(open, run("shop", "export", placement))).includes('<p class="stream">New lines come by themselves.'));
  assert.ok(!(await drawn(open, run("shop", "export", placement, "ended"))).includes('class="stream"'));
  assert.ok((await drawn(LIVE, run("shop", "export", placement, "ended"))).includes('<p class="stream">Hive serves as many'), "a stream that finds no place is said all the same");
});

test("a worker that the run does not hold has no head, and nothing of the session is said of it", async () => {
  const html = await drawn(LIVE, run("shop", "export", { kind: "observed", model: "model-a" }), "a9");
  assert.ok(!html.includes("<h2") && !html.includes('class="state"') && !html.includes('class="of"') && !html.includes('class="now"'), top(html));
});

test("the title of the session stands under the head as words of the session, with who gave it", async () => {
  const known = run("shop", "export", { kind: "observed", model: null });
  const titled = (text: string, by: string) => (path: string): object | null => (path === "/v1/titles" ? [{ session: "s1", title: { text, bytes: 1, cut: false, masked: 0 }, by }] : known(path));
  const html = await drawn(LIVE, titled("<b>Mend</b> the\u{202e} gate", "harness"));
  assert.ok(html.includes('<header class="about"><p class="titled"><span>Titled by the harness</span> <bdi class="text">&lt;b&gt;Mend&lt;/b&gt; the\\u{202e} gate</bdi></p>'), html.slice(html.indexOf('<header class="about">')).slice(0, 400));
  assert.ok((await drawn(LIVE, titled("Mend the gate", "given"))).includes("<span>Named</span>"));
  for (const without of [known, (path: string) => (path === "/v1/titles" ? [] : known(path))]) {
    const plain = await drawn(LIVE, without);
    assert.ok(!plain.includes("titled") && top(plain).startsWith("shop / export"), "without a title the head is what it was");
  }
});

test("a name in the head is text, and what hides in it is seen", async () => {
  const html = await drawn(LIVE, run("shop<b>\u{202e}x", "ex\u{200b}port", { kind: "observed", model: "m\u{202e}" }, "running", "le\u{202e}ad"));
  assert.ok(html.includes("shop&lt;b&gt;\\u{202e}x") && html.includes("ex\\u{200b}port") && html.includes("m\\u{202e}"), top(html));
  assert.ok(html.includes("session 2 of <bdi>le\\u{202e}ad</bdi>"), about(html));
  assert.ok(!html.includes("\u{202e}") && !html.includes("\u{200b}") && !html.includes("<b>"));
});

/** A part that writes down what it is given. */
const part = (name: string, place: TalkPart["place"], told: TalkGiven[] = []): TalkPart => ({
  name,
  place,
  component: { props: ["whose", "known", "behind", "talk"], render(this: TalkGiven) {
    told.push({ whose: this.whose, known: this.known, behind: this.behind, talk: this.talk });
    return h("i", { class: name.replace("/", "-") });
  } } as Component,
});

test("a part of another block stands after the last line or at the end of the foot, and is told whose conversation it is, what is known and what is held", async () => {
  const told: TalkGiven[] = [];
  const html = await drawn(LIVE, run("shop", "export", { kind: "chosen", model: null }), null, [part("talk/field", "foot", told), part("talk/said", "after")]);
  const at = (mark: string): number => html.indexOf(mark);
  assert.ok(at('data-item="2.0"') < at('class="talk-said"') && at('class="talk-said"') < at("<footer") && at("<footer") < at('class="talk-field"') && at('class="talk-field"') < at("</footer>"), html.slice(at("<footer")));
  const [given] = told;
  assert.deepEqual(given!.whose, { session: "s1", agent: null });
  assert.equal(given!.known?.session.session.id, "s1");
  assert.equal(given!.behind, false);
  assert.equal(given!.talk.held.end - given!.talk.held.first, 2);
  assert.ok(!(await drawn(LIVE)).includes('class="does"'), "a conversation with no part has no room for one");
});

test("a session that has said nothing yet has its parts, and one that the server does not know has none", async () => {
  const parts = [part("talk/field", "foot"), part("talk/said", "after")];
  const refuse = (status: number, error: string) => () => new Response(JSON.stringify({ error, message: "No." }), { status });
  assert.ok((await drawn(LIVE, () => null, null, parts, () => new Response(JSON.stringify(page([], { newer: "0.a" }))))).includes('class="talk-field"'));
  const none = await drawn(LIVE, () => null, null, parts, refuse(404, "not_found"));
  assert.ok(!none.includes('class="talk-field"') && !none.includes('class="talk-said"'), none);
});

test("a part is named after its folder, each by a name of its own, and no folder is no part", async () => {
  const { collectParts } = await renderer.module<typeof import("../../src/transcript/parts.ts")>("/src/transcript/parts.ts");
  assert.deepEqual(collectParts({}), []);
  const found = collectParts({ "../b/talk/part.ts": { parts: [part("talk/z", "foot")] }, "../a/talk/part.ts": { parts: [part("talk/b", "foot"), part("talk/a", "after")] } });
  assert.deepEqual(found.map((one) => one.name), ["talk/b", "talk/a", "talk/z"]);
  for (const name of ["talk", "talk/", "other/field"]) assert.throws(() => collectParts({ "../a/talk/part.ts": { parts: [part(name, "foot")] } }), /is named/);
  assert.throws(() => collectParts({ "../a/talk/part.ts": { parts: [part("talk/a", "foot"), part("talk/a", "after")] } }), /two parts/);
});
