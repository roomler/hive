// A stand-in of Hive's commands, for the tests of the canary:
//
//   node hive.mjs hook claude-code [--home <home>]
//   node hive.mjs statusline --profile <key> [--home <home>]
//   node hive.mjs telemetry headers --port <port> [--home <home>]
//   node hive.mjs daemon --until-stdin-ends
//   node hive.mjs import transcripts <dir> --no-wait
//   node hive.mjs import check <dir>
//   node hive.mjs setup claude --config-dir <dir>
//   node hive.mjs keep
//
// A hook and the status line read their input whole, print what STAND_IN_HIVE_ANSWER holds (for
// the status line, a line of text where that is not set), and end with the code
// STAND_IN_HIVE_CODE, 0 where that is not set. The helper of telemetry prints the header of the
// token of the daemon whose `api.json` names its port.
//
// The daemon serves on 127.0.0.1, on the port STAND_IN_HIVE_PORT where it is set, as Hive's keeps
// its port across its starts. It writes `api.json` into HIVE_HOME once it serves and can answer: what it
// asks the system of itself, which on Windows takes as long as a PowerShell takes to start, it asks before. It takes the logs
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
// Where STAND_IN_HIVE_STEER is set, the daemon answers `GET /daemon/steer` with it: `on`, `off`, `unread` for a
// turn that Hive cannot read, or `lost` for one that only the first daemon of the home holds. With `on` it
// serves a session that it launches (`launching.mjs`), with the faults that STAND_IN_HIVE_FAULTS names, and
// `steer` and `answer` hand it their words. The session has two processes that sleep: its keeper, which is this
// program with the words `daemon keep` and no other, as Hive's is, and its harness, whose command line names the bench.
// Their ids and starts stand in the folder of the session as Hive writes them, `keeper.json` with a token beside
// the id, and the two files go as the session ends. The fault `stranger` starts a third that stands in no record and names the home by its real path,
// and `wrong-start` writes the starts of other processes. Its transcript lies in the profile of the bench, and it
// writes its file into the folder that the launch names.
//
// The command that STAND_IN_HIVE_FAILS names by its first word, as `setup` or `import`, ends with 3.
//
// Each command appends a line of JSON to the file STAND_IN_HIVE_LOG with its words and whether it
// got the key of the harness, and the daemon a line for each request with its path and whether it
// carried the token, and one once it serves, and never a value. With
// STAND_IN_STARTS=1 that line names its own process, by its id and its start, as a command that never ends always does.
import { spawn } from "node:child_process";
import fs from "node:fs";
import http from "node:http";
import path from "node:path";
import { Launching } from "./launching.mjs";
import { named, startOf } from "./start.mjs";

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
/** A command that ignores SIGTERM and never ends, once it has logged its own process. */
const unending = () => {
  process.on("SIGTERM", () => {});
  log({ deaf: true, process: { id: process.pid, start: startOf(process.pid) } });
  setInterval(() => {}, 1_000);
};

/** The session that the daemon launches, with real processes and real files. */
function launching() {
  const held = { workspace: "" };
  const faults = (process.env.STAND_IN_HIVE_FAULTS ?? "").split(",").filter(Boolean);
  /** @type {{ role: string, id: number, start: string, child: import("node:child_process").ChildProcess }[]} */
  let running = [];
  const sleeps = ["-e", "setInterval(() => {}, 1_000)"];
  const started = (/** @type {string} */ role, /** @type {string[]} */ args) => {
    const child = spawn(process.execPath, args, { stdio: "ignore", detached: true, windowsHide: true });
    child.unref();
    const id = child.pid ?? 0;
    return { role, id, start: startOf(id), child };
  };
  const folder = path.join(homeOf(), "sessions", "a-session");
  const files = [path.join(folder, "keeper.json"), path.join(folder, "tree.json")];
  const written = () => path.join(held.workspace, "notes", "launched.txt");
  const transcript = path.join(process.env.CLAUDE_CONFIG_DIR ?? "", "projects", "workspace", "0c4a7000-0000-4000-8000-00000000c4a8.jsonl");
  const session = new Launching({
    faults,
    file: {
      read: () => say(fs.existsSync(written()) ? written() : undefined) || null,
      write: (text) => {
        fs.mkdirSync(path.dirname(written()), { recursive: true });
        fs.writeFileSync(written(), text);
      },
    },
    processes: {
      start: () => {
        running = [started("keeper", [process.argv[1], "daemon", "keep"]), started("harness", [...sleeps, path.join(homeOf(), "..", "harness", "bin", "claude")])];
        const strangers = faults.includes("stranger") ? [started("stranger", [...sleeps, path.join(fs.realpathSync.native(homeOf()), "accounts.toml")])] : [];
        const [keeper, harness] = running;
        log({ pids: running.map(({ id }) => id), strangers: strangers.map(({ id }) => id), starts: [...running, ...strangers].map(({ id, start }) => ({ id, start })) });
        const as = (/** @type {string} */ start) => (faults.includes("wrong-start") ? `${BigInt(start) + 90_000_000n}` : start);
        fs.mkdirSync(folder, { recursive: true });
        fs.writeFileSync(files[0], `{"port":1,"token":"a_private_word","proof":"a_private_word","keeper":${keeper.id},"since":"2030-01-07T00:00:00.000Z"}`);
        fs.writeFileSync(files[1], `{"harness":${harness.id},"start":${as(harness.start)},"keeper_start":${as(keeper.start)},"boot":null}`);
      },
      list: () => running,
      end: (role) => {
        for (const one of running) if (role === undefined || one.role === role) one.child.kill("SIGKILL");
        running = role === undefined ? [] : running.filter((one) => one.role !== role);
      },
    },
  });
  return {
    run: (/** @type {string[]} */ given) => {
      if (given[1] === "launch") held.workspace = given[2];
      return session.run(given);
    },
    get: (/** @type {string} */ at) => {
      const answer = session.get(at);
      if (session.state === "ended") for (const file of files) fs.rmSync(file, { force: true });
      // The harness writes its file as it goes, and its last line may be half there.
      if (session.lines.length > 0) {
        fs.mkdirSync(path.dirname(transcript), { recursive: true });
        fs.writeFileSync(transcript, `${session.lines.map((line) => JSON.stringify(line)).join("\n")}\n{"type":"us`);
      }
      return answer;
    },
  };
}

if (words.join(" ") === "daemon keep") {
  setInterval(() => {}, 1_000);
} else if (words[0] === "daemon") {
  const launched = process.env.STAND_IN_HIVE_STEER === "on" ? launching() : null;
  const deaf = process.env.STAND_IN_HIVE_DAEMON_DEAF === "1";
  const home = homeOf();
  const file = path.join(home, "api.json");
  // With `lost` the first daemon of a home holds steer on, and each later one off.
  const served = path.join(home, "served");
  const again = fs.existsSync(served);
  if (process.env.STAND_IN_HIVE_STEER === "lost") fs.writeFileSync(served, "");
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
      } else if (request.url === "/daemon/steer" && ["off", "unread", "lost"].includes(process.env.STAND_IN_HIVE_STEER ?? "")) {
        const said = process.env.STAND_IN_HIVE_STEER;
        answer.writeHead(200, { "content-type": "application/json" }).end(JSON.stringify({ holds: said === "lost" && !again, next: false, why: said === "unread" ? "unread" : "never", launched: [] }));
      } else if (launched !== null && request.method === "POST" && request.url === "/stand-in/run") {
        answer.writeHead(200).end(JSON.stringify(launched.run(JSON.parse(body))));
      } else if (launched !== null && request.method === "GET") {
        const { status, body: given } = launched.get(request.url ?? "");
        answer.writeHead(status, { "content-type": "application/json" }).end(JSON.stringify(given));
      } else {
        answer.writeHead(404).end();
      }
    });
  });
  server.listen(Number(process.env.STAND_IN_HIVE_PORT ?? "0"), "127.0.0.1", () => {
    const address = /** @type {import("node:net").AddressInfo} */ (server.address());
    // Before it says that it serves, since a test may look at the log as soon as it does.
    const own = named();
    fs.writeFileSync(`${file}.new`, JSON.stringify({ api: 1, port: address.port, token: TOKEN, proof: PROOF }));
    fs.renameSync(`${file}.new`, file);
    log({ serves: true, process: own, first: (process.env.PATH ?? process.env.Path ?? "").split(path.delimiter)[0], updates: process.env.DISABLE_AUTOUPDATER !== "1" });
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
} else if (words[0] === "steer" || words[0] === "answer") {
  log({});
  const api = JSON.parse(fs.readFileSync(path.join(homeOf(), "api.json"), "utf8"));
  const ran = await (await fetch(`http://127.0.0.1:${api.port}/stand-in/run`, { method: "POST", headers: { authorization: `Bearer ${api.token}` }, body: JSON.stringify(words) })).json();
  process.stdout.write(ran.out);
  process.stderr.write(ran.err);
  process.exitCode = ran.code;
} else if (words[0] === process.env.STAND_IN_HIVE_FAILS) {
  log({});
  process.exitCode = 3;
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
