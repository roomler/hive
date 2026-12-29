// A stand-in for the API of Hive's daemon, for the tests alone: a server on loopback, at a port
// that the system hands out, that answers each route from a table of the test, proves every answer
// to a well-formed `Hive-Nonce` under the key that it is given, as the daemon does, and keeps each
// request that it was asked. A refusal has the body `Problem` of the API document. It reaches no
// network and starts no process.

import crypto from "node:crypto";
import http from "node:http";

/** An invented proof key: 64 hexadecimal digits in lower case. */
export const KEY = "0123456789abcdef".repeat(4);

/** An invented token. */
export const TOKEN = "invented-token";

/**
 * @typedef {object} Asked
 * @property {string} route
 * @property {string | undefined} method
 * @property {Record<string, string>} query
 * @property {Record<string, string | string[] | undefined>} headers
 */

/**
 * Starts a stand-in.
 * @param {(route: string, query: Record<string, string>) => { status?: number, body: unknown } | undefined} answer
 * @param {{ key?: string }} [how] the key that proves the answers, which a test may make wrong
 * @returns {Promise<{ port: number, asked: Asked[], close: () => Promise<void> }>}
 */
export async function standIn(answer, how = {}) {
  const key = how.key ?? KEY;
  /** @type {Asked[]} */
  const asked = [];
  const server = http.createServer((request, response) => {
    const url = new URL(request.url ?? "/", "http://127.0.0.1");
    const query = Object.fromEntries(url.searchParams);
    asked.push({ route: url.pathname, method: request.method, query, headers: request.headers });
    const nonce = request.headers["hive-nonce"];
    if (typeof nonce === "string" && /^[0-9A-Fa-f]{32}$/.test(nonce)) {
      response.setHeader("hive-proof", crypto.createHmac("sha256", Buffer.from(key, "hex")).update(Buffer.from(nonce, "hex")).digest("hex"));
    }
    const given = request.headers.authorization === `Bearer ${TOKEN}` ? answer(url.pathname, query) : { status: 401, body: { error: "token_refused", message: "The request carries a token that the server does not know." } };
    response.statusCode = given?.status ?? (given === undefined ? 404 : 200);
    response.setHeader("content-type", "application/json");
    response.end(JSON.stringify(given?.body ?? { error: "not_found", message: "No such route, or no such thing at a route." }));
  });
  await new Promise((done) => server.listen(0, "127.0.0.1", () => done(undefined)));
  const address = server.address();
  const port = typeof address === "object" && address !== null ? address.port : 0;
  return { port, asked, close: () => new Promise((done) => server.close(() => done(undefined))) };
}
