// A server of the page whose files a flow takes away, as a daemon of another build has none of them, and which the
// flow lets answer nothing, as a daemon that is away: the preview of the build before the mock, with a door of the
// flow's before both.

import { existsSync, readFileSync } from "node:fs";
import type { ServerResponse } from "node:http";
import type { Socket } from "node:net";
import { join } from "node:path";

import { mock, type Server } from "../../kit/ends/servers.ts";
import { mockProgram } from "../../kit/record.ts";
import { UI } from "../../kit/render.ts";

/** What stands between the page and its server. A flow changes it as it goes. */
export class Between {
  /** Whether the server has this file no more, asked at each request of a file of the page. */
  gone: (file: string) => boolean = () => false;
  /** What the document says now, of what the build made. */
  document: (html: string) => string = (html) => html;
  /** Every file of the page that was asked for, in their order. */
  readonly files: string[] = [];
  #away = false;
  readonly #open = new Set<Socket>();

  /** Nobody answers any more, and every connection that stood is cut. */
  goes(): void {
    this.#away = true;
    for (const socket of this.#open) socket.destroy();
  }

  comes(): void {
    this.#away = false;
  }

  holds(socket: Socket): void {
    this.#open.add(socket);
    socket.once("close", () => this.#open.delete(socket));
  }

  /** Answers a request where the page is not to have what the build holds. Gives whether it did. */
  answers(target: string, socket: Socket, answer: ServerResponse): boolean {
    if (this.#away) {
      socket.destroy();
      return true;
    }
    const path = target.split("?", 1)[0]!;
    if (path.startsWith("/assets/")) {
      const file = path.slice("/assets/".length);
      this.files.push(file);
      if (!this.gone(file)) return false;
      answer.writeHead(404, { "Content-Type": "application/json" }).end("{}");
      return true;
    }
    if (path !== "/" && !path.startsWith("/ui/")) return false;
    answer.writeHead(200, { "Content-Type": "text/html; charset=utf-8", "Cache-Control": "no-cache" }).end(this.document(readFileSync(join(UI, "dist", "index.html"), "utf8")));
    return true;
  }
}

/** The mock on a golden log, and the page before it with `between` in the way. */
export function behind(log: string, between: Between, more: readonly string[] = []): Promise<Server> {
  return mock(
    log,
    {
      command() {
        const program = mockProgram();
        if (!existsSync(program)) throw new Error(`no mock at ${program}`);
        return [program];
      },
      async preview(port, api, letGo) {
        const { preview } = await import("vite");
        const server = await preview({
          root: UI,
          configFile: join(UI, "vite.config.ts"),
          logLevel: "silent",
          plugins: [
            {
              name: "hive-between",
              enforce: "post",
              async configurePreviewServer(made) {
                made.httpServer.on("connection", (socket: Socket) => between.holds(socket));
                made.middlewares.use((request, answer, next) => {
                  if (!between.answers(request.url ?? "/", request.socket, answer as ServerResponse)) next();
                });
                await letGo();
              },
            },
          ],
          preview: { host: "127.0.0.1", port, strictPort: true, open: false, proxy: { "/v1": { target: api, changeOrigin: true } } },
        });
        return { close: () => server.close() };
      },
    },
    more,
  );
}

/** A build of the page by another name, as the document of a later build says it. */
export const LATER = (html: string): string => html.replace(/\/assets\/index-[^".]+\.js/, "/assets/index-of-a-later-build.js");
