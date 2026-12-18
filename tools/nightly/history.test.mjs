// Tests of the history of the nights. No forge: a stand-in of `gh` answers as the API of git
// objects does.
import { test } from "node:test";
import assert from "node:assert/strict";
import { addToHistory, appended, BRANCH, ghHistory, linesOf, NotFastForward, TRIES } from "./history.mjs";

test("the history is read line by line, and a line is added at its end", () => {
  assert.deepEqual(linesOf('{"night":"2027-03-06"}\n\n{"night":"2027-03-07"}\r\n'), [{ night: "2027-03-06" }, { night: "2027-03-07" }]);
  assert.throws(() => linesOf('{"night":"2027-03-06"}\n{\n'), /line 2 of the history is no JSON/);
  assert.equal(appended("", [{ a: 1 }]), '{"a":1}\n');
  assert.equal(appended('{"a":1}', [{ a: 2 }, { a: 3 }]), '{"a":1}\n{"a":2}\n{"a":3}\n');
  assert.equal(appended('{"a":1}\n', []), '{"a":1}\n');
});

/** A history in memory, whose branch another writer moves the first `moves` times it is written. */
function standIn(moves = 0) {
  /** @type {{ sha: string, parent: string | null, files: Map<string, string> }[]} */
  const commits = [];
  /** @type {string | null} */
  let head = null;
  /** @type {import("./history.mjs").History} */
  const history = {
    async head() {
      return head;
    },
    async read(file, commit) {
      return commits.find((c) => c.sha === commit)?.files.get(file) ?? "";
    },
    async write(from, files, message) {
      if (moves > 0) {
        moves -= 1;
        const sha = `other-${commits.length}`;
        const before = commits.find((c) => c.sha === head)?.files ?? new Map();
        commits.push({ sha, parent: head, files: new Map([...before, ["nights.jsonl", appended(before.get("nights.jsonl") ?? "", [{ night: "by another" }])]]) });
        head = sha;
      }
      if (from !== head) throw new NotFastForward("moved");
      const before = commits.find((c) => c.sha === head)?.files ?? new Map();
      const sha = `${message}-${commits.length}`;
      commits.push({ sha, parent: head, files: new Map([...before, ...files]) });
      head = sha;
      return sha;
    },
  };
  return { history, commits, head: () => head };
}

test("a night adds its lines in one commit, and again on the new head where the branch moved meanwhile", async () => {
  const { history, commits, head } = standIn();
  await addToHistory(history, new Map([["nights.jsonl", [{ night: "2027-03-06" }]]]), "first");
  const second = await addToHistory(history, new Map([["nights.jsonl", [{ night: "2027-03-07" }]], ["trend/linux-x86_64.jsonl", [{ v: 1 }]]]), "second");
  assert.equal(head(), second);
  assert.equal(commits.at(-1)?.parent, commits.at(-2)?.sha, "a commit's parent is the head that it read");
  assert.deepEqual(linesOf(commits.at(-1)?.files.get("nights.jsonl") ?? ""), [{ night: "2027-03-06" }, { night: "2027-03-07" }]);
  const moved = standIn(1);
  await addToHistory(moved.history, new Map([["nights.jsonl", [{ night: "2027-03-08" }]]]), "third");
  assert.deepEqual(linesOf(moved.commits.at(-1)?.files.get("nights.jsonl") ?? ""), [{ night: "by another" }, { night: "2027-03-08" }], "the line of the other writer is kept");
  await assert.rejects(addToHistory(standIn(TRIES).history, new Map([["nights.jsonl", [{}]]]), "x"), NotFastForward, "a branch that moves on every try ends the record with an error");
});

test("the history through gh makes a commit on the head that it read, and moves the branch only by a fast forward", async () => {
  /** @type {[string[], any][]} */
  const calls = [];
  const failure = (/** @type {number} */ status) => Object.assign(new Error("gh failed"), { stderr: `gh: answered (HTTP ${status})` });
  const gh = (/** @type {number | null} */ refused) => (/** @type {string[]} */ args, /** @type {string | undefined} */ input) => {
    const body = input === undefined ? undefined : JSON.parse(input);
    calls.push([args, body]);
    const route = args.find((a) => a.startsWith("repos/")) ?? "";
    if (route.endsWith(`git/ref/heads/${BRANCH}`)) return JSON.stringify({ object: { sha: "h1" } });
    if (route.includes("/contents/")) throw failure(404);
    if (route.endsWith("git/blobs")) return JSON.stringify({ sha: "b1" });
    if (route.endsWith("git/commits/h1")) return JSON.stringify({ tree: { sha: "t0" } });
    if (route.endsWith("git/trees")) return JSON.stringify({ sha: "t1" });
    if (route.endsWith("git/commits")) return JSON.stringify({ sha: "c1" });
    if (route.endsWith(`git/refs/heads/${BRANCH}`) && refused !== null) throw failure(refused);
    return "{}";
  };
  const history = ghHistory("o/r", gh(null));
  assert.equal(await history.head(), "h1");
  assert.equal(await history.read("nights.jsonl", "h1"), "", "a file that the branch does not hold yet is empty");
  assert.equal(await history.write("h1", new Map([["nights.jsonl", "{}\n"]]), "the night"), "c1");
  const [, tree] = calls.find(([args]) => args.some((a) => a.endsWith("git/trees"))) ?? [];
  assert.deepEqual(tree, { base_tree: "t0", tree: [{ path: "nights.jsonl", mode: "100644", type: "blob", sha: "b1" }] });
  const [, commit] = calls.find(([args]) => args.some((a) => a.endsWith("git/commits"))) ?? [];
  assert.deepEqual(commit, { message: "the night", tree: "t1", parents: ["h1"] });
  const [move, moved] = calls.at(-1) ?? [];
  assert.deepEqual([move?.[3], moved], ["PATCH", { sha: "c1", force: false }]);
  await assert.rejects(ghHistory("o/r", gh(422)).write("h1", new Map(), "x"), NotFastForward);
  await assert.rejects(ghHistory("o/r", gh(500)).write("h1", new Map(), "x"), /gh failed/);
  calls.length = 0;
  await ghHistory("o/r", gh(null)).write(null, new Map([["nights.jsonl", "{}\n"]]), "the first night");
  assert.deepEqual(calls.at(-1)?.[1], { ref: `refs/heads/${BRANCH}`, sha: "c1" }, "the first night makes the branch, with a commit that has no parent");
  assert.deepEqual(calls.find(([args]) => args.some((a) => a.endsWith("git/commits")))?.[1].parents, []);
});
