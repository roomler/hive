// A stand-in of Hive's commands, for the tests of the canary:
//
//   node hive.mjs hook claude-code [--home <home>]
//   node hive.mjs statusline --profile <key> [--home <home>]
//   node hive.mjs telemetry headers --port <port> [--home <home>]
//   node hive.mjs daemon --until-stdin-ends
//   node hive.mjs import transcripts <dir> --no-wait
//   node hive.mjs import check <dir>
//
// A hook and the status line read their input whole, print what STAND_IN_HIVE_ANSWER holds (for
// the status line, a line of text where that is not set), and end with the code
// STAND_IN_HIVE_CODE, 0 where that is not set. The helper of telemetry prints the header of the
// token of the daemon whose `api.json` names its port.
//
// The daemon serves on 127.0.0.1, on the port STAND_IN_HIVE_PORT where it is set, as Hive's keeps
// its port across its starts. It writes `api.json` into HIVE_HOME once it serves, takes the logs
// of telemetry with its token, answers `GET /v1/cost` with the table of the file
// STAND_IN_HIVE_COST, and at the end of its input removes `api.json` and ends. `import transcripts`
// says that it listed the folder, and `import check` prints the census in the file
// STAND_IN_HIVE_CHECK and ends with the code STAND_IN_HIVE_CHECK_CODE, or prints a census of no
// unknown shape and ends with 0.
//
// Where STAND_IN_HIVE_SAY names a file, `import` prints its text on its standard error, and where
// STAND_IN_HIVE_DAEMON_SAY names one, the daemon prints its text on both of its streams once it
// serves, as a Hive that printed what it read would. With STAND_IN_HIVE_DAEMON_DEAF=1 the daemon
// ignores the end of its input and SIGTERM, and prints a line every 20 ms, so that a test sees the
// canary end it by force and wait for its end. Where STAND_IN_HIVE_DAEMON_LATER names a file as
// well, it prints in place of those lines the text of that file once, as soon as the file is
// there, so that a test sees a daemon write a key in two parts, the second after the step ended.
// With STAND_IN_HIVE_DEAF=1 `import`, a hook, the status line and the helper of telemetry ignore
// SIGTERM and never end, once they have logged their own id of process, so that a test sees the
// canary end a command of Hive's by force at its bound, and the recorder end one by force once the
// harness ended the recorder.
//
// Each command appends a line of JSON to the file STAND_IN_HIVE_LOG with its words and whether it
// got the key of the harness, and the daemon a line for each request with its path and whether it
// carried the token, and one with its own id of process once it serves, and never a value.
import fs from "node:fs";
import http from "node:http";
import path from "node:path";

const words = process.argv.slice(2);
const keyed = Object.keys(process.env).some((name) => name.toUpperCase() === "ANTHROPIC_API_KEY");
const say = (/** @type {string | undefined} */ file) => (file ? fs.readFileSync(file, "utf8") : "");
const log = (/** @type {object} */ line) => {
  if (process.env.STAND_IN_HIVE_LOG) fs.appendFileSync(process.env.STAND_IN_HIVE_LOG, `${JSON.stringify({ words, keyed, ...line })}\n`);
};
const homeOf = () => {
  const at = words.indexOf("--home");
  return at >= 0 ? words[at + 1] : (process.env.HIVE_HOME ?? "");
};
/** The token and the proof key of the stand-in: invented, 43 characters of base64url each. */
const TOKEN = "standInTokenOfHive0000000000000000000000001";
const PROOF = "standInProofKeyOfHive000000000000000000001";
/** A command that ignores SIGTERM and never ends, once it has logged its own id of process. */
const unending = () => {
  process.on("SIGTERM", () => {});
  log({ deaf: true, pid: process.pid });
  setInterval(() => {}, 1_000);
};

if (words[0] === "daemon") {
  const deaf = process.env.STAND_IN_HIVE_DAEMON_DEAF === "1";
  const home = homeOf();
  const file = path.join(home, "api.json");
  const server = http.createServer((request, answer) => {
    let body = "";
    request.on("data", (chunk) => (body += chunk));
    request.on("end", () => {
      const carried = request.headers.authorization === `Bearer ${TOKEN}`;
      log({ request: `${request.method} ${request.url?.split("?")[0]}`, carried, bytes: body.length, query: request.url?.split("?")[1] ?? null });
      if (!carried) {
        answer.writeHead(401).end();
      } else if (request.method === "POST" && request.url === "/telemetry/claude-code/v1/logs") {
        answer.writeHead(200, { "content-type": "application/json" }).end('{"partialSuccess":{}}');
      } else if (request.method === "GET" && request.url?.startsWith("/v1/cost?") && process.env.STAND_IN_HIVE_COST) {
        answer.writeHead(200, { "content-type": "application/json" }).end(fs.readFileSync(process.env.STAND_IN_HIVE_COST));
      } else {
        answer.writeHead(404).end();
      }
    });
  });
  server.listen(Number(process.env.STAND_IN_HIVE_PORT ?? "0"), "127.0.0.1", () => {
    const address = /** @type {import("node:net").AddressInfo} */ (server.address());
    fs.writeFileSync(`${file}.new`, JSON.stringify({ api: 1, port: address.port, token: TOKEN, proof: PROOF }));
    fs.renameSync(`${file}.new`, file);
    log({ serves: true, pid: process.pid });
    process.stdout.write(say(process.env.STAND_IN_HIVE_DAEMON_SAY));
    process.stderr.write(say(process.env.STAND_IN_HIVE_DAEMON_SAY));
    const later = process.env.STAND_IN_HIVE_DAEMON_LATER;
    let printed = false;
    if (deaf) {
      setInterval(() => {
        if (!later) process.stdout.write("a line of a daemon that does not end\n");
        else if (!printed && fs.existsSync(later)) {
          printed = true;
          process.stdout.write(fs.readFileSync(later, "utf8"));
        }
      }, 20);
    }
  });
  process.stdin.resume();
  if (deaf) process.on("SIGTERM", () => {});
  process.stdin.on("end", () => {
    if (deaf) return;
    fs.rmSync(file, { force: true });
    log({ stopped: true });
    server.close();
    server.closeAllConnections();
  });
} else if (words[0] === "telemetry") {
  if (process.env.STAND_IN_HIVE_DEAF === "1") {
    unending();
  } else {
    const api = JSON.parse(fs.readFileSync(path.join(homeOf(), "api.json"), "utf8"));
    log({});
    if (String(api.port) === words[words.indexOf("--port") + 1]) process.stdout.write(`${JSON.stringify({ Authorization: `Bearer ${api.token}` })}\n`);
  }
} else if (words[0] === "import") {
  log({});
  process.stderr.write(say(process.env.STAND_IN_HIVE_SAY));
  if (process.env.STAND_IN_HIVE_DEAF === "1") {
    unending();
  } else if (words[1] === "check") {
    process.stdout.write(process.env.STAND_IN_HIVE_CHECK ? fs.readFileSync(process.env.STAND_IN_HIVE_CHECK, "utf8") : "transcripts read: 1, lines: 2\nread     user                             2.1.348      1\nread     assistant                        2.1.348      1\nskipped 0 of 2 lines: 0.00 %\n");
    process.exitCode = Number(process.env.STAND_IN_HIVE_CHECK_CODE ?? "0");
  } else {
    process.stdout.write(`listed ${words[2]}\n`);
  }
} else if (process.env.STAND_IN_HIVE_DEAF === "1") {
  unending();
} else {
  /** @type {Buffer[]} */
  const chunks = [];
  process.stdin.on("data", (chunk) => chunks.push(chunk));
  process.stdin.on("end", () => {
    log({ input: Buffer.concat(chunks).length });
    process.stdout.write(process.env.STAND_IN_HIVE_ANSWER ?? (words[0] === "statusline" ? "stand-in of Hive\n" : ""));
    process.exitCode = Number(process.env.STAND_IN_HIVE_CODE ?? "0");
  });
}
