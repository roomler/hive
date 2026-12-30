// A stand-in for the program of the mock, `hive-mock-api`, for the test of the servers of the flows,
// which builds no mock and starts no browser. It takes the arguments of the mock and reads only
// `--home` and `--origin`, listens on a port of the loopback that the system gives, writes the
// `api.json` of the home, says the two lines of the mock, and answers `release <n>` and `stop` on its
// input as the mock does, and `append <n>` where it was started with `--transcripts`. Every request it
// answers with 404.
//
// Four arguments before those of the mock change what it does:
//
// - `--origin-first` makes it try the port of `--origin` before it asks the system for one, so that
//   it takes the port of the preview where that port is free while it starts.
// - `--end-at-once <file>` makes it write its home and the number of its process to `file` and end
//   before it says anything.
// - `--silent` makes it never say where it listens.
// - `--deaf` makes it read nothing of its input, so that no `stop` ends it.

import { writeFileSync } from "node:fs";
import { createServer } from "node:http";
import { join } from "node:path";
import { createInterface } from "node:readline";

/** The value after the argument `name`, where it is given. */
function value(name: string): string | undefined {
  const at = process.argv.indexOf(name);
  return at < 0 ? undefined : process.argv[at + 1];
}

const home = value("--home");
if (home === undefined) throw new Error("the stand-in of the mock was given no home");

const told = value("--end-at-once");
if (told !== undefined) {
  writeFileSync(told, JSON.stringify({ home, pid: process.pid }));
  process.exit(0);
}

const server = createServer((_request, answer) => answer.writeHead(404).end());
const listen = (port: number): Promise<void> =>
  new Promise<void>((done, fail) => {
    server.once("error", fail);
    server.listen(port, "127.0.0.1", done);
  });
const origin = value("--origin");
if (process.argv.includes("--origin-first") && origin !== undefined) {
  await listen(Number(new URL(origin).port)).catch(() => listen(0));
} else {
  await listen(0);
}
const address = server.address();
if (address === null || typeof address === "string") throw new Error("the system gave the stand-in no port");
const file = join(home, "api.json");
writeFileSync(file, JSON.stringify({ port: address.port, token: "stand-in" }));
if (!process.argv.includes("--silent")) process.stdout.write(`listening on http://127.0.0.1:${address.port}\napi.json at ${file}\n`);

if (process.argv.includes("--deaf")) await new Promise<never>(() => undefined);
for await (const line of createInterface({ input: process.stdin })) {
  if (line === "stop") break;
  const release = /^release (\d+)$/.exec(line);
  if (release !== null) process.stdout.write(`released ${release[1]}\n`);
  if (/^append \d+$/.test(line)) process.stdout.write(value("--transcripts") === undefined ? "no conversation\n" : `${line}\n`);
}
server.close();
