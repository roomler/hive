// A component of the actions drawn under a shell, which the control that sends a command asks for its
// clock. The clock is moved by hand and stands still, and the shell holds what the test gives it beside.

import { type Component, createSSRApp, h, provide } from "vue";
import { renderToString } from "vue/server-renderer";

import type { SHELL, Shell } from "../../src/shell/context.ts";
import { HandClock } from "../kit/clock.ts";
import type { Renderer } from "../kit/render.ts";

/** The HTML of the component at `path`, from `ui/`, with `props`, a line for each block, under
 * a shell with `api` and what `more` holds. */
export async function drawn(renderer: Renderer, path: string, props: Record<string, unknown>, api: object = {}, more: object = {}): Promise<string> {
  const context = await renderer.module<{ SHELL: typeof SHELL }>("/src/shell/context.ts");
  const { default: component } = await renderer.module<{ default: Component }>(path);
  const app = createSSRApp({
    setup() {
      provide(context.SHELL, { clock: new HandClock(), api, installation: { value: { serves: ["inbox"] } }, live: { subscribe: () => () => undefined }, ...more } as unknown as Shell);
      return () => h(component, props);
    },
  });
  const html = await renderToString(app);
  return html.split(/<!--[^>]*-->| data-v-[0-9a-f]+/).join("").replace(/<(button|div|p)\b/g, "\n<$1").trim();
}
