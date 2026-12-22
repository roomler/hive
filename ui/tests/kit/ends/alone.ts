// A part of the page alone in a real engine: a script of the tests, with the components that it
// draws, built by Vite as the page is and served on the loopback, under the policy of the page, with
// no API behind it. For what a part does with the pointer and the keys before a tab holds it, or
// in a state that no golden log gives. The build is kept in memory and writes no file.

import { createServer } from "node:http";
import { fileURLToPath } from "node:url";

import vue from "@vitejs/plugin-vue";
import { build } from "vite";

import { POLICY } from "../../../src/shell/door/policy.ts";

const UI = fileURLToPath(new URL("../../..", import.meta.url));

/** A page that holds one script of the tests. */
export interface Alone {
  /** The origin of the page, which stands at `/`. */
  origin: string;
  close(): Promise<void>;
}

/** Builds the script at `entry`, from `ui/`, and serves a page that runs it, with an element
 * `#page` to draw into. */
export async function alone(entry: string): Promise<Alone> {
  const built = await build({
    root: UI,
    configFile: false,
    logLevel: "error",
    publicDir: false,
    plugins: [vue()],
    build: { write: false, target: "es2022", assetsInlineLimit: 0, modulePreload: { polyfill: false }, rolldownOptions: { input: `${UI}/${entry}` } },
  });
  if (Array.isArray(built) || !("output" in built)) throw new Error("the build of a part alone gives one output");
  const files = new Map<string, { type: string; body: string | Uint8Array }>();
  const head: string[] = [];
  for (const file of built.output) {
    const script = file.type === "chunk";
    files.set(`/${file.fileName}`, { type: script ? "text/javascript" : "text/css", body: script ? file.code : file.source });
    if (script && file.isEntry) head.push(`<script type="module" src="/${file.fileName}"></script>`);
    if (file.fileName.endsWith(".css")) head.push(`<link rel="stylesheet" href="/${file.fileName}">`);
  }
  files.set("/", { type: "text/html; charset=utf-8", body: `<!doctype html><html lang="en"><head><title>A part alone</title>${head.join("")}</head><body><div id="page"></div></body></html>` });
  const server = createServer((request, response) => {
    const file = files.get(request.url ?? "");
    response.writeHead(file === undefined ? 404 : 200, { "Content-Type": file?.type ?? "text/plain", "Content-Security-Policy": POLICY });
    response.end(file?.body);
  });
  await new Promise<void>((done, fail) => {
    server.once("error", fail);
    server.listen(0, "127.0.0.1", done);
  });
  const address = server.address();
  if (address === null || typeof address === "string") throw new Error("the page of a part alone has no port");
  return {
    origin: `http://127.0.0.1:${address.port}`,
    close: () =>
      new Promise<void>((done) => {
        server.closeAllConnections();
        server.close(() => done());
      }),
  };
}
