// Tests of the keeper of the tickets of the night. No forge: a stand-in keeps the tickets.
import { test } from "node:test";
import assert from "node:assert/strict";
import { COMMENTED, commentOf, failuresOf, ghForge, keepTickets, LABEL, laneOf, LISTED, LONGEST, markerOf, planOf, textOf, TITLE } from "./tickets.mjs";

const NIGHT = "2027-03-07";
const RUN = "https://forge.example/runs/1";

/** A forge that keeps its tickets in memory, and the list of what was done to it. */
function standIn(tickets = []) {
  /** @type {string[]} */
  const calls = [];
  let next = 100;
  /** @type {import("./tickets.mjs").Forge} */
  const forge = {
    async open(label) {
      calls.push(`open ${label}`);
      return tickets.filter((t) => t.open).map(({ number, body }) => ({ number, body }));
    },
    async create(title, body, label) {
      calls.push(`create ${label}`);
      tickets.push({ number: next, title, body, open: true });
      return next++;
    },
    async edit(number, title, body) {
      calls.push(`edit #${number}`);
      Object.assign(tickets.find((t) => t.number === number) ?? {}, { title, body });
    },
    async comment(number) {
      calls.push(`comment #${number}`);
    },
    async close(number) {
      calls.push(`close #${number}`);
      Object.assign(tickets.find((t) => t.number === number) ?? {}, { open: false });
    },
  };
  return { forge, calls, tickets };
}

test("the marker of a lane reads back, from the first line of a ticket alone", () => {
  assert.equal(laneOf(`${markerOf("flaky hive-store sqlite::kill::x")}\ntext`), "flaky hive-store sqlite::kill::x");
  assert.equal(laneOf(`${markerOf("soak")}\r\ntext`), "soak");
  assert.equal(laneOf(`text\n${markerOf("soak")}`), null, "a marker quoted below the first line marks nothing");
  assert.equal(laneOf("no marker"), null);
  assert.equal(laneOf(undefined), null);
});

test("the text of a ticket names the lane, the night, the run and the failures", () => {
  const { title, body } = textOf("soak", ["macos-arm64: hive x", "linux-x86_64: hive `y`\nz", "macos-arm64: hive x"], NIGHT, RUN);
  assert.equal(title, "The nightly lane soak fails");
  assert.equal(laneOf(body), "soak");
  assert.ok(body.includes(NIGHT) && body.includes(`(${RUN})`));
  assert.deepEqual(failuresOf(body), ["linux-x86_64: hive 'y' z", "macos-arm64: hive x"], "each failure once, on one line, without a backtick, in order");
  assert.deepEqual(failuresOf(body.replace(/\n/g, "\r\n")), ["linux-x86_64: hive 'y' z", "macos-arm64: hive x"]);
  assert.deepEqual(failuresOf("no list"), []);
});

test("the title of the ticket of a flaky test is cut to what the forge takes, and its marker keeps the whole name", () => {
  const short = textOf("flaky hive cli::a_test", ["x"], NIGHT, RUN);
  assert.equal(short.title, "The test hive cli::a_test is flaky");
  const name = `hive cli::${"a_long_name_".repeat(30)}`;
  const long = textOf(`flaky ${name}`, ["x"], NIGHT, RUN);
  assert.equal(long.title.length, TITLE);
  assert.ok(long.title.startsWith(`The test hive cli::a_long_name_`) && long.title.endsWith("..."), long.title);
  assert.equal(laneOf(long.body), `flaky ${name}`);
  assert.equal(textOf(`flaky ${"x".repeat(TITLE - 18)}`, ["x"], NIGHT, RUN).title.length, TITLE, "a title of exactly the cap is kept whole");
  assert.ok(!textOf(`flaky ${"x".repeat(TITLE - 18)}`, ["x"], NIGHT, RUN).title.endsWith("..."));
});

test("a lane that fails opens one ticket, and on the next night only writes it again", async () => {
  assert.deepEqual(planOf("soak", null, { passed: false, failures: ["a leak"] }), [{ act: "open", lane: "soak", failures: ["a leak"] }]);
  assert.deepEqual(planOf("soak", { number: 7, failures: ["a leak"] }, { passed: false, failures: ["a leak"] }).map((a) => a.act), ["edit"]);
  const { forge, calls, tickets } = standIn([{ number: 3, title: "another", body: "<!-- hive-canary: x -->", open: true }]);
  const failing = new Map([["soak", { passed: false, failures: ["linux-x86_64: hive soak::a"] }]]);
  assert.deepEqual(await keepTickets(forge, failing, { night: NIGHT, run: RUN, act: true }), ["soak: open #100, 1 failing"]);
  assert.deepEqual(await keepTickets(forge, failing, { night: "2027-03-08", run: RUN, act: true }), ["soak: write #100 again, 1 failing"]);
  assert.deepEqual(calls, [`open ${LABEL}`, `create ${LABEL}`, `open ${LABEL}`, "edit #100"]);
  assert.equal(tickets.filter((t) => t.open && laneOf(t.body) === "soak").length, 1);
  assert.ok(tickets[1].body.includes("2027-03-08"), "the text names the last night that failed");
});

test("a ticket is commented on only where its failures changed, and closed when the lane passes", async () => {
  const open = { number: 7, failures: ["a leak"] };
  assert.deepEqual(planOf("soak", open, { passed: false, failures: ["a slow query", "a leak"] }).map((a) => a.act), ["edit", "comment"]);
  assert.deepEqual(planOf("soak", open, { passed: true, failures: [] }), [{ act: "close", ticket: 7, lane: "soak" }]);
  assert.deepEqual(planOf("soak", null, { passed: true, failures: [] }), []);
  assert.deepEqual(planOf("soak", open, null), [], "a lane that did not run leaves its ticket as it is");
  assert.equal(commentOf(["a leak"], ["a slow query"], NIGHT, RUN), `The night of ${NIGHT} fails otherwise, [the run](${RUN}).\n\nFails now:\n- \`a slow query\`\n\nPasses now:\n- \`a leak\`\n`);
  const { forge, calls } = standIn([
    { number: 7, title: "", body: textOf("soak", ["a leak"], NIGHT, RUN).body, open: true },
    { number: 8, title: "", body: textOf("tests", ["x"], NIGHT, RUN).body, open: true },
    { number: 9, title: "", body: textOf("soak", ["a leak"], NIGHT, RUN).body, open: true },
  ]);
  const night = new Map([
    ["soak", { passed: false, failures: ["a leak", "a slow query"] }],
    ["tests", { passed: true, failures: [] }],
    ["budgets", null],
  ]);
  assert.deepEqual(await keepTickets(forge, night, { night: NIGHT, run: RUN, act: true }), ["soak: write #7 again, 2 failing", "soak: comment on #7, as its failures changed", "tests: close #8"]);
  assert.deepEqual(calls.slice(1), ["edit #7", "comment #7", "close #8"], "of two tickets of a lane the older is kept");
});

test("a night that does not act reads the tickets and says what it would do", async () => {
  const { forge, calls } = standIn([{ number: 7, title: "", body: textOf("soak", ["a leak"], NIGHT, RUN).body, open: true }]);
  const night = new Map([
    ["soak", { passed: true, failures: [] }],
    ["tests", { passed: false, failures: ["x"] }],
  ]);
  assert.deepEqual(await keepTickets(forge, night, { night: NIGHT, run: RUN, act: false }), ["soak: would close #7", "tests: would open a ticket, 1 failing"]);
  assert.deepEqual(calls, [`open ${LABEL}`]);
});

test("the forge through gh hands every text on its standard input, and reads the number of a ticket it made", async () => {
  /** @type {[string[], string | undefined][]} */
  const calls = [];
  const gh = (/** @type {string[]} */ args, /** @type {string | undefined} */ input) => {
    calls.push([args, input]);
    if (args[1] === "list") return JSON.stringify([{ number: 4, body: "b" }]);
    if (args[1] === "create" && args[0] === "issue") return "https://forge.example/o/r/issues/12\n";
    return "";
  };
  const forge = ghForge("o/r", gh);
  assert.deepEqual(await forge.open(LABEL), [{ number: 4, body: "b" }]);
  assert.equal(await forge.create("t", "the body", LABEL), 12);
  assert.equal(await forge.create("t", "the body", LABEL), 12);
  await forge.close(4, "closed");
  assert.equal(calls.filter(([args]) => args[0] === "label").length, 1, "the label is made once");
  for (const [args, input] of calls) assert.ok(!args.includes("the body") && !args.includes("closed"), `no text on the command line: ${args.join(" ")} ${input ?? ""}`);
  assert.throws(() => ghForge("not a repository", gh), /<owner>\/<name>/);
  await assert.rejects(ghForge("o/r", () => "made nothing").create("t", "b", LABEL), /named no ticket/);
});

test("the comments of a ticket through gh say which come from a member of the repository", async () => {
  /** @type {string[][]} */
  const calls = [];
  const comments = [
    { body: "accept: linux-x86_64 hook.load answers.p99: a reason", createdAt: "2027-03-08T09:00:00Z", authorAssociation: "MEMBER" },
    { body: "accept: linux-x86_64 hook.load answers.p50: a reason", createdAt: "2027-03-08T10:00:00Z", authorAssociation: "NONE" },
    { body: "seen", createdAt: "2027-03-08T11:00:00Z", authorAssociation: "OWNER" },
  ];
  const gh = (/** @type {string[]} */ args) => (calls.push(args), JSON.stringify({ comments }));
  assert.deepEqual(await ghForge("o/r", gh).comments(7), [
    { body: comments[0].body, at: "2027-03-08T09:00:00Z", member: true },
    { body: comments[1].body, at: "2027-03-08T10:00:00Z", member: false },
    { body: "seen", at: "2027-03-08T11:00:00Z", member: true },
  ]);
  assert.deepEqual(calls, [["issue", "view", "7", "--repo", "o/r", "--json", "comments"]]);
});

test("a night on which hundreds of tests fail on four systems stays within the text and the comment of GitHub, and its set is still compared", () => {
  const systems = ["linux-x86_64", "linux-aarch64", "windows-x86_64", "macos-arm64"];
  const many = systems.flatMap((system) => Array.from({ length: 400 }, (_, n) => `${system}: hive daemon::case_${String(n).padStart(3, "0")}_${"x".repeat(300)}`));
  const { body } = textOf("tests", many, NIGHT, RUN);
  assert.ok(body.length < 65536, `the text holds ${body.length} characters`);
  const listed = failuresOf(body);
  assert.equal(listed.length, LISTED + 1, "the listed failures and the line of the rest");
  assert.ok(listed.every((f) => f.length <= LONGEST + 60), "each failure is cut");
  assert.match(listed[LISTED], new RegExp(`^and ${many.length - LISTED} more, which the run lists`));
  // The same night again writes the ticket and does not comment; one more failure past the list does.
  assert.deepEqual(planOf("tests", { number: 9, failures: listed }, { passed: false, failures: [...many].reverse() }).map((s) => s.act), ["edit"]);
  const more = [...many, "windows-x86_64: hive zz"];
  const plan = planOf("tests", { number: 9, failures: listed }, { passed: false, failures: more });
  assert.deepEqual(plan.map((s) => s.act), ["edit", "comment"]);
  assert.deepEqual(failuresOf(textOf("tests", plan[0].failures, NIGHT, RUN).body), plan[0].failures, "the text of a listed night lists it as it is");
  const other = systems.flatMap((system) => Array.from({ length: 400 }, (_, n) => `${system}: hive store::case_${n}`));
  const comment = commentOf(listed, planOf("tests", null, { passed: false, failures: other })[0].failures, NIGHT, RUN);
  assert.ok(comment.length < 65536, `the comment holds ${comment.length} characters`);
  assert.equal(comment.split("\n").filter((line) => line.startsWith("- ")).length, 2 * (COMMENTED + 1));
});
