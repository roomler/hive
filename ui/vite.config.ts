import vue from "@vitejs/plugin-vue";
import { defineConfig, type Plugin, type ProxyOptions } from "vite";

import { PAGE_POLICY } from "./src/shell/door/policy.ts";

// `vite build` writes the web UI to ui/dist: `index.html` and the files under `assets/`, each with
// the hash of its content in its name, and `.vite/manifest.json`, which names the chunks for the
// check of the build (`tests/shell/budget.ts`) and which the daemon does not embed. The daemon
// embeds the other two and serves the page for `/` and every path under `/ui/`, and each file under
// `/assets/` (B14). So no file is inlined as a `data:` address, which the policy of the page
// refuses, nothing is copied from a folder of public files, and no map of the sources is written.
//
// In development and in the preview of the tests, the page reaches the API through the proxy of
// this server, which writes the `Host` of the daemon: `HIVE_API` names the daemon or the mock,
// `http://127.0.0.1:<port>`, and the daemon or the mock admits the origin of this server.

/** The policy of the page, written into `index.html` by the build. The development server leaves
 * it out: its updates of the page in place need inline styles. */
function policy(): Plugin {
  return {
    name: "hive-policy",
    apply: "build",
    transformIndexHtml: () => [
      { tag: "meta", attrs: { "http-equiv": "Content-Security-Policy", content: PAGE_POLICY }, injectTo: "head-prepend" },
    ],
  };
}

const api = process.env.HIVE_API;
const proxy: Record<string, ProxyOptions> | undefined = api === undefined ? undefined : { "/v1": { target: api, changeOrigin: true } };

export default defineConfig({
  plugins: [vue(), policy()],
  publicDir: false,
  build: {
    target: "es2022",
    assetsInlineLimit: 0,
    modulePreload: { polyfill: false },
    reportCompressedSize: false,
    manifest: true,
    sourcemap: false,
  },
  server: { proxy, strictPort: true },
  preview: { proxy, strictPort: true },
});
