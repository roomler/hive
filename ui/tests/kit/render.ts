// The component layer: a component of the page rendered to HTML in the test's own process, with
// the props that a test gives, through the server of Vite in its mode for a server, which compiles
// a `.vue` file as the build does. No browser and no network: the HTML is what the component's
// template makes of its props, and a test holds it to a snapshot. What a person does on the page,
// a key or a click, is the layer of the browser flows (`tests/kit/ends`).

import { fileURLToPath } from "node:url";

import { createServer, type ViteDevServer } from "vite";
import { createSSRApp, type Component } from "vue";
import { renderToString } from "vue/server-renderer";

/** The folder `ui/`. */
export const UI = fileURLToPath(new URL("../..", import.meta.url));

/** Renders components of one test file. */
export class Renderer {
  readonly #server: ViteDevServer;

  private constructor(server: ViteDevServer) {
    this.#server = server;
  }

  /** A renderer over the sources of `ui/`. Closed with `close` at the end of the file. */
  static async start(): Promise<Renderer> {
    const server = await createServer({
      root: UI,
      configFile: `${UI}/vite.config.ts`,
      logLevel: "error",
      appType: "custom",
      server: { middlewareMode: true, hmr: false, ws: false },
    });
    return new Renderer(server);
  }

  /** The module at `path`, from `ui/`, as the build makes it. */
  async module<T>(path: string): Promise<T> {
    return (await this.#server.ssrLoadModule(path)) as T;
  }

  /** The HTML of the component at `path`, from `ui/`, with `props`. */
  async render(path: string, props: Record<string, unknown>): Promise<string> {
    const module = (await this.#server.ssrLoadModule(path)) as { default: Component };
    return renderToString(createSSRApp(module.default, props));
  }

  async close(): Promise<void> {
    await this.#server.close();
  }
}
