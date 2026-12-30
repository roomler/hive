// Tests of the workflow of the canary, read as text: what starts it, which job holds which right
// and which secret, and what leaves a job. Run: node --test tools/canary/*.test.mjs
import { test } from "node:test";
import assert from "node:assert/strict";
import fs from "node:fs";
import path from "node:path";
import { fileURLToPath } from "node:url";
import { SCHEDULES } from "./main.mjs";
import { artifactOf, PROVIDER_ARTIFACT, RAISE } from "./report.mjs";

const here = path.dirname(fileURLToPath(import.meta.url));
const text = fs.readFileSync(path.join(here, "..", "..", ".github", "workflows", "canary.yml"), "utf8").replace(/\r\n/g, "\n");

// The lines of a block that starts at a line of the given indentation and name, up to the next
// line of the same indentation or less.
const block = (/** @type {string} */ from, /** @type {string} */ header) => {
  const lines = from.split("\n");
  const at = lines.indexOf(header);
  assert.ok(at >= 0, `canary.yml holds the line ${JSON.stringify(header)}`);
  const indent = header.length - header.trimStart().length;
  const end = lines.findIndex((line, i) => i > at && line.trim() !== "" && !line.trimStart().startsWith("#") && line.length - line.trimStart().length <= indent);
  return lines.slice(at + 1, end < 0 ? undefined : end).join("\n");
};
const jobs = () => {
  const body = block(text, "jobs:");
  return new Map([...body.matchAll(/^ {2}([\w-]+):\n((?:(?: {4}.*)?\n?)*)/gm)].map((m) => [m[1], m[2]]));
};

test("the canary starts on its schedules and by hand, and on no change of a branch", () => {
  const on = block(text, "on:");
  const events = [...on.matchAll(/^ {2}([a-z_]+):/gm)].map((m) => m[1]);
  assert.deepEqual(events, ["schedule", "workflow_dispatch"]);
  const crons = [...on.matchAll(/cron: "([^"]+)"/g)].map((m) => m[1]);
  assert.deepEqual(crons, Object.keys(SCHEDULES), "the crons of canary.yml are those of main.mjs, SCHEDULES");
  assert.doesNotMatch(text, /pull_request|merge_group|^\s*push:|workflow_run|repository_dispatch/m);
});

test("the workflow gives no right of its own, and each job the least that it needs", () => {
  assert.match(text, /^permissions: \{\}$/m);
  const all = jobs();
  assert.deepEqual([...all.keys()], ["plan", "session", "provider", "report"]);
  const rights = (/** @type {string} */ job) => block(all.get(job) ?? "", "    permissions:").split("\n").map((l) => l.trim()).filter(Boolean).sort();
  assert.deepEqual(rights("plan"), ["contents: read"]);
  assert.deepEqual(rights("session"), ["contents: read"]);
  assert.deepEqual(rights("provider"), ["actions: read", "contents: read", "id-token: write"]);
  assert.deepEqual(rights("report"), ["contents: read", "issues: write"]);
});

test("the key of the API account is in one step of one job, and that job may write nothing", () => {
  const uses = [...text.matchAll(/\$\{\{\s*secrets\.([A-Z_]+)\s*\}\}/g)].map((m) => m[1]);
  assert.deepEqual(uses, ["CANARY_API_KEY"]);
  const session = jobs().get("session") ?? "";
  assert.match(session, /^ {4}environment: canary$/m);
  const steps = session.split(/\n(?= {6}- )/).filter((s) => s.includes("secrets."));
  assert.equal(steps.length, 1);
  assert.match(steps[0], /^ {6}- name: One session under the guard\n/);
  assert.match(steps[0], /run: node tools\/canary\/main\.mjs session /);
  for (const [name, body] of jobs()) if (name !== "session") assert.doesNotMatch(body, /environment: canary$/m, name);
});

test("what a session found reaches the report though its step failed: each step after it runs unless the run is cancelled", () => {
  const steps = (jobs().get("session") ?? "").split(/\n(?= {6}- )/);
  const at = steps.findIndex((step) => step.includes("main.mjs session "));
  const after = steps.slice(at + 1);
  assert.deepEqual(after.map((step) => /main\.mjs (\w+) |uses: actions\/([\w-]+)@/.exec(step)?.slice(1).find(Boolean)), ["scrub", "shapes", "upload-artifact"]);
  for (const step of after) assert.match(step, /^ {8}if: \$\{\{ !cancelled\(\) \}\}$/m, step.split("\n", 1)[0]);
});

test("a session keeps only the folder out of its bench, and no checkout keeps a credential", () => {
  const session = jobs().get("session") ?? "";
  const paths = [...session.matchAll(/^ {10}path: (.*)$/gm)].map((m) => m[1]);
  assert.deepEqual(paths, ["${{ runner.temp }}/canary/out"]);
  const checkouts = text.match(/uses: actions\/checkout@/g)?.length ?? 0;
  assert.equal((text.match(/persist-credentials: false/g) ?? []).length, checkouts);
});

test("every action is pinned by its commit", () => {
  for (const [, action, pin] of text.matchAll(/uses: ([^@\s]+)@(\S+)/g)) assert.match(pin, /^[0-9a-f]{40}$/, action);
});

test("the report waits for a plan, reads what the sessions kept, and keeps the raise alone", () => {
  const report = jobs().get("report") ?? "";
  assert.match(report, /^ {4}needs: \[plan, session, provider\]$/m);
  assert.match(report, /^ {4}if: \$\{\{ !cancelled\(\) && needs\.plan\.result == 'success' \}\}$/m, "a night without a plan has no release to report");
  const steps = report.split(/\n(?= {6}- )/);
  const take = steps.find((step) => step.includes("actions/download-artifact@")) ?? "";
  assert.match(take, /^ {10}pattern: canary-\*$/m);
  assert.match(take, /^ {10}path: \$\{\{ runner\.temp \}\}\/night$/m);
  assert.doesNotMatch(take, /merge-multiple/, "each artifact lies in a folder of its name, as readNight reads them");
  const run = steps.find((step) => step.includes("main.mjs report")) ?? "";
  assert.match(run, /^ {8}if: \$\{\{ !cancelled\(\) \}\}$/m, "a night whose sessions kept nothing is reported as broken");
  for (const name of ["release", "standing", "matrix"]) assert.match(run, new RegExp(`^ {10}${name.toUpperCase()}: \\$\\{\\{ needs\\.plan\\.outputs\\.${name} \\}\\}$`, "m"), name);
  assert.match(run, /run: node tools\/canary\/main\.mjs report "\$RUNNER_TEMP\/night"$/m);
  const kept = [...report.matchAll(/^ {10}path: (.*)$/gm)].map((m) => m[1]);
  assert.deepEqual(kept, ["${{ runner.temp }}/night", `${"${{ runner.temp }}"}/night/${RAISE.folder}`]);
  assert.match(report, new RegExp(`^ {10}name: ${RAISE.artifact}$`, "m"));
  // The names of the artifacts are those that the report reads.
  const session = jobs().get("session") ?? "";
  assert.match(session, /^ {10}name: canary-\$\{\{ matrix\.system \}\}$/m);
  assert.equal(artifactOf("linux"), "canary-linux");
  assert.match(jobs().get("provider") ?? "", new RegExp(`^ {10}name: ${PROVIDER_ARTIFACT}$`, "m"));
});

test("the job provider takes the ids of federation from a variable, holds no secret, and keeps only the comparison", () => {
  const provider = jobs().get("provider") ?? "";
  assert.match(provider, /^ {4}environment: canary-provider$/m);
  assert.doesNotMatch(provider, /secrets\./);
  assert.match(provider, /^ {10}FEDERATION: \$\{\{ vars\.CANARY_FEDERATION \}\}$/m);
  assert.match(provider, /^ {8}run: node tools\/canary\/main\.mjs provider "\$RUNNER_TEMP\/provider"$/m);
  const paths = [...provider.matchAll(/^ {10}path: (.*)$/gm)].map((m) => m[1]);
  assert.deepEqual(paths, ["${{ runner.temp }}/provider/out"]);
  assert.match(provider, /^ {10}if-no-files-found: error$/m);
});
