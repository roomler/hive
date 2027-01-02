// The verdict of a night, the one ticket that keeps each finding, and the change that a green
// night proposes (block B24, step 4).
//
// A session leaves what it found in `out/` of its bench, and only `out/` leaves its job
// ([`OUT`]): how the session ended and what Hive made of it (`session.json`), Hive's totals for
// the smoke (`cost.json`), whether the adapter's scrub passed (`scrub.json`) and the fixture
// that it made (`fixture/`), all of which the steps of the session and of the scrub write; what
// Hive's commands and its daemon printed beside their answers ([`SAID`]), which the step of the
// session searched for the key; and the night of the session (`night.json`) and its diff as a
// table (`diff.md`), which the step of the shapes writes from them ([`shapesStep`]).
//
// The job that reports holds no key of the API account and reads nothing of a bench: it reads
// the artifact of each session, which is that session's `out/`, and refuses one that holds
// anything else ([`readNight`]). It may write tickets, and nothing else of the repository.
//
// A night keeps at most one open ticket per kind of finding, found by its label `canary` and by a
// marker in its first line ([`MARKERS`]). The second line of the ticket of a finding names the
// release and the systems that found it ([`standingOf`]). A finding that has a ticket updates its
// title and its text, keeping the systems that found it on a night that did not run them where the
// night's release is the one that the ticket names, and adds a comment that says what changed. A
// kind that every session measured and none found closes its ticket with a comment, where the
// night ran every system that the ticket names: a weekday night on Linux alone speaks for no
// finding of Windows or macOS. A kind that a session could not measure, as the shapes of a session
// that broke, leaves its ticket as it is. No night opens a second ticket of a kind.
//
// A green night on a release that the tested file does not name proposes to raise it, unless an
// open ticket of a finding names that release: the change of the tested file is a patch in the
// artifact `raise` of the run, and the ticket `raise` names it. The canary opens no pull request: a
// change to the adapter's paths is made in the name of block B12, under a contract-change ticket
// (D4), and a pull request that a workflow opened would start no check.
//
// What Hive's check names a shape reaches a public ticket only in the one form of a shape
// (`hive.mjs`, `SHAPE_FORM`); any other is counted as a shape of another form.
//
// The job `provider` leaves its comparison with the provider's report in its own artifact
// (`smoke.mjs`). Where its newest day does not agree, or the job failed, the ticket `provider`
// holds it; where that day agrees, the ticket closes; a comparison that skipped or compared no
// day, or a job that left none, leaves the ticket as it is ([`providerTicketOf`]).
//
// The launched steps (`launched.mjs`) have a job, an artifact and two tickets of their own, which a command
// of its own keeps ([`launchedStep`]): `launched` for what the steps found, and `unread` for a job that left
// nothing to read. The report of the night reads nothing of them, and their tickets are none of the findings
// that hold up a raise.

import { execFileSync } from "node:child_process";
import fs from "node:fs";
import path from "node:path";
import { FORGE_LIMIT_MS } from "../ci/scope.mjs";
import { TESTED_FILE, raised, testedOf } from "./release.mjs";
import { NO_LINE_SHAPE, OTHER_FORM, SHAPE_FORM } from "./hive.mjs";
import { STEPS, isFinding, linesOf } from "./launched.mjs";
import { HEADERS_HELPER, STATUS_LINE } from "./record.mjs";
import { compareNight, render } from "./shape.mjs";
import { KINDS, STILL, refusalWords } from "./session.mjs";
import { COMPARISON, NIGHTS } from "./smoke.mjs";

/** The label of every ticket of the canary. */
export const LABEL = "canary";

/**
 * The verdicts of a session, from the best to the worst:
 * - `green`: the shapes are those of the base, Hive read every line, and the cost is filed;
 * - `shapes`: the shapes differ from the base, or the adapter's scrub made no fixture of them;
 * - `hive`: Hive's check of the transcript failed, or a command of Hive's at a hook or at the status
 *   line ended with another code than 0, or answered a hook with no JSON; or the recorder let a
 *   command of Hive's go, which a session names whatever else made it red ([`foundIn`]);
 * - `smoke`: the cost is not filed under the project `hive`, or it is not priced, or Hive counted no
 *   request of the session, or gave no figure;
 * - `cap`: the guard ended the session at its cap;
 * - `refused`: the provider refused a request of the session, or it failed otherwise, and the session
 *   ended there;
 * - `broken`: the session did not run its script: a bound, a still screen, or a harness that did
 *   not start; or it left no night;
 * - `re-run`: an attempt of the run after its first, which starts no session, since the cap of one
 *   dollar is the night's. It measures
 *   nothing, so it keeps no ticket, and it is no green night either.
 * @typedef {"green" | "shapes" | "hive" | "smoke" | "cap" | "refused" | "broken" | "re-run"} Verdict
 */

/** The kinds of finding of a session, from the worst to the least. */
export const FINDINGS = /** @type {const} */ (["broken", "refused", "cap", "smoke", "hive", "shapes"]);

/** The marker of the ticket of each kind of finding, the first line of its text. */
export const MARKERS = {
  shapes: "<!-- canary: shapes -->",
  hive: "<!-- canary: hive -->",
  smoke: "<!-- canary: smoke -->",
  cap: "<!-- canary: cap -->",
  refused: "<!-- canary: refused -->",
  broken: "<!-- canary: broken -->",
  raise: "<!-- canary: raise -->",
  provider: "<!-- canary: provider -->",
  launched: "<!-- canary: launched -->",
  unread: "<!-- canary: unread -->",
};

/** The file of `out/` in which the launched steps say what they found (`launched.mjs`), and the artifact of a system that holds it. */
export const LAUNCHED_FILE = "launched.json";
export const launchedArtifactOf = (/** @type {string} */ system) => `launched-${system}`;

/**
 * The files into which Hive's processes on the bench print, so that nothing that they print
 * reaches the log of the job: `commands`, what Hive's commands print but the census of its check,
 * which the canary reads; `daemon`, all that Hive's daemon prints. They lie at the root of the
 * bench, outside `out/`, and reach `out/` under the same names only as the step of the session
 * copies them there after a clean search ([`OUT`]); the log of the job holds a count of their
 * lines alone (`main.mjs`). The report reads neither.
 */
export const SAID = { commands: "hive-commands.txt", daemon: "hive-daemon.txt" };

/**
 * What `out/` of a bench may hold, and so all that leaves a session: how it ended, the night, the
 * diff as a table, Hive's totals for the smoke, whether the scrub passed, the fixture of the
 * night, and what Hive's processes printed ([`SAID`]).
 *
 * There is one way in. Nothing that a process of the bench wrote, Hive, its daemon or the harness,
 * enters `out/` but through a search for the key that read it and found none, in the step of the
 * session, which alone holds the key: that step writes `session.json`, `cost.json` and the files of
 * [`SAID`] only as the bytes that such a search read (`keptOut` and `searchedSaid` of `main.mjs`),
 * and moves the recording that such a search found clean to the folder `searched`. A search reads a
 * file only once its writer has been seen to end: the daemon's file, where the daemon did not end
 * even when ended by force, and the recording, where the pseudo-terminal of the harness ended only
 * so, by a signal that the canary did not send, with a code of `hive-pty` that says that what it
 * started may still run, or not at all, are read by none, nothing of them enters `out/` or
 * `searched`, and the step fails. The steps after it hold no key, and write into
 * `out/` only the canary's own words and what they make of those: `scrub.json`, the `fixture` that
 * the adapter's test makes of the searched recording alone, and `night.json` and `diff.md` of the
 * fixture and of `session.json`. A re-run of a night writes a `session.json` of the canary's own
 * words alone. A step that is cut leaves in `out/` nothing that no search read.
 */
export const OUT = ["session.json", "night.json", "diff.md", "cost.json", "scrub.json", "fixture", SAID.commands, SAID.daemon];

/** The artifact of the session of a system, as `canary.yml` names it. */
export const artifactOf = (/** @type {string} */ system) => `canary-${system}`;

/** The artifact of the comparison with the provider, which the job `provider` keeps (step 6). */
export const PROVIDER_ARTIFACT = "canary-provider";

/** The patch of a raise, in the folder of the night that `canary.yml` keeps as the artifact `raise`. */
export const RAISE = { folder: "raise", file: "tested.patch", artifact: "raise" };

/**
 * How Hive's commands under the recorder ended (`record.mjs`, `callsOf`).
 * @typedef {{ ran: number, failed: { at: string, code: number | null, parsed: boolean, count: number, loose?: true }[] }} Calls
 */

/**
 * What the step of the session leaves in `out/session.json`, as far as the step of the shapes reads
 * it: how the session ended, the cost by the status line in micro-dollars, how Hive's commands
 * under the recorder ended, and, where Hive's daemon answered, Hive's check of the transcript and
 * the cost that Hive filed, null where Hive gave none.
 * @typedef {{ ending: import("./session.mjs").Ending, statusLine: number | null,
 *   check?: { passed: boolean, unknown: { shape: string, count: number }[] } | null,
 *   cost?: { money: number, unpriced: boolean, elsewhere: number, requests?: number } | null, calls?: Calls | null }} Session
 */

/**
 * What a session left in `out/` of its bench: the release, the system, how it ended, the diff
 * (null where the scrub made no fixture, with why where the scrub said), the check of Hive, the
 * cost by the status line and by Hive in micro-dollars, each null where it gave none, the release
 * whose fixtures stand for it, and the release of the base of each surface.
 * @typedef {{ release: string, system: string, standing: import("./release.mjs").Standing,
 *   ending: import("./session.mjs").Ending, changes: import("./shape.mjs").Change[] | null,
 *   scrub?: string | null,
 *   check: { passed: boolean, unknown: { shape: string, count: number }[] },
 *   cost: { statusLine: number | null, hive: number | null, unpriced: boolean, elsewhere: number, requests?: number | null },
 *   like: string | null, bases?: Record<string, string | null>, calls?: Calls | null }} Night
 */

/**
 * Whether the recorder let a command of Hive's go in a session: one that did not end even when
 * ended by force, and may still run.
 * @param {Night} night
 * @returns {boolean}
 */
const looseIn = (night) => night.calls?.failed.some((one) => one.loose === true) === true;

/**
 * What one session found: each kind of finding that it measured, true where it found it. A
 * session that did not run its script and did not reach its cap measured how it ended and nothing else, not
 * what the script costs either, and one of which a request failed not even whether it would have run its
 * script. But a command of Hive's that the recorder let go is a finding of `hive` whatever else made the
 * night red.
 * @param {Night} night
 * @returns {Map<(typeof FINDINGS)[number], boolean>}
 */
export function foundIn(night) {
  /** @type {Map<(typeof FINDINGS)[number], boolean>} */
  const found = new Map();
  if (night.ending.ended === "re-run") return found;
  const ran = night.ending.ended === "script" || night.ending.ended === "cap";
  if (night.ending.ended === "refused") found.set("refused", true);
  else found.set("broken", !ran);
  if (ran) {
    found.set("refused", false);
    found.set("cap", night.ending.ended === "cap");
  }
  if (night.ending.ended === "script") {
    found.set("smoke", night.cost.hive === null || night.cost.hive === 0 || night.cost.requests === 0 || night.cost.unpriced || night.cost.elsewhere > 0);
    found.set("hive", !night.check.passed || night.calls === undefined || night.calls === null || night.calls.failed.length > 0);
    found.set("shapes", night.changes === null || night.changes.length > 0);
  } else if (looseIn(night)) {
    found.set("hive", true);
  }
  return found;
}

/**
 * The verdict of one session: the worst that it found.
 * @param {Night} night
 * @returns {Verdict}
 */
export function verdict(night) {
  if (night.ending.ended === "re-run") return "re-run";
  const found = foundIn(night);
  return FINDINGS.find((kind) => found.get(kind) === true) ?? "green";
}

/**
 * The forge, as the report needs it, so that a test gives a stand-in: the open tickets with a
 * label, and the writes.
 * @typedef {{ open: (label: string) => Promise<{ number: number, title: string, body: string }[]>,
 *   create: (title: string, body: string, label: string) => Promise<number>,
 *   edit: (ticket: number, title: string, body: string) => Promise<void>,
 *   comment: (ticket: number, body: string) => Promise<void>,
 *   close: (ticket: number, body: string) => Promise<void> }} Forge
 */

/** The systems on which the canary runs a session, as a line of a ticket names them. */
const SYSTEM = /^[a-z]+$/;

/**
 * The second line of the ticket of a finding: the release on which it was found and the systems
 * that found it.
 * @param {string} release
 * @param {string[]} systems
 */
export const standingLine = (release, systems) => `<!-- canary: on ${release} by ${[...new Set(systems)].sort().join(", ")} -->`;

/**
 * The release and the systems that the second line of a ticket names ([`standingLine`]), or null
 * where its second line is none.
 * @param {string} body
 * @returns {{ release: string, systems: string[] } | null}
 */
export function standingOf(body) {
  const second = body.split(/\r?\n/, 2)[1]?.trim() ?? "";
  const named = /^<!-- canary: on (\d+\.\d+\.\d+) by ([a-z]+(?:, [a-z]+)*) -->$/.exec(second);
  return named ? { release: named[1], systems: named[2].split(", ") } : null;
}

/** A text of a ticket without the line that names its night and its run, which every night changes. */
const rowsOf = (/** @type {string} */ body) => body.replace(/\r\n/g, "\n").split("\n").filter((line) => !line.startsWith("The night of ")).join("\n");

/**
 * What the night does to the tickets: for each kind with a finding, update its ticket or open
 * one; for each kind that the night found clean (null), close its ticket where the night ran every
 * system that the ticket names. A kind that `findings` does not hold is left as it is. An update
 * edits the title and the text, keeps on the second line the systems that found the finding on a
 * night that did not run them, and says in its comment whether the release, the rows or nothing
 * changed. The ticket `raise` is held back, neither opened nor updated, while an open ticket of a
 * finding names the release of the night. Returns what it did, a line each.
 * @param {Forge} forge
 * @param {Map<keyof typeof MARKERS, { title: string, body: string } | null>} findings
 * @param {string} night the date of the night, as the run names it
 * @param {{ release: string, systems: string[] }} [ran] the release and the systems of the night's
 *   sessions; a night that names none speaks for every system
 * @returns {Promise<string[]>}
 */
export async function keepTickets(forge, findings, night, ran = { release: "", systems: [] }) {
  /** @type {Map<string, { number: number, title: string, body: string }>} */
  const tickets = new Map();
  const open = [...(await forge.open(LABEL))].sort((a, b) => a.number - b.number);
  for (const ticket of open) {
    const first = ticket.body.split(/\r?\n/, 1)[0].trim();
    const kind = Object.entries(MARKERS).find(([, marker]) => marker === first)?.[0];
    if (kind !== undefined && !tickets.has(kind)) tickets.set(kind, ticket);
  }
  const speaksFor = (/** @type {string[]} */ systems) => ran.systems.length === 0 || systems.every((system) => ran.systems.includes(system));
  /** @type {string[]} */
  const done = [];
  for (const [kind, finding] of findings) {
    const ticket = tickets.get(kind);
    if (finding !== null && !finding.body.startsWith(`${MARKERS[kind]}\n`)) throw new Error(`the text of a ticket of ${kind} starts with its marker`);
    if (kind === "raise" && finding !== null) {
      // A ticket that the night leaves open: one that it found again, could not measure, or does
      // not close because it names a system that the night did not run.
      const stays = (/** @type {{ body: string }} */ other) => !(findings.get(/** @type {any} */ (kindOf(other))) === null && speaksFor(standingOf(other.body)?.systems ?? []));
      const holding = FINDINGS.map((other) => tickets.get(other)).filter((other) => other !== undefined && stays(other) && standingOf(other.body)?.release === ran.release);
      if (holding.length > 0) {
        done.push(`raise: held back, since ${holding.map((other) => `#${other.number}`).join(" and ")} names ${ran.release}`);
        continue;
      }
    }
    if (finding !== null && ticket === undefined) {
      done.push(`${kind}: opened #${await forge.create(finding.title, finding.body, LABEL)}`);
    } else if (finding !== null && ticket !== undefined) {
      const was = standingOf(ticket.body);
      const now = standingOf(finding.body);
      let body = finding.body;
      if (was && now) {
        // A system that found it on another release says nothing of this one.
        const kept = was.release === now.release ? was.systems.filter((system) => !ran.systems.includes(system)) : [];
        const lines = body.split("\n");
        lines[1] = standingLine(now.release, [...now.systems, ...kept]);
        body = lines.join("\n");
      }
      await forge.edit(ticket.number, finding.title, body);
      // The release is the one of the standing line where both texts hold one, and the title's
      // otherwise; the title of the smoke changes on the same release with what Hive gave.
      const another = was && now ? was.release !== now.release : finding.title !== ticket.title;
      const said = another
        ? `The night of ${night} found it on another release, so the title and the text above are that night's.`
        : finding.title !== ticket.title
          ? `The night of ${night} found it again, with another title and other rows. The title and the text above are that night's.`
          : rowsOf(body) !== rowsOf(ticket.body)
            ? `The night of ${night} found it again, with other rows. The text above is that night's.`
            : `The night of ${night} found it again, as it was.`;
      await forge.comment(ticket.number, said);
      done.push(`${kind}: updated #${ticket.number}`);
    } else if (finding === null && ticket !== undefined) {
      const named = standingOf(ticket.body)?.systems ?? [];
      if (!speaksFor(named)) {
        done.push(`${kind}: left #${ticket.number}, which names ${listed(named.filter((system) => !ran.systems.includes(system)))}, not run tonight`);
        continue;
      }
      await forge.close(ticket.number, `The night of ${night} found no finding of this kind, and closes the ticket.`);
      done.push(`${kind}: closed #${ticket.number}`);
    }
  }
  return done;
}

/** The kind of finding of an open ticket of the canary, by the marker of its first line. */
const kindOf = (/** @type {{ body: string }} */ ticket) => Object.entries(MARKERS).find(([, marker]) => marker === ticket.body.split(/\r?\n/, 1)[0].trim())?.[0];

/**
 * What runs `gh` for the forge: the program with its words and a text on its standard input,
 * bounded by the timeout of every call of the scripts of CI, and ended at that bound by SIGKILL,
 * which no program can ignore, as every command that the canary starts is (`runOnce` of
 * `main.mjs`): a `gh` that ignores SIGTERM does not outlive its bound. A test gives a stand-in of
 * `gh`, the words before those of `gh`, and a bound of its own.
 * @param {{ program?: string, before?: string[], limit?: number }} [given]
 * @returns {(args: string[], input?: string) => string}
 */
export const ghRunner =
  ({ program = "gh", before = [], limit = FORGE_LIMIT_MS } = {}) =>
  (args, input) =>
    execFileSync(program, [...before, ...args], { encoding: "utf8", input, stdio: ["pipe", "pipe", "pipe"], timeout: limit, killSignal: "SIGKILL", maxBuffer: 1 << 26 });

/**
 * The forge through `gh` ([`ghRunner`]). A text goes to `gh` on its standard input, never on its
 * command line.
 * @param {string} repository `<owner>/<name>`, from `GITHUB_REPOSITORY`
 * @param {(args: string[], input?: string) => string} [gh] what runs `gh`, which a test replaces
 * @returns {Forge}
 */
export function ghForge(repository, gh = ghRunner()) {
  if (!/^[\w.-]+\/[\w.-]+$/.test(repository)) throw new Error(`no repository of the form <owner>/<name>: ${JSON.stringify(repository)}`);
  const at = ["--repo", repository];
  let labelled = false;
  return {
    async open(label) {
      const listed = JSON.parse(gh(["issue", "list", ...at, "--label", label, "--state", "open", "--json", "number,title,body", "--limit", "100"]));
      return listed.map((/** @type {any} */ t) => ({ number: Number(t.number), title: String(t.title ?? ""), body: String(t.body ?? "") }));
    },
    async create(title, body, label) {
      if (!labelled) gh(["label", "create", label, ...at, "--description", "A finding of the harness canary (block B24)", "--color", "c5def5", "--force"]);
      labelled = true;
      const made = gh(["issue", "create", ...at, "--title", title, "--label", label, "--body-file", "-"], body).trim();
      const number = Number(/\/issues\/(\d+)\s*$/.exec(made)?.[1]);
      if (!Number.isInteger(number)) throw new Error("gh issue create named no ticket");
      return number;
    },
    async edit(ticket, title, body) {
      gh(["issue", "edit", String(ticket), ...at, "--title", title, "--body-file", "-"], body);
    },
    async comment(ticket, body) {
      gh(["issue", "comment", String(ticket), ...at, "--body-file", "-"], body);
    },
    async close(ticket, body) {
      gh(["issue", "comment", String(ticket), ...at, "--body-file", "-"], body);
      gh(["issue", "close", String(ticket), ...at]);
    },
  };
}

/**
 * The patch that raises the tested file by the line of a green release, as `git apply` takes it
 * from the root of the checkout.
 * @param {string} before the tested file on the main branch
 * @param {string} version
 * @param {string} like
 * @returns {string}
 */
export function raisePatch(before, version, like) {
  const after = raised(before, version, like);
  const linesOf = (/** @type {string} */ text) => text.match(/[^\n]*\n|[^\n]+$/g) ?? [];
  const [old, now] = [linesOf(before), linesOf(after)];
  let same = 0;
  while (same < old.length && same < now.length && old[same] === now[same]) same += 1;
  const context = old.slice(Math.max(0, same - 3), same);
  const removed = old.slice(same);
  const added = now.slice(same);
  const row = (/** @type {string} */ sign, /** @type {string} */ line) => (line.endsWith("\n") ? `${sign}${line}` : `${sign}${line}\n\\ No newline at end of file\n`);
  const start = (/** @type {number} */ count) => (count === 0 ? same - context.length : same - context.length + 1);
  const oldCount = context.length + removed.length;
  const newCount = context.length + added.length;
  return [
    `diff --git a/${TESTED_FILE} b/${TESTED_FILE}\n`,
    `--- a/${TESTED_FILE}\n`,
    `+++ b/${TESTED_FILE}\n`,
    `@@ -${start(oldCount)},${oldCount} +${start(newCount)},${newCount} @@\n`,
    ...context.map((line) => row(" ", line)),
    ...removed.map((line) => row("-", line)),
    ...added.map((line) => row("+", line)),
  ].join("");
}

/**
 * The night of a run as the report job took it: the artifact of each session, read from `out/`
 * alone. A system without an artifact, or whose artifact holds no night, is null. An artifact
 * that holds a file of another name than those of [`OUT`] is refused, and so is an artifact of the
 * comparison that holds more than it, and a folder of the night that is no artifact of the canary.
 * @param {string} folder the folder into which the artifacts were taken, one folder each
 * @param {string[]} systems the systems of the night's sessions
 * @returns {Map<string, Night | null>}
 */
export function readNight(folder, systems) {
  const artifacts = new Set([...systems.map(artifactOf), PROVIDER_ARTIFACT, RAISE.folder]);
  for (const entry of fs.existsSync(folder) ? fs.readdirSync(folder) : []) {
    if (!artifacts.has(entry)) throw new Error(`the folder of the night holds ${JSON.stringify(entry)}, which is no artifact of a session of the night`);
  }
  const comparison = path.join(folder, PROVIDER_ARTIFACT);
  for (const entry of fs.existsSync(comparison) ? fs.readdirSync(comparison) : []) {
    if (entry !== COMPARISON) throw new Error(`the artifact ${PROVIDER_ARTIFACT} holds ${JSON.stringify(entry)}, and the job provider keeps ${COMPARISON} alone`);
  }
  /** @type {Map<string, Night | null>} */
  const nights = new Map();
  for (const system of systems) {
    const out = path.join(folder, artifactOf(system));
    if (!fs.existsSync(out)) {
      nights.set(system, null);
      continue;
    }
    for (const entry of fs.readdirSync(out)) {
      if (!OUT.includes(entry)) throw new Error(`the artifact ${artifactOf(system)} holds ${JSON.stringify(entry)}: the report reads only out/ of a session, which holds ${OUT.join(", ")}`);
    }
    const file = path.join(out, "night.json");
    if (!fs.existsSync(file)) {
      nights.set(system, null);
      continue;
    }
    const night = /** @type {Night} */ (JSON.parse(fs.readFileSync(file, "utf8")));
    if (night.system !== system) throw new Error(`the artifact ${artifactOf(system)} holds the night of ${JSON.stringify(night.system)}`);
    nights.set(system, night);
  }
  return nights;
}

/**
 * The comparison that the job `provider` kept, or null where it kept none.
 * @param {string} folder the folder into which the artifacts were taken
 * @returns {import("./smoke.mjs").Smoke | null}
 */
export function comparisonOf(folder) {
  const file = path.join(folder, PROVIDER_ARTIFACT, COMPARISON);
  return fs.existsSync(file) ? JSON.parse(fs.readFileSync(file, "utf8")) : null;
}

/**
 * What a run is, as a ticket names it.
 * @typedef {{ release: string, standing: import("./release.mjs").Standing, night: string,
 *   link: string, tested: string | null }} Run
 */

/** A list of words as a person reads it: `a`, `a and b`, `a, b and c`. */
const listed = (/** @type {string[]} */ words) => (words.length < 2 ? words.join("") : `${words.slice(0, -1).join(", ")} and ${words.at(-1)}`);

/**
 * What the screen of a session that broke showed, as its section says it, and nothing where nobody looked at
 * it: a session looks at its screen where it ends at a bound, at a still screen or with the harness. The kind, whether the canary
 * knows it, and its words in a block of code, without a character that would end the block.
 * @param {import("./session.mjs").Ending} ending
 * @returns {string}
 */
const screenOf = ({ ended, screen: seen }) => {
  if (!seen) return ["bound", "still", "harness"].includes(ended) ? " The screen showed nothing." : "";
  const known = seen.kind === "field" ? "the harness had asked its questions, and waited or answered there" : seen.name === null ? "`SCREENS` of `session.mjs` does not know it" : `it is the known screen \`${seen.name}\`, which did not take the answer, did not show it, or showed a row that the canary does not know`;
  const words = seen.words.map((row) => row.replace(/`/g, "'")).join("\n");
  return ` The screen showed ${KINDS[seen.kind]}; ${known}. Of its words, only those stand here that the program of the harness itself holds, with \`...\` for every other${words === "" ? ", and there is none.\n" : `:\n\n\`\`\`text\n${words}\n\`\`\``}`;
};

/** What one session found of a kind, as a section of the ticket of that kind. */
const sectionOf = (/** @type {(typeof FINDINGS)[number]} */ kind, /** @type {string} */ system, /** @type {Night | null} */ night) => {
  const head = `### ${system}\n\n`;
  if (night === null) return `${head}The session left no night: its job ended before the step of the shapes wrote one. The log of the job says where.\n`;
  const awaited = night.ending.awaited ? `, waiting for the point \`${night.ending.awaited}\` of the hooks` : "";
  const ending = `The session ended by \`${night.ending.ended}\`${night.ending.step === null ? "" : ` at the step \`${night.ending.step}\``}${awaited}${night.ending.code === null ? "" : `, with the code ${night.ending.code}`}.`;
  switch (kind) {
    case "broken": {
      const still = night.ending.ended === "still" ? ` The screen showed something and did not change while the step waited, which is ${STILL}. Where the harness asked nothing, the hook of that point did not run or did not record, so the hooks are where to look; where it asked, \`SCREENS\` of \`session.mjs\` does not know the question.` : "";
      return `${head}${ending}${still}${screenOf(night.ending)}\n`;
    }
    case "refused": {
      const said = refusalWords(night.ending.refusal);
      return `${head}${said[0].toUpperCase()}${said.slice(1)} The session ended there, at the step \`${night.ending.step}\`, so the rest of its script was not run, and the night says nothing of the harness or of Hive.\n`;
    }
    case "cap":
      return `${head}${ending} The cost by the status line was ${night.cost.statusLine ?? "not read"} micro-dollars, and ${night.cost.hive === null ? "Hive gave no figure" : `by Hive ${night.cost.hive}`}.${night.cost.requests === 0 ? " Hive counted no request of the session." : ""}\n`;
    case "smoke":
      if (night.cost.hive === null) return `${head}Hive gave no figure: the step of the session read no cost of Hive's.\n`;
      return `${head}Hive filed ${night.cost.hive} micro-dollars under the project \`hive\` and ${night.cost.elsewhere} under other projects, and ${night.cost.unpriced ? "a cost it could not price" : "no cost it could not price"}.${night.cost.requests === 0 ? " It counted no request of the session, so what it filed is the harness's own figure." : ""}\n`;
    case "hive": {
      // A session that did not run its script is a finding of hive for a command let go alone.
      const cut = night.ending.ended === "script" ? "" : `${ending} The session did not run its script, and the recorder let a command of Hive's go, which may have run on after it.\n\n`;
      const check = night.check.passed ? "Hive's check of the transcript passed." : `Hive's check of the transcript did not pass, or did not run. The shapes it does not know, with their counts:\n\n${shapeRows(night.check.unknown)}`;
      const calls = night.calls ?? null;
      const failed =
        calls === null
          ? "How Hive's commands at the hooks and at the status line ended was not recorded."
          : calls.failed.length === 0
            ? `Each of the ${calls.ran} calls of Hive's commands at the hooks and at the status line ended with 0 and answered JSON or nothing.`
            : `Of the ${calls.ran} calls of Hive's commands that the recorder noted, each at a hook or at the status line, and of its helper of the headers only where it was let go, these failed:\n\n${calls.failed.map((one) => `- ${callName(one.at)}: ${one.loose ? "did not end even when the recorder ended it by force, and was let go" : `${one.code === null ? "did not start, or was ended" : `ended with ${one.code}`}${one.parsed ? "" : ", and answered with no JSON"}`}: ${one.count}`).join("\n")}`;
      return `${head}${cut}${check}\n\n${failed}\n`;
    }
    case "shapes": {
      const bases = Object.entries(night.bases ?? {}).map(([surface, version]) => `${surface} ${version ?? "none"}`);
      if (night.changes === null) return `${head}The adapter's scrub made no fixture of the recording, so its shapes are not known${night.scrub ? `: ${night.scrub}` : ""}. The log of the job says which rule of the scrubber refused it.\n`;
      return `${head}The base: ${bases.length ? listed(bases) : `the fixtures of ${night.like ?? "no tested release"}`}.\n\n${render(night.changes)}\n\nThe fixture of the night is in the artifact \`${artifactOf(system)}\` of the run, for a person to read before it enters a change.\n`;
    }
  }
};

/**
 * The shapes that Hive's check does not know, as rows of a ticket: a shape of the one form (`SHAPE_FORM`) in a
 * span of code, and any other counted together as a shape of another form, with the canary's own
 * label of a line that is no line written plainly. No other text of the check reaches a ticket.
 * @param {{ shape: string, count: number }[]} unknown
 * @returns {string}
 */
export function shapeRows(unknown) {
  /** @type {Map<string, number>} */
  const rows = new Map();
  for (const { shape, count } of unknown) {
    const label = SHAPE_FORM.test(shape) ? `\`${shape}\`` : shape === NO_LINE_SHAPE ? NO_LINE_SHAPE : OTHER_FORM;
    rows.set(label, (rows.get(label) ?? 0) + (Number.isInteger(count) && count > 0 ? count : 0));
  }
  return [...rows].map(([label, count]) => `- ${label}: ${count}`).join("\n") || "- none named";
}

/** Where a call of Hive's command was made, as a ticket names it: a point of the hooks, the status line, or the helper of the headers. */
const callName = (/** @type {string} */ at) => (/^[A-Za-z]{1,64}$/.test(at) ? `\`${at}\`` : at === STATUS_LINE ? STATUS_LINE : at === HEADERS_HELPER ? "the helper of the headers of telemetry" : "a call of another name");

/**
 * The title of the ticket of each kind, for a release and the nights that found it. The title of
 * the smoke says that Hive gave no figure where a night found that, and claims a thing of the
 * project `hive` only where Hive gave a figure.
 */
const TITLES = {
  shapes: (/** @type {string} */ v) => `The canary: the shapes of Claude Code ${v} differ from the tested fixtures`,
  hive: (/** @type {string} */ v) => `The canary: Hive did not read a session of Claude Code ${v}`,
  smoke: (/** @type {string} */ v, /** @type {Night[]} */ found = []) => {
    const none = found.some((night) => night.cost.hive === null);
    const filed = found.some((night) => night.cost.hive !== null);
    if (none && filed) return `The canary: Hive gave no figure for the cost of a session of Claude Code ${v}, or did not file it whole and priced under the project hive`;
    if (none) return `The canary: Hive gave no figure for the cost of a session of Claude Code ${v}`;
    return `The canary: Hive did not file the cost of a session of Claude Code ${v} whole and priced under the project hive`;
  },
  cap: (/** @type {string} */ v) => `The canary: a session of Claude Code ${v} reached its cap`,
  refused: (/** @type {string} */ v) => `The canary: a request of a session of Claude Code ${v} was refused or failed`,
  broken: (/** @type {string} */ v) => `The canary: a session of Claude Code ${v} did not run its script`,
  raise: (/** @type {string} */ v) => `The canary: Claude Code ${v} is green, and the tested file may name it`,
  provider: () => "The canary: Hive's totals of its sessions differ from the provider's report",
  launched: (/** @type {string} */ v) => `The canary: a session of Claude Code ${v} that Hive launched did not go as it has to`,
  unread: (/** @type {string} */ v) => `The canary: the launched steps on Claude Code ${v} left nothing to read`,
};

/** A table of the days of a comparison that do not agree, total by total. */
const disagreements = (/** @type {import("./smoke.mjs").Comparison[]} */ days) =>
  [
    "| Day | Total | Hive | The provider |",
    "|---|---|---|---|",
    ...days.flatMap((day) => day.rows.filter((row) => !row.agrees).map((row) => `| ${day.day} | ${row.total} | ${row.hive} | ${row.provider} |`)),
  ].join("\n");

/**
 * The ticket `provider` of a night: where the newest day compared does not agree, or the job
 * failed, its ticket; where that day agrees, null; where the job skipped, compared no day or left
 * no comparison, nothing, and the ticket stays as it is.
 * @param {import("./smoke.mjs").Smoke | null} smoke
 * @param {Run} run
 * @returns {{ title: string, body: string } | null | undefined}
 */
export function providerTicketOf(smoke, run) {
  if (smoke === null || smoke.skipped !== null) return undefined;
  const intro = `${MARKERS.provider}\nThe night of ${run.night} compared Hive's totals of the canary's sessions with the provider's report for the canary's key: [the run](${run.link}).\n\n`;
  if (smoke.failed) return { title: TITLES.provider(), body: `${intro}The job \`provider\` failed before it compared a day. The log of the job says why.\n` };
  const newest = smoke.days.at(-1);
  if (newest === undefined) return undefined;
  if (newest.agrees) return null;
  const uncovered = smoke.uncovered.length ? `The provider's report does not cover ${listed(smoke.uncovered)} yet, and a later night compares them.` : "The provider's report covers every day on which a session ran.";
  const crossed = smoke.crossed?.length ? ` A session ran over midnight in UTC on ${listed(smoke.crossed)}, which are left out.` : "";
  const idle = smoke.idle?.length ? ` Neither side saw a request on ${listed(smoke.idle)}, which are no nights of the row.` : "";
  const body = `${intro}The newest day compared, ${newest.day}, does not agree within two in a hundred. The totals of the days of the window that do not agree, money in micro-dollars and tokens by their class:\n\n${disagreements(smoke.days.filter((day) => !day.agrees))}\n\n${uncovered}${crossed}${idle} Nights in a row that agree: ${smoke.streak} of ${NIGHTS}. The artifact \`${PROVIDER_ARTIFACT}\` of the run holds the comparison.\n`;
  return { title: TITLES.provider(), body };
}

/**
 * The tickets of a night: for each kind of finding, its ticket where a session found it, null
 * where every session measured it and none found it, and nothing where a session could not
 * measure it. A system that left no night is broken. A night on which every session is green on
 * a release that the tested file does not name has a ticket `raise`; one on a release that it
 * names closes it.
 * @param {Map<string, Night | null>} sessions
 * @param {Run} run
 * @returns {Map<keyof typeof MARKERS, { title: string, body: string } | null>}
 */
export function ticketsOf(sessions, run) {
  /** @type {Map<keyof typeof MARKERS, { title: string, body: string } | null>} */
  const tickets = new Map();
  const systems = [...sessions.keys()];
  const intro = `The night of ${run.night} ran Claude Code ${run.release} on ${listed(systems)}: [the run](${run.link}).`;
  for (const kind of FINDINGS) {
    const found = [...sessions].filter(([, night]) => (night === null ? kind === "broken" : foundIn(night).get(kind) === true));
    const measured = [...sessions].every(([, night]) => night !== null && foundIn(night).has(kind));
    if (found.length > 0) {
      const sections = found.map(([system, night]) => sectionOf(kind, system, night)).join("\n");
      const observe = kind === "shapes" ? "\nThe adapter observes this release and never steers it.\n" : "";
      const by = found.map(([system]) => system).filter((system) => SYSTEM.test(system));
      const nights = found.map(([, night]) => night).filter((night) => night !== null);
      tickets.set(kind, { title: TITLES[kind](run.release, nights), body: `${MARKERS[kind]}\n${standingLine(run.release, by)}\n${intro}\n\n${sections}${observe}` });
    } else if (measured && sessions.size > 0) {
      tickets.set(kind, null);
    }
  }
  const green = sessions.size > 0 && [...sessions.values()].every((night) => night !== null && verdict(night) === "green");
  if (green && run.standing === "new") {
    const like = [...sessions.values()][0]?.like ?? null;
    const line = `${run.release} canary ${like}`;
    const how =
      run.tested === null || like === null
        ? `The tested file or the release whose fixtures stand for it could not be read, so the run holds no patch. The log of the job says why.`
        : `The artifact \`${RAISE.artifact}\` of the run holds \`${RAISE.file}\`, which adds the line \`${line}\` to \`${TESTED_FILE}\`, as \`git apply\` takes it. It lands as a change of block B12's file under a contract-change ticket (D4).`;
    tickets.set("raise", { title: TITLES.raise(run.release), body: `${MARKERS.raise}\n${intro}\n\nEvery session was green against the fixtures of ${like ?? "no tested release"}. ${how}\n` });
  } else if (green) {
    tickets.set("raise", null);
  }
  return tickets;
}

/**
 * `report <folder>`: the night of the run from the artifacts in the folder, the patch of a
 * raise in its folder `raise`, and the tickets kept on the forge. The run's release, where it
 * stands and the matrix of its sessions come from the job `plan` (`RELEASE`, `STANDING`,
 * `MATRIX`), and the link of the run from the variables that the forge sets.
 * @param {string} folder
 * @param {Record<string, string | undefined>} env
 * @param {{ root: string, night: string, forge?: Forge, print?: (line: string) => void }} io the
 *   checkout, the date of the night, and in a test, a stand-in forge
 * @returns {Promise<number>}
 */
export async function reportStep(folder, env, io) {
  const print = io.print ?? ((/** @type {string} */ line) => process.stdout.write(`${line}\n`));
  const matrix = JSON.parse(env.MATRIX || "[]");
  const systems = matrix.map((/** @type {{ system: string }} */ one) => one.system);
  if (systems.length === 0) throw new Error("the plan named no session, so there is no night to report");
  const standing = /** @type {import("./release.mjs").Standing} */ (env.STANDING ?? "");
  if (!["tested", "new", "older"].includes(standing) || !/^\d+\.\d+\.\d+$/.test(env.RELEASE ?? "")) throw new Error("the plan named no release and no standing");
  const file = path.join(io.root, TESTED_FILE);
  const tested = fs.existsSync(file) ? fs.readFileSync(file, "utf8") : null;
  const link = `${env.GITHUB_SERVER_URL ?? ""}/${env.GITHUB_REPOSITORY ?? ""}/actions/runs/${env.GITHUB_RUN_ID ?? ""}`;
  const run = { release: env.RELEASE ?? "", standing, night: io.night, link, tested };
  const sessions = readNight(folder, systems);
  const tickets = ticketsOf(sessions, run);
  const smoke = providerTicketOf(comparisonOf(folder), run);
  if (smoke !== undefined) tickets.set("provider", smoke);
  const like = [...sessions.values()][0]?.like ?? null;
  for (const [system, night] of sessions) print(`${system}: ${night === null ? "broken (no night)" : verdict(night) === "re-run" ? "re-run, no session" : verdict(night)}`);
  const forge = io.forge ?? ghForge(env.GITHUB_REPOSITORY ?? "");
  const done = await keepTickets(forge, tickets, io.night, { release: run.release, systems });
  // The patch is kept only where the ticket raise was opened or updated, and so names it.
  if (done.some((line) => /^raise: (opened|updated) #/.test(line)) && tested !== null && like !== null) {
    fs.mkdirSync(path.join(folder, RAISE.folder), { recursive: true });
    fs.writeFileSync(path.join(folder, RAISE.folder, RAISE.file), raisePatch(tested, run.release, like));
    print(`the raise: ${RAISE.folder}/${RAISE.file} adds ${run.release} canary ${like}`);
  }
  for (const line of done) print(line);
  return 0;
}

/** A file of JSON in `out/` of a bench, or null where it is not there. */
const outOf = (/** @type {import("./bench.mjs").Bench} */ bench, /** @type {string} */ name) => {
  const file = path.join(bench.out, name);
  return fs.existsSync(file) ? JSON.parse(fs.readFileSync(file, "utf8")) : null;
};

/**
 * `shapes <root>`: the night of a session, in `out/night.json` of its bench, with its diff as a
 * table in `out/diff.md`, from what the steps of the session and of the scrub left in `out/`: how
 * the session ended and what Hive made of it (`session.json`), and the fixture of the night
 * (`fixture/`) where the scrub passed (`scrub.json`). Without `session.json` it writes nothing and
 * fails, and the report finds the session broken; without a fixture the night's changes are null.
 * A check of Hive that did not run is no pass, and a cost that Hive did not give stays null.
 * @param {{ bench: import("./bench.mjs").Bench, installed: { release: string, system: string },
 *   standing: string, root: string, print?: (line: string) => void }} at the bench, what
 *   `install` handed over, where the release stands, and the checkout whose tested file and
 *   fixtures are the base
 * @returns {number}
 */
export function shapesStep(at) {
  const print = at.print ?? ((/** @type {string} */ line) => process.stdout.write(`${line}\n`));
  const session = /** @type {Session | null} */ (outOf(at.bench, "session.json"));
  if (session === null) throw new Error("the step of the session left no out/session.json, so the night has nothing to say");
  const scrub = /** @type {{ passed: boolean, why?: string } | null} */ (outOf(at.bench, "scrub.json"));
  const tested = testedOf(fs.readFileSync(path.join(at.root, TESTED_FILE), "utf8"));
  const fixture = path.join(at.bench.out, "fixture");
  const scrubbed = scrub?.passed === true && fs.existsSync(path.join(fixture, "scrubbed.json"));
  const compared = scrubbed ? compareNight(at.root, tested, fixture) : null;
  /** @type {Night} */
  const night = {
    release: at.installed.release,
    system: at.installed.system,
    standing: /** @type {import("./release.mjs").Standing} */ (at.standing),
    ending: session.ending,
    changes: compared?.changes ?? null,
    scrub: scrubbed ? null : (scrub?.why ?? (scrub === null ? "the scrub did not run" : "the scrub left no fixture")),
    check: session.check ?? { passed: false, unknown: [] },
    cost: { statusLine: session.statusLine ?? null, hive: session.cost?.money ?? null, unpriced: session.cost?.unpriced ?? false, elsewhere: session.cost?.elsewhere ?? 0, requests: session.cost?.requests ?? null },
    calls: session.calls ?? null,
    like: compared?.like ?? [...tested].reverse().find((line) => line.by === "fixtures")?.version ?? null,
    bases: compared?.bases ?? {},
  };
  fs.writeFileSync(path.join(at.bench.out, "night.json"), `${JSON.stringify(night, null, 2)}\n`);
  if (compared) fs.writeFileSync(path.join(at.bench.out, "diff.md"), `${render(compared.changes)}\n`);
  print(`${at.installed.system}: ${verdict(night)}${compared ? `, ${compared.changes.length} changes of shape` : ", no fixture"}`);
  return 0;
}

/**
 * What the launched steps of a system left: their release and what they found, or null where they left
 * nothing that reads.
 * @param {string} folder
 * @param {string} system
 * @returns {(import("./launched.mjs").Launched & { release: string }) | null}
 */
function launchedOf(folder, system) {
  try {
    const read = JSON.parse(fs.readFileSync(path.join(folder, launchedArtifactOf(system), LAUNCHED_FILE), "utf8"));
    const steps = Array.isArray(read.steps) && read.steps.length === STEPS.length && read.steps.every((/** @type {any} */ step, /** @type {number} */ at) => step?.name === STEPS[at] && [true, false, null].includes(step.ok));
    return steps && Array.isArray(read.others) && read.others.every(Number.isInteger) && read.system === system && /^\d+\.\d+\.\d+$/.test(read.release) && (read.skipped === null || typeof read.skipped === "string") ? read : null;
  } catch {
    return null;
  }
}

/**
 * The tickets of the launched steps. `launched` is a finding of any system that left something to read; null where
 * the steps of every system ran and went as they have to; and not there where a system skipped them or left nothing,
 * so that its ticket stays as it is. `unread` names the systems that left nothing, and is null where each left
 * something, steps that did not run among them: a night that was read closes the ticket of one that was not.
 * @param {Map<string, ReturnType<typeof launchedOf>>} found
 * @param {{ release: string, night: string, link: string }} run the newest release that the tested file names, and the run
 * @returns {Map<"launched" | "unread", { title: string, body: string } | null>}
 */
export function launchedTicketsOf(found, run) {
  const tickets = new Map();
  const intro = (/** @type {"launched" | "unread"} */ kind, /** @type {string} */ release, /** @type {string[]} */ systems) => `${MARKERS[kind]}\n${standingLine(release, systems)}\nThe night of ${run.night} `;
  const outro = "\n\nThese steps say nothing of the smoke or of the release of the night, and hold up no raise (`tools/canary/launched.mjs`).\n";
  const red = [...found].flatMap(([system, one]) => (one !== null && isFinding(one) ? [{ system, one }] : []));
  if (red.length > 0) {
    const release = red[0].one.release;
    const rows = red.map(({ system, one }) => `${system}:\n\n${linesOf(one).map((line) => `- ${line}`).join("\n")}`).join("\n\n");
    tickets.set("launched", { title: TITLES.launched(release), body: `${intro("launched", release, red.map(({ system }) => system))}launched a session of Claude Code ${release} through Hive: [the run](${run.link}).\n\n${rows}${outro}` });
  } else if ([...found.values()].every((one) => one !== null && one.skipped === null)) {
    tickets.set("launched", null);
  }
  const unread = [...found].filter(([, one]) => one === null).map(([system]) => system);
  tickets.set("unread", unread.length === 0 ? null : { title: TITLES.unread(run.release), body: `${intro("unread", run.release, unread)}took the launched steps to ${listed(unread)}, where the job left nothing to read: [the run](${run.link}). The log of the job says where it ended.${outro}` });
  return tickets;
}

/**
 * `launched-report <folder>`: the tickets of the launched steps, from their artifacts in the folder. It
 * runs in a job of its own, and reads and writes nothing of the report of the smoke.
 * @param {string} folder
 * @param {Record<string, string | undefined>} env
 * @param {{ root: string, night: string, forge?: Forge, print?: (line: string) => void }} io
 * @returns {Promise<number>}
 */
export async function launchedStep(folder, env, io) {
  const print = io.print ?? ((/** @type {string} */ line) => process.stdout.write(`${line}\n`));
  const systems = /** @type {string[]} */ (JSON.parse(env.MATRIX || "[]").map((/** @type {{ system: string }} */ one) => one.system));
  if (systems.length === 0) throw new Error("the plan named no session, so there are no launched steps to report");
  const found = new Map(systems.map((system) => [system, launchedOf(folder, system)]));
  for (const [system, one] of found) print(`${system}: ${one === null ? "nothing to read" : isFinding(one) ? "a finding" : (one.skipped ?? "as it has to be")}`);
  const release = testedOf(fs.readFileSync(path.join(io.root, TESTED_FILE), "utf8")).at(-1)?.version ?? "";
  const tickets = launchedTicketsOf(found, { release, night: io.night, link: `${env.GITHUB_SERVER_URL ?? ""}/${env.GITHUB_REPOSITORY ?? ""}/actions/runs/${env.GITHUB_RUN_ID ?? ""}` });
  for (const line of await keepTickets(io.forge ?? ghForge(env.GITHUB_REPOSITORY ?? ""), tickets, io.night, { release, systems })) print(line);
  return 0;
}
