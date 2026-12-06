// Usage: node tools/ci/gate.mjs
//
// The ownership check as CI runs it. It is started by .github/workflows/owners.yml, from a checkout
// of the main branch, so the scripts that judge a change are never the change's own.
//
// It reads which pull request the run is for, asks the tracker for that pull request and for the
// ticket it names, fetches the commits of the change as data, and calls
// `node plan/owners.mjs check <block> --base <commit> --head <commit>`:
//   on a pull request   the head of the pull request against the tip of the branch it is to be merged into
//   in the merge queue  the commit the queue is about to land against the commit it lands on
//
// The block comes from the `Block:` line of the pull request, and it is held against the ticket of
// the `Ticket:` line: the open ticket of that block, as plan/tickets.json of the main branch
// records it, or an open contract-change ticket made in the name of that block. A change in the
// name of B01 is held against the map as the change itself made it, so for B01 the ticket and the
// person's merge are the guard.
//
// The text of a pull request and the names of its branches are written by whoever opened it. They
// are read here as data and never reach a shell. Nothing of the change is run.
//
// Reads GITHUB_EVENT_NAME, GITHUB_EVENT_PATH, GITHUB_REPOSITORY and GITHUB_TOKEN. Ends with 0 where
// the change keeps to the map, with 1 where it does not, and with 2 where the check could not run.
import fs from "node:fs";
import path from "node:path";
import { execFileSync, spawnSync } from "node:child_process";
import { fileURLToPath } from "node:url";
import { isMain } from "./main.mjs";

// The one line of a kind in the text of a pull request, as `Block: B02` or `Ticket: #2`.
function lineOf(body, name, value, example) {
  const found = [...(body || "").matchAll(new RegExp(`^${name}:[ \\t]*(.*?)[ \\t]*$`, "gm"))].map((m) => m[1]);
  if (found.length !== 1) return { problem: `The pull request has ${found.length || "no"} ${found.length > 1 ? "lines" : "line"} \`${name}:\`. It needs one, as \`${example}\`.` };
  const m = found[0].match(value);
  return m ? { value: m[1] } : { problem: `The line \`${name}: ${found[0]}\` is not read. It is written as \`${example}\`.` };
}

// The block and the ticket that a pull request names: { block, ticket, problems }.
export function namesOf(body) {
  const block = lineOf(body, "Block", /^(B\d\d)$/, "Block: B02");
  const ticket = lineOf(body, "Ticket", /^#(\d+)$/, "Ticket: #2");
  return { block: block.value ?? null, ticket: ticket.value ? Number(ticket.value) : null, problems: [block.problem, ticket.problem].filter(Boolean) };
}

// What a contract-change ticket says under one of its headings, as the form writes it.
const under = (body, heading) => ((body || "").match(new RegExp(`^### ${heading}[ \\t]*\\r?\\n+[ \\t]*(.*?)[ \\t]*\\r?$`, "m")) || [])[1] ?? null;

// Holds the ticket against the block. `tickets` is the record of the plan, block to { number }.
// Returns the problems, and none where the ticket stands behind a change of that block.
export function ticketFits(block, number, ticket, tickets) {
  if (!Object.hasOwn(tickets, block)) return [`${block} is no block of the plan.`];
  if (ticket === null) return [`Ticket #${number} does not exist in this repository.`];
  if (ticket.pull_request) return [`#${number} is a pull request. The \`Ticket:\` line names a ticket.`];
  const own = tickets[block].number === number;
  const labels = (ticket.labels || []).map((l) => (typeof l === "string" ? l : l.name));
  if (!own && !labels.includes("contract-change")) return [`#${number} is not the ticket of ${block}, which is #${tickets[block].number}, and it is no contract-change ticket.`];
  if (!own) {
    const named = under(ticket.body, "Made in the name of");
    if (named !== block) return [`The contract change #${number} is made in the name of ${named ?? "no block that can be read"}, and the pull request names ${block}.`];
  }
  if (ticket.state !== "open") return [`Ticket #${number} is closed. A change stands on an open ticket: for a block whose ticket is closed, a contract-change ticket.`];
  return [];
}

// Which pull request a run is for, with the commits where the event names them.
export function runOf(event, payload) {
  if (event === "pull_request_target" || event === "pull_request") {
    const pr = payload.pull_request;
    return pr ? { number: pr.number, head: pr.head.sha, base: null, baseRef: pr.base.ref } : null;
  }
  if (event === "merge_group") {
    const g = payload.merge_group || {};
    const m = (g.head_ref || "").match(/^refs\/heads\/gh-readonly-queue\/.+\/pr-(\d+)-[0-9a-f]+$/);
    return m && g.head_sha && g.base_sha ? { number: Number(m[1]), head: g.head_sha, base: g.base_sha, baseRef: null } : null;
  }
  return null;
}

if (isMain(import.meta.url)) {
  const root = path.resolve(path.dirname(fileURLToPath(import.meta.url)), "..", "..");
  const { GITHUB_EVENT_NAME: event, GITHUB_EVENT_PATH: eventPath, GITHUB_REPOSITORY: repo, GITHUB_TOKEN: token } = process.env;
  const api = process.env.GITHUB_API_URL || "https://api.github.com";
  const server = process.env.GITHUB_SERVER_URL || "https://github.com";
  const said = [];
  const say = (text) => (said.push(text), console.log(text));
  const end = (status) => {
    if (process.env.GITHUB_STEP_SUMMARY) fs.appendFileSync(process.env.GITHUB_STEP_SUMMARY, `### The ownership check\n\n${said.join("\n\n")}\n`);
    process.exit(status);
  };
  const stop = (text) => (say(`The check could not run. ${text}`), end(2));
  if (!event || !eventPath || !repo || !token) stop("It is started by a workflow, which gives it GITHUB_EVENT_NAME, GITHUB_EVENT_PATH, GITHUB_REPOSITORY and GITHUB_TOKEN.");
  const run = runOf(event, JSON.parse(fs.readFileSync(eventPath, "utf8")));
  if (!run) stop(`A run on ${event} names no pull request that can be read.`);

  // Asks the tracker. A 404 is an answer, anything else that is no success stops the check.
  const ask = async (what) => {
    const r = await fetch(`${api}/repos/${repo}/${what}`, { headers: { authorization: `Bearer ${token}`, accept: "application/vnd.github+json" } });
    if (r.status === 404) return null;
    if (!r.ok) stop(`The tracker answered ${r.status} for ${what}.`);
    return r.json();
  };
  const pull = await ask(`pulls/${run.number}`);
  if (!pull) stop(`Pull request #${run.number} was not found.`);
  say(`Pull request #${run.number}, ${event === "merge_group" ? "in the merge queue" : `to be merged into \`${pull.base.ref}\``}.`);

  const names = namesOf(pull.body);
  const problems = [...names.problems];
  const tickets = JSON.parse(fs.readFileSync(path.join(root, "plan", "tickets.json"), "utf8")).tickets;
  if (names.block && names.ticket) problems.push(...ticketFits(names.block, names.ticket, await ask(`issues/${names.ticket}`), tickets));
  else if (names.block && !Object.hasOwn(tickets, names.block)) problems.push(`${names.block} is no block of the plan.`);
  if (problems.length) {
    for (const p of problems) say(p);
    say("The check holds a change against the paths of the block it names, so it starts from these two lines. They are in the text of the pull request, as the template writes them.");
    end(1);
  }
  say(`It names block ${names.block} and ticket #${names.ticket}, and the ticket stands behind a change of that block.`);

  // The commits arrive as data. The token goes to git through its environment, for these fetches only.
  const env = { ...process.env, GIT_TERMINAL_PROMPT: "0", GIT_CONFIG_COUNT: "1", GIT_CONFIG_KEY_0: `http.${server}/.extraheader`, GIT_CONFIG_VALUE_0: `AUTHORIZATION: basic ${Buffer.from(`x-access-token:${token}`).toString("base64")}` };
  const git = (...argv) => execFileSync("git", argv, { cwd: root, env, encoding: "utf8", stdio: ["ignore", "pipe", "pipe"] }).trim();
  const fetchAs = (what, ref) => git("fetch", "--quiet", "--no-tags", "--force", `${server}/${repo}.git`, `${what}:${ref}`);
  let base = run.base;
  try {
    if (event === "merge_group") {
      fetchAs(run.base, "refs/gate/base");
      fetchAs(run.head, "refs/gate/head");
    } else {
      fetchAs(`refs/heads/${pull.base.ref}`, "refs/gate/base");
      fetchAs(`refs/pull/${run.number}/head`, "refs/gate/head");
      base = git("rev-parse", "refs/gate/base");
    }
    git("cat-file", "-e", `${run.head}^{commit}`);
  } catch (e) {
    stop(`The commits of the change could not be fetched: ${String(e.stderr || e.message).trim().split(/\r?\n/)[0]}`);
  }

  const check = spawnSync(process.execPath, [path.join(root, "plan", "owners.mjs"), "check", names.block, "--base", base, "--head", run.head], { cwd: root, encoding: "utf8" });
  const out = `${check.stdout || ""}${check.stderr || ""}`.trim();
  say(`\`node plan/owners.mjs check ${names.block} --base ${base.slice(0, 9)} --head ${run.head.slice(0, 9)}\`\n\n\`\`\`\n${out}\n\`\`\``);
  end(check.status === 0 ? 0 : check.status === 1 ? 1 : 2);
}
