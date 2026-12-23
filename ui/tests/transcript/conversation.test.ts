// What the view of a conversation says at its foot where the daemon refuses the stream of new lines, as Vue
// draws it once the answers came. The rules of the stream are held without a page (`follow.test.ts`), and
// what the view does in a browser by its flows (`ends/`).

import assert from "node:assert/strict";
import { after, before, test } from "node:test";

import { computed, createSSRApp, ref, type Component } from "vue";
import { renderToString } from "vue/server-renderer";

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

/** The view of a conversation of two lines, drawn once `stream` answered the request of its stream. */
async function drawn(stream: () => Response): Promise<string> {
  const { default: view } = await renderer.module<{ default: Component }>("/src/transcript/Conversation.vue");
  const { SHELL } = await renderer.module<typeof import("../../src/shell/context.ts")>("/src/shell/context.ts");
  const { Api } = await renderer.module<typeof import("../../src/api/client.ts")>("/src/api/client.ts");
  const { LiveHub } = await renderer.module<typeof import("../../src/shell/live/store.ts")>("/src/shell/live/store.ts");
  const clock = new HandClock();
  const never = new Promise<never>(() => {});
  const api = new Api(async (target) => {
    if (target.startsWith("/v1/transcripts/s1/live")) return stream();
    return target.startsWith("/v1/transcripts/s1") ? new Response(JSON.stringify(page(lines(1, 2), { newer: "2.a" }))) : never;
  }, { token: () => "t" });
  const shell = { api, live: new LiveHub(clock, () => never), clock, installation: ref({ zone: "UTC", serves: [] }), projects: ref([]), chosen: ref(null), within: computed(() => []), goWithin: () => {} };
  const app = createSSRApp(view, { whose: { session: "s1", agent: null } }).provide(SHELL, shell as never);
  // Vue waits for this before it draws a component, and the answers come meanwhile.
  app.mixin({
    async serverPrefetch() {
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
