#!/usr/bin/env node
// Usage: node tools/recount/main.mjs <command> [flags]
//
// The recount of the acceptance of phase 1: an independent count of a run's cost from the harness's
// own transcripts, held against what Hive shows. It runs on the person's node and reads files there.
// Nothing that it reads leaves the node; the one text that may is `published.md`, and only once the
// gate of `publish.mjs` has passed it.
//
// Commands:
//   recount  --sessions <file of ids> [--projects <dir>] [--prices <toml>]...
//            The recount alone, from the transcripts of the given root sessions.
//   compare  --run <id or name> [--projects <dir>] [--prices <toml>]... [--out <dir>]
//            The recount and Hive's side of the run, compared. The root sessions are those of the
//            run's tree. Without `--prices` the shipped table and the home's are laid over each
//            other, as Hive lays them.
//   shape    --run <id or name>
//            How long the run ran and how many workers it had.
//   measure  --from <YYYY-MM-DD> [--to <YYYY-MM-DD>] [--out <file>]
//            The agent-hours and the cost by block, for the re-basing of the plan.
//
// Without `--out` the results go to `<home>/recount/<n>/`, a new folder for each comparison:
// `recount.json`, `hive.json`, `comparison.json` and `differences.jsonl`, which name what they read
// and stay on the node, and `published.md`, which names nothing.
//
// Exits 0 where the verdict is `within`, 1 where it is `outside` or `unexplained`, 2 on a wrong
// call, 3 where a side could not be read: no daemon of the user's own, a file missing, a table that
// does not read.

import { pathToFileURL } from "node:url";

/** The ways that the program ends. */
export const EXIT = { within: 0, outside: 1, usage: 2, unread: 3 };

/** The commands. */
export const COMMANDS = ["recount", "compare", "shape", "measure"];

/**
 * The flags of a call, as `--name value` pairs, a flag that is given twice kept in order.
 * @param {string[]} argv
 * @returns {{ command: string | null, flags: Record<string, string[]>, wrong: string[] }}
 */
export function parse(argv) {
  const [command = null, ...rest] = argv;
  /** @type {Record<string, string[]>} */
  const flags = {};
  /** @type {string[]} */
  const wrong = [];
  for (let at = 0; at < rest.length; at += 2) {
    const name = rest[at];
    const value = rest[at + 1];
    if (!name.startsWith("--") || value === undefined || value.startsWith("--")) {
      wrong.push(name);
      at -= 1;
      continue;
    }
    (flags[name.slice(2)] ??= []).push(value);
  }
  return { command: command && COMMANDS.includes(command) ? command : null, flags, wrong };
}

/**
 * Runs one call and gives its exit code.
 * @param {string[]} argv
 * @param {{ env: Record<string, string | undefined>, userHome: string, out: (s: string) => void, err: (s: string) => void }} io
 * @returns {Promise<number>}
 */
export async function main(argv, io) {
  const call = parse(argv);
  if (!call.command || call.wrong.length) {
    io.err("Usage: node tools/recount/main.mjs <recount|compare|shape|measure> [flags]\n");
    return EXIT.usage;
  }
  io.err(`to do: ${call.command}\n`);
  return EXIT.unread;
}

if (import.meta.url === pathToFileURL(process.argv[1] ?? "").href) {
  const os = await import("node:os");
  process.exitCode = await main(process.argv.slice(2), {
    env: process.env,
    userHome: os.homedir(),
    out: (s) => process.stdout.write(s),
    err: (s) => process.stderr.write(s),
  });
}
