// A front between the preview of the build and the mock, for a flow that needs an answer of a shape
// that no golden log holds: an agent whose parent is not in the answer, with generations and
// children of its own, or an installation in a zone other than UTC. The golden logs are the test
// kit's (B06), and none of them holds such a card or such a zone.
//
// The front passes every request on to the mock as it came, with the mock's `Host`, and passes the
// answer back as the mock gave it, a stream as it streams. Only the answer of a `GET` whose path a
// flow's change names, and that the mock answered with 200, is read whole, changed by that function,
// and written again. The oracle of a flow asks the mock itself (`Server.ask`), so it reads the
// answers unchanged.

import { existsSync } from "node:fs";
import { createServer, type IncomingHttpHeaders, request } from "node:http";
import { join } from "node:path";
import { fileURLToPath } from "node:url";

import type { Parts } from "../../kit/ends/servers.ts";
import { mockProgram } from "../../kit/record.ts";

/** The folder `ui/`. */
const UI = fileURLToPath(new URL("../../..", import.meta.url));

/** How a flow changes an answer: for the path of a request and its query, the function that changes
 * the answer, or `null` where the answer passes as the mock gave it. */
export type Change = (path: string, query: URLSearchParams) => ((answer: unknown) => unknown) | null;

/** A front on a port of the loopback that the system gives. */
async function front(api: string, change: Change): Promise<{ origin: string; close(): Promise<void> }> {
  const target = new URL(api);
  const server = createServer((asked, answer) => {
    const path = asked.url ?? "/";
    const { pathname, searchParams } = new URL(path, api);
    const changed = asked.method === "GET" ? change(pathname, searchParams) : null;
    const headers: IncomingHttpHeaders = { ...asked.headers, host: target.host };
    if (changed !== null) headers["accept-encoding"] = "identity";
    const onward = request({ host: target.hostname, port: target.port, method: asked.method, path, headers }, (back) => {
      if (changed === null || back.statusCode !== 200) {
        answer.writeHead(back.statusCode ?? 502, back.headers);
        back.pipe(answer);
        return;
      }
      const parts: Buffer[] = [];
      back.on("data", (part: Buffer) => parts.push(part));
      back.on("end", () => {
        const body = Buffer.from(JSON.stringify(changed(JSON.parse(Buffer.concat(parts).toString("utf8")))));
        const { "transfer-encoding": _, ...kept } = back.headers;
        answer.writeHead(200, { ...kept, "content-length": String(body.length) }).end(body);
      });
    });
    onward.on("error", () => {
      if (!answer.headersSent) answer.writeHead(502);
      answer.end();
    });
    asked.pipe(onward);
  });
  await new Promise<void>((done, fail) => {
    server.once("error", fail);
    server.listen(0, "127.0.0.1", done);
  });
  const address = server.address();
  if (address === null || typeof address === "string") throw new Error("the system gave the front no port");
  return {
    origin: `http://127.0.0.1:${address.port}`,
    close: () =>
      new Promise<void>((done) => {
        // A stream of the page holds its connection open; the front ends it, as the preview does.
        server.closeAllConnections();
        server.close(() => done());
      }),
  };
}

/** The parts of the kit's mock (`mock` of `../../kit/ends/servers.ts`) with the front between the
 * preview of the build and the mock: the mock that cargo built, and the preview of Vite on
 * `ui/dist`, whose proxy sends `/v1` to the front. */
export function fronted(change: Change): Parts {
  return {
    command() {
      const program = mockProgram();
      if (!existsSync(program)) throw new Error(`no mock at ${program}: build it with cargo build -p hive-testkit --bin hive-mock-api`);
      return [program];
    },
    async preview(port, api, letGo) {
      if (!existsSync(join(UI, "dist", "index.html"))) throw new Error("no build of the page in ui/dist: run the build first");
      const between = await front(api, change);
      try {
        const { preview } = await import("vite");
        const server = await preview({
          root: UI,
          configFile: join(UI, "vite.config.ts"),
          logLevel: "silent",
          plugins: [{ name: "hive-let-go", enforce: "post", configurePreviewServer: () => letGo() }],
          preview: { host: "127.0.0.1", port, strictPort: true, open: false, proxy: { "/v1": { target: between.origin, changeOrigin: true } } },
        });
        return {
          close: async () => {
            await server.close();
            await between.close();
          },
        };
      } catch (error) {
        await between.close();
        throw error;
      }
    },
  };
}
