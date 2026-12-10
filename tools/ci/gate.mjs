// Usage: node tools/ci/gate.mjs
//
// The ownership check as CI runs it. It is started by .github/workflows/owners.yml, from a checkout
// of the main branch, so the scripts that judge a change are never the change's own.
//
// It reads which pull request the run is for, asks the tracker for that pull request and for the
// ticket it names, fetches the commits of the change as data, and calls
// `node plan/owners.mjs check <block> --base <commit> --head <commit>`:
//   on a pull request   the head of the pull request against the tip of the branch it is to be merged into
//   in the merge queue  the commit the queue is about to land against its first parent, the commit it
//                       lands on. The queue builds that commit on the entries ahead of it, so the
//                       check sees this change alone and the map as the entries ahead left it.
//                       What the event names as its base is said and not used.
// After that, whatever the ownership check answered, it runs the guard of the contract freeze on
// the same two commits and from the same checkout, `node tools/ci/frozen.mjs --base <commit> --head
// <commit>`, and puts the lines of both into its report.
//
// On a pull request GitHub runs the workflow file of the main branch. In the merge queue it runs
// the workflow file of the commit that is about to land, which holds the change. That run catches
// what changed ahead of a change in the queue. For a change that edits this check or its workflow,
// the answer that counts is the run on the pull request, read with tools/ci/genuine.mjs.
//
// The gate answers only for a pull request whose branch is in this repository, where only someone
// who may write can push. The block comes from the `Block:` line of the pull request, and it is
// held against the ticket of the `Ticket:` line: the open ticket of that block, as
// plan/tickets.json of the main branch records it, or an open contract-change ticket made in the
// name of that block that also carries the label `approved`. A label is put on by someone who may
// triage the repository, or by a workflow of this repository that asks for the right to write to
// tickets, which only someone who may write can add. So that label is the person's approval. A
// change in the name of B01 is held against the map as the change itself made it, so for B01 the
// ticket and the person's merge are the guard.
//
// The person approves a ticket as it shows, and the gate reads its text. The two can differ, and
// the text can be changed after the label. So a contract-change ticket counts only where a person
// who may write to the repository wrote it, as the forge answers for that author now. The guard is
// the account: the gate does not know who typed a text, so a ticket filed under the account of the
// person counts as the person's. A ticket of a bot does not count, because a bot can pass on a text
// of someone else, and neither does one whose author cannot be read. Anyone else's proposal is
// filed again by someone who may write. The permission is asked for only where it decides, once
// everything else about the ticket fits. The gate also refuses a ticket that names its block under
// more than one heading. That catches a mistake, and it does not make a text read as it shows. The
// text of a ticket is read with its line ends as LF, whatever the forge stored.
//
// Every request to the forge is for this repository. A redirection is not followed: a ticket that
// moved to another repository is no ticket of this one, and a pull request that moved stops the
// check. A ticket that was deleted is gone, which is an answer like a ticket that is not there.
//
// Once the pull request, its two lines and the two commits are known, the gate prints one line
// `judged: <JSON>` with what it judged, the branch that the pull request is to be merged into among
// it. It comes before anything that the text or the paths of a change could spread over several
// lines, and tools/ci/genuine.mjs reads the first such line.
//
// The text of a pull request and the names of its branches are written by whoever opened it. They
// are read here as data and never reach a shell. Nothing of the change is run.
//
// Reads GITHUB_EVENT_NAME, GITHUB_EVENT_PATH, GITHUB_REPOSITORY and GITHUB_TOKEN. Ends with 0 where
// the change keeps to the map and holds the frozen contracts, with 1 where the gate or one of the
// two checks refuses it, and with 2 where nothing refuses it and the gate or a check could not run.
import fs from "node:fs";
import path from "node:path";
import { execFileSync, spawnSync } from "node:child_process";
import { fileURLToPath } from "node:url";
import { isMain } from "./main.mjs";

// The label with which the person approves a contract-change ticket.
export const APPROVED = "approved";
// What the gate holds in place of a ticket that the forge answers with a redirection.
export const MOVED = "moved";
// What the gate holds in place of a ticket that was deleted, which the forge answers with 410.
export const GONE = "gone";
// The permissions of someone who may write to the repository, as the forge names them. The forge
// reports the role `maintain` as `write`.
export const WRITERS = ["admin", "write"];

// The one line of a kind in the text of a pull request, as `Block: B02` or `Ticket: #2`.
function lineOf(body, name, value, example) {
  const found = [...(body || "").matchAll(new RegExp(`^${name}:[ \\t]*(.*?)[ \\t]*$`, "gm"))].map((m) => m[1]);
  if (found.length !== 1) return { problem: `The pull request has ${found.length || "no"} ${found.length > 1 ? "lines" : "line"} \`${name}:\`. It needs one, as \`${example}\`.` };
  const m = found[0].match(value);
  return m ? { value: m[1] } : { problem: `The line \`${name}: ${found[0]}\` is not read. It is written as \`${example}\`.` };
}

// The block and the ticket that a pull request names: { block, ticket, problems }. There is no
// problem exactly where both were read. A ticket has a number from 1 on, written without a zero in
// front, so `#0` names none.
export function namesOf(body) {
  const block = lineOf(body, "Block", /^(B\d\d)$/, "Block: B02");
  const ticket = lineOf(body, "Ticket", /^#([1-9]\d{0,8})$/, "Ticket: #2");
  return { block: block.value ?? null, ticket: ticket.value === undefined ? null : Number(ticket.value), problems: [block.problem, ticket.problem].filter(Boolean) };
}

// The text of a ticket with every line ending as LF. The text is read only through this, so a
// ticket whose text was stored with CRLF reads as the same ticket with LF.
export const textOf = (body) => (typeof body === "string" ? body : "").replace(/\r\n?/g, "\n");

// What a contract-change ticket says under one of its headings, as the form writes it.
const under = (text, heading) => (text.match(new RegExp(`^### ${heading}[ \\t]*\\n+[ \\t]*(.*?)[ \\t]*$`, "m")) || [])[1] ?? null;
// How many headings of that name the text holds, of any level, hidden or not.
const headingsOf = (text, heading) => (text.match(new RegExp(`^[ \\t]*#+[ \\t]*${heading}\\b`, "gim")) || []).length;

const labelsOf = (ticket) => (ticket.labels || []).map((l) => (typeof l === "string" ? l : l.name));

// The kind of account that a person has, as the forge names it. A bot has another.
export const PERSON = "User";

// The login of the author of a ticket, or null where none can be read: no `user`, or a login that
// is no string or is empty.
const loginOf = (ticket) => (typeof ticket?.user?.login === "string" && ticket.user.login !== "" ? ticket.user.login : null);

// The author of a contract-change ticket whose permission the answer turns on, or null where it
// does not. The permission can decide only where everything else about the ticket fits: a
// contract-change ticket in the name of the block, open, approved, written by a person whose login
// can be read. So the author is named exactly where the ticket would stand with the permission of a
// writer. `ticket` is what the forge answered, and the rest is as for `ticketFits`.
export function authorToAsk(block, number, ticket, tickets) {
  if (!ticket || typeof ticket !== "object" || ticket.pull_request || !Object.hasOwn(tickets, block) || tickets[block].number === number) return null;
  const author = loginOf(ticket);
  if (author === null || ticket.user.type !== PERSON) return null;
  return ticketFits(block, number, ticket, tickets, WRITERS[0]).length === 0 ? author : null;
}

// Holds the ticket against the block. `tickets` is the record of the plan, block to { number }, and
// `permission` what the forge answered for the author of a contract-change ticket: `admin`, `write`,
// `read` or `none`, or null where it was not asked. The permission is looked at last, so that a
// ticket that fails on anything else is refused for that whatever the permission. Returns the
// problems, and none where the ticket stands behind a change of that block.
export function ticketFits(block, number, ticket, tickets, permission = null) {
  if (!Object.hasOwn(tickets, block)) return [`${block} is no block of the plan.`];
  if (!Number.isSafeInteger(number) || number < 1) return [`\`#${number}\` is no number of a ticket.`];
  if (ticket === null) return [`Ticket #${number} does not exist in this repository.`];
  if (ticket === GONE) return [`Ticket #${number} has been deleted, so it is gone. A change stands on an open ticket of this repository.`];
  if (ticket === MOVED) return [`Ticket #${number} has moved to another repository, so it is no ticket of this one. A change stands on a ticket of this repository.`];
  if (ticket.pull_request) return [`#${number} is a pull request. The \`Ticket:\` line names a ticket.`];
  const own = tickets[block].number === number;
  const labels = labelsOf(ticket);
  if (!own && !labels.includes("contract-change")) return [`#${number} is not the ticket of ${block}, which is #${tickets[block].number}, and it is no contract-change ticket.`];
  const text = textOf(ticket.body);
  if (!own) {
    const headings = headingsOf(text, "Made in the name of");
    if (headings > 1) return [`The contract change #${number} has ${headings} headings \`### Made in the name of\`. A contract change names its block once, as the form writes it.`];
    const named = under(text, "Made in the name of");
    if (named !== block) return [`The contract change #${number} is made in the name of ${named ?? "no block that can be read"}, and the pull request names ${block}.`];
  }
  if (ticket.state !== "open") return [`Ticket #${number} is closed. A change stands on an open ticket: for a block whose ticket is closed, a contract-change ticket.`];
  if (own) return [];
  const author = loginOf(ticket);
  const again = "Such a proposal gets in when someone who may write files it again as a ticket of their own.";
  // Whose permission would be asked for is not known, so no permission can stand for it.
  if (author === null) return [`The contract change #${number} names no author that can be read. A contract change stands behind a change only where a person who may write wrote it. ${again}`];
  // A bot can pass on a text that someone else wrote, whatever the bot itself may do.
  if (ticket.user.type !== PERSON) return [`The contract change #${number} was written by ${author}, which is not the account of a person. A contract change stands behind a change only where a person who may write wrote it, because a bot can pass on a text of someone else. ${again}`];
  if (!labels.includes(APPROVED)) {
    return [`The contract change #${number} does not carry the label \`${APPROVED}\`, so the person's approval is not recorded. The person puts that label on, or an agent puts it on for the person: on the person's words for that ticket, given in the agent's session, or on a standing rule that the person gave for tickets of its kind. An agent that puts the label on writes a comment on the ticket that quotes those words or names that rule, and gives the day on which the person said so. The check does not start by itself when a ticket changes, so it is run again after that: a new run of this job, or an edit of the text of the pull request.`];
  }
  if (!WRITERS.includes(permission)) return [`The contract change #${number} was written by ${author}, who may not write to this repository. A contract change stands behind a change only where its author may write, because the text of a ticket can read otherwise than it shows, and can be changed after the label. ${again}`];
  return [];
}

// Is the branch of the pull request in this repository? Returns the problem, or null where it is.
// Only someone who may write can push a branch here, and a fork is anybody's. The two repositories
// are the same only where the forge names both by an id, and the two ids are equal.
export function fromHere(pull) {
  const head = pull.head?.repo;
  const base = pull.base?.repo;
  const how = "Such a change gets in when someone who may write pushes its commits to a branch of this repository and opens the pull request from there.";
  if (!head) return `The branch of pull request #${pull.number} lies in a repository that is gone. The check answers only for a change whose branch is in this repository. ${how}`;
  if (!Number.isInteger(head.id) || !Number.isInteger(base?.id)) return `The forge does not name both repositories of pull request #${pull.number} by an id, so it cannot be said that its branch is in this repository. The check answers only for a change whose branch is in this repository. ${how}`;
  if (head.id !== base.id) return `Pull request #${pull.number} comes from a branch of another repository. The check answers only for a change whose branch is in this repository, where only someone who may write can push. ${how}`;
  return null;
}

// Which pull request a run is for, with the head commit that the event names. In the merge queue
// the event also names a base, which is kept to be shown and is not used.
export function runOf(event, payload) {
  if (event === "pull_request_target" || event === "pull_request") {
    const pr = payload.pull_request;
    return pr ? { number: pr.number, head: pr.head.sha, eventBase: null } : null;
  }
  if (event === "merge_group") {
    const g = payload.merge_group || {};
    const m = (g.head_ref || "").match(/^refs\/heads\/gh-readonly-queue\/.+\/pr-(\d+)-[0-9a-f]+$/);
    return m && g.head_sha ? { number: Number(m[1]), head: g.head_sha, eventBase: g.base_sha || null } : null;
  }
  return null;
}

// The line that says what a run judged. JSON keeps it on one line, whatever its values hold. `into`
// is the branch that the pull request is to be merged into.
export const judgedLine = ({ pull, block, ticket, author, into, base, head, event }) => `judged: ${JSON.stringify({ pull, block, ticket, author, into, base, head, event })}`;

// The status of the gate from the statuses of the checks that it ran: 1 where one refuses the
// change, and otherwise 2 where one could not run or ended in any other way, and 0 where all passed.
export const statusOf = (...statuses) => (statuses.includes(1) ? 1 : statuses.every((s) => s === 0) ? 0 : 2);

// How often a fetch of the commits of the change is tried in all, and the words by which git says
// that it failed on the network: the forge did not answer, the connection timed out or was reset.
// "unable to access" is not among them: git writes it before every failure of HTTP, a refused
// token or a missing repository too.
// They are held in any case, as git writes "the remote end hung up" in small letters.
export const FETCH_TRIES = 3;
export const NETWORK = ["Could not resolve host", "Failed to connect", "SSL connection timeout", "Connection timed out", "Connection reset", "Connection was reset", "early EOF", "The remote end hung up"];
export const onNetwork = (e) => NETWORK.some((words) => String(e?.stderr || e?.message || "").toLowerCase().includes(words.toLowerCase()));

// Runs a fetch, and runs it again at once where it failed on the network, at most FETCH_TRIES times
// in all. No try waits for the one before it: no code waits for real time. A fetch that fails for
// another reason, such as a ref that is not there, is not tried again. The last failure is thrown.
export function fetchTried(fetch, tries = FETCH_TRIES) {
  for (let tried = 1; ; tried++) {
    try {
      return fetch();
    } catch (e) {
      if (tried >= tries || !onNetwork(e)) throw e;
    }
  }
}

// What the gate says where the commits of the change could not be fetched: the first line of the error.
export const unfetched = (e) => `The commits of the change could not be fetched: ${String(e.stderr || e.message).trim().split(/\r?\n/)[0]}`;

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
  const queue = event === "merge_group";

  // Asks the tracker about this repository, and follows no redirection. A 404 is an answer, and so
  // are a redirection and a 410 where `moved` and `gone` say what stands for them. Anything else
  // that is no success stops the check, and so does a success that is no JSON.
  const ask = async (what, { moved, gone } = {}) => {
    const r = await fetch(`${api}/repos/${repo}/${what}`, { redirect: "manual", headers: { authorization: `Bearer ${token}`, accept: "application/vnd.github+json" } });
    if (r.status === 404) return null;
    if (r.status >= 300 && r.status < 400 && moved !== undefined) return moved;
    if (r.status === 410 && gone !== undefined) return gone;
    if (!r.ok) stop(`The tracker answered ${r.status} for ${what}.`);
    const body = await r.text();
    try {
      return JSON.parse(body);
    } catch {
      return stop(`The tracker answered ${r.status} for ${what}, with a text that is no JSON.`);
    }
  };
  const pull = await ask(`pulls/${run.number}`);
  if (!pull) stop(`Pull request #${run.number} was not found.`);
  // Every line before the line `judged:` starts with words of this script, and holds no text that a
  // pull request could spread over several lines. Git allows no line break in the name of a branch.
  say(`Pull request #${run.number}, ${queue ? "in the merge queue" : `to be merged into \`${pull.base.ref}\``}.`);
  const foreign = fromHere(pull);
  if (foreign) {
    say(foreign);
    end(1);
  }
  const names = namesOf(pull.body);

  // The commits arrive as data. The token goes to git through its environment, for these fetches only.
  const env = { ...process.env, GIT_TERMINAL_PROMPT: "0", GIT_CONFIG_COUNT: "1", GIT_CONFIG_KEY_0: `http.${server}/.extraheader`, GIT_CONFIG_VALUE_0: `AUTHORIZATION: basic ${Buffer.from(`x-access-token:${token}`).toString("base64")}` };
  const git = (...argv) => execFileSync("git", argv, { cwd: root, env, encoding: "utf8", stdio: ["ignore", "pipe", "pipe"] }).trim();
  const fetchAs = (what, ref) => fetchTried(() => git("fetch", "--quiet", "--no-tags", "--force", `${server}/${repo}.git`, `${what}:${ref}`));
  let base = null;
  try {
    if (queue) {
      // The commit that the queue is about to land, with its history. Its first parent is what it lands on.
      fetchAs(run.head, "refs/gate/head");
      base = git("rev-parse", "--verify", `${run.head}^1^{commit}`);
    } else {
      fetchAs(`refs/heads/${pull.base.ref}`, "refs/gate/base");
      fetchAs(`refs/pull/${run.number}/head`, "refs/gate/head");
      base = git("rev-parse", "--verify", "refs/gate/base^{commit}");
    }
    git("cat-file", "-e", `${run.head}^{commit}`);
  } catch (e) {
    stop(unfetched(e));
  }

  say(judgedLine({ pull: run.number, block: names.block, ticket: names.ticket, author: pull.user?.login ?? null, into: pull.base.ref, base, head: run.head, event }));
  if (queue) {
    const same = run.eventBase === base;
    say(`The commit lands on its first parent, ${base}. The event names ${run.eventBase ? `${run.eventBase} as its base, ${same ? "the same commit" : "another commit"}` : "no base"}. The check holds the commit against its first parent.`);
  }

  const problems = [...names.problems];
  const tickets = JSON.parse(fs.readFileSync(path.join(root, "plan", "tickets.json"), "utf8")).tickets;
  // Where the two lines were read without a problem, the ticket is asked for and held against the
  // block, whatever the two values are. Nothing but that answer lets a change pass.
  if (!problems.length) {
    const ticket = await ask(`issues/${names.ticket}`, { moved: MOVED, gone: GONE });
    // The permission of the author as the forge answers it now, asked for only where it decides. A
    // 404 for that author is no permission.
    const author = authorToAsk(names.block, names.ticket, ticket, tickets);
    const permission = author === null ? null : ((await ask(`collaborators/${encodeURIComponent(author)}/permission`))?.permission ?? "none");
    problems.push(...ticketFits(names.block, names.ticket, ticket, tickets, permission));
  }
  else if (names.block !== null && !Object.hasOwn(tickets, names.block)) problems.push(`${names.block} is no block of the plan.`);
  if (problems.length) {
    for (const p of problems) say(p);
    say("The check holds a change against the paths of the block it names, so it starts from these two lines. They are in the text of the pull request, as the template writes them.");
    end(1);
  }
  say(`It names block ${names.block} and ticket #${names.ticket}, and the ticket stands behind a change of that block.`);

  const check = spawnSync(process.execPath, [path.join(root, "plan", "owners.mjs"), "check", names.block, "--base", base, "--head", run.head], { cwd: root, encoding: "utf8" });
  const out = `${check.stdout || ""}${check.stderr || ""}`.trim();
  say(`\`node plan/owners.mjs check ${names.block} --base ${base.slice(0, 9)} --head ${run.head.slice(0, 9)}\`\n\n\`\`\`\n${out}\n\`\`\``);
  // The guard of the contract freeze, from this checkout as well, so that a change that edits the
  // guard is judged by the guard of the main branch.
  const guard = spawnSync(process.execPath, [path.join(root, "tools", "ci", "frozen.mjs"), "--base", base, "--head", run.head], { cwd: root, encoding: "utf8" });
  const held = `${guard.stdout || ""}${guard.stderr || ""}`.trim();
  say(`\`node tools/ci/frozen.mjs --base ${base.slice(0, 9)} --head ${run.head.slice(0, 9)}\`\n\n\`\`\`\n${held}\n\`\`\``);
  end(statusOf(check.status, guard.status));
}
