// The rule by which the recorder of the fixtures and the servers of the flows find the program of the
// mock, so that both run the mock that one build made. Cargo is stood in by the test, so the tests
// run where no cargo is. And the check of the fixtures, held against what a mock of any revision of
// the API that serves any list of resources answers, from the fixtures themselves, so the tests run
// where no mock is.

import assert from "node:assert/strict";
import { mkdtempSync, readFileSync, rmSync, writeFileSync } from "node:fs";
import { tmpdir } from "node:os";
import { join } from "node:path";
import { test } from "node:test";
import { fileURLToPath } from "node:url";

import {
  checkpoints,
  type File,
  filled,
  fixtures,
  holds,
  METADATA,
  mockProgram,
  path,
  type Ran,
  REVISION,
  revision,
  type Run,
  SAMPLES,
  BUILD,
  type Installed,
  installed,
  RESERVED,
  SERVES,
} from "./record.ts";

const NAME = process.platform === "win32" ? "hive-mock-api.exe" : "hive-mock-api";
const CHECKOUT = fileURLToPath(new URL("../../..", import.meta.url));

/** A cargo that gives `ran`, and keeps what it was asked. */
function cargo(ran: Ran): { run: Run; asked: { program: string; args: string[]; env: Record<string, string | undefined> }[] } {
  const asked: { program: string; args: string[]; env: Record<string, string | undefined> }[] = [];
  return {
    asked,
    run: (program, args, env) => {
      asked.push({ program, args, env });
      return ran;
    },
  };
}

/** What `cargo metadata` writes, with the folder of the builds that a setting of cargo named. */
function metadata(target: unknown): Ran {
  const written = { packages: [], workspace_root: CHECKOUT, target_directory: target, version: 1 };
  return { status: 0, stdout: JSON.stringify(written), stderr: "" };
}

test("the mock is the one that cargo built under the folder of its builds, which cargo names", () => {
  const target = join(CHECKOUT, "a-target-folder-that-a-setting-of-cargo-names");
  const env = { CARGO_BUILD_TARGET_DIR: target };
  const asked = cargo(metadata(target));
  assert.equal(mockProgram(env, asked.run), join(target, "debug", NAME));
  assert.deepEqual(asked.asked, [{ program: "cargo", args: METADATA, env }], "cargo is asked once, in the environment given");
  assert.deepEqual(METADATA, ["metadata", "--format-version", "1", "--no-deps", "--manifest-path", join(CHECKOUT, "Cargo.toml")]);
});

test("HIVE_MOCK_API names another mock, and cargo is not asked; an empty one names none", () => {
  const asked = cargo({ status: 101, stdout: "", stderr: "cargo was asked" });
  assert.equal(mockProgram({ HIVE_MOCK_API: "an-invented-mock", CARGO_TARGET_DIR: "ignored" }, asked.run), "an-invented-mock");
  assert.deepEqual(asked.asked, []);
  const target = join(CHECKOUT, "target");
  assert.equal(mockProgram({ HIVE_MOCK_API: "" }, cargo(metadata(target)).run), join(target, "debug", NAME));
});

test("where cargo fails, does not run, or names no folder in full, the rule says so and names no mock", () => {
  const cases: [Ran, RegExp][] = [
    [
      { status: 101, stdout: "", stderr: "error: could not find `Cargo.toml`" },
      /cargo metadata did not name the folder of the builds \(101\): error: could not find/,
    ],
    [{ status: null, stdout: "", stderr: "spawnSync cargo ENOENT" }, /\(not run\): spawnSync cargo ENOENT/],
    [{ status: 0, stdout: "warning: not JSON", stderr: "" }, /cargo metadata wrote no JSON/],
    [metadata(undefined), /cargo metadata named null as the folder of the builds/],
    [metadata("target"), /cargo metadata named "target" as the folder of the builds, which is no folder in full/],
  ];
  for (const [ran, said] of cases) assert.throws(() => mockProgram({}, cargo(ran).run), said);
});

/** Every fixture file, by its sample run, checkpoint and narrowing. */
function every(): string[] {
  return SAMPLES.flatMap(({ log }) => checkpoints(log).flatMap((after) => [false, true].map((narrowed) => path(log, after, narrowed))));
}

/** What a mock of the revision `number` that serves, reserves and is built as `given` says
 * answered, where it answered what the fixture at `file` holds. */
function answered(file: string, number: number, given: Installed = installed()): File {
  const held = JSON.parse(readFileSync(file, "utf8")) as File;
  return { ...held, answers: held.answers.map(({ asked, answer }) => ({ asked, answer: filled(asked, answer, number, given) })) };
}

/** The answer of `GET /v1/installation` in what a mock answered. */
function installation(file: File): { api: Record<string, unknown> } & Record<string, unknown> {
  const found = file.answers.find((one) => one.asked === "/v1/installation");
  assert.ok(found !== undefined, `${file.log} at ${file.after} holds no answer of the installation`);
  return found.answer as { api: Record<string, unknown> } & Record<string, unknown>;
}

test("every fixture holds the revision of the API as the placeholder, and a mock of any revision gives the same fixture", () => {
  const files = every();
  const document = revision();
  assert.equal(files.length, 36);
  for (const file of files) {
    const held = JSON.parse(readFileSync(file, "utf8")) as File;
    const api = installation(held).api;
    assert.equal(api.revision, REVISION, file);
    for (const given of [0, 3, 4, document, 1_000]) {
      const mock = answered(file, given);
      assert.equal(installation(mock).api.revision, given);
      assert.ok(holds(file, mock), `${file} is what a mock of revision ${given} answers`);
    }
  }
});

test("every fixture holds what the installation serves and reserves and its build as placeholders, and a mock of any of them gives the same fixture", () => {
  const files = every();
  const example = installed();
  assert.ok(example.serves.includes("installation"), "the example of the mock serves the installation");
  assert.ok(example.reserved.length > 0, "the example of the mock reserves resources of a later phase");
  const given: Installed[] = [
    example,
    { ...example, serves: [...example.serves, "a-resource-of-a-later-revision"] },
    { ...example, serves: example.serves.slice(1) },
    { ...example, serves: ["installation"] },
    { ...example, serves: [] },
    { ...example, reserved: example.reserved.slice(1), serves: [...example.serves, example.reserved[0] as string] },
    { ...example, reserved: [...example.reserved, "a-resource-of-a-later-phase"] },
    { ...example, reserved: [] },
    { ...example, build: "0.0.0" },
    { ...example, build: "0.1.0" },
    { ...example, build: "1.2.3-rc.1" },
  ];
  for (const file of files) {
    const held = JSON.parse(readFileSync(file, "utf8")) as File;
    const answer = installation(held);
    assert.deepEqual([answer.serves, answer.reserved, answer.build], [SERVES, RESERVED, BUILD], file);
    for (const one of given) {
      const mock = answered(file, 4, one);
      const replayed = installation(mock);
      assert.deepEqual({ serves: replayed.serves, reserved: replayed.reserved, build: replayed.build }, one);
      assert.ok(holds(file, mock), `${file} is what a mock of ${JSON.stringify(one)} answers`);
    }
  }
});

test("any other difference from what the mock answers fails the check, the revision of another form among them", () => {
  const file = path("export-214", 4332, false);
  const changes: [string, (mock: File) => void][] = [
    ["another major version", (mock) => (installation(mock).api.major = 2)],
    ["a revision that is text", (mock) => (installation(mock).api.revision = "4")],
    ["a revision that is no whole number", (mock) => (installation(mock).api.revision = 4.5)],
    ["no revision", (mock) => delete installation(mock).api.revision],
    ["a list served that is text", (mock) => (installation(mock).serves = "runs")],
    ["a list served with a name that is no text", (mock) => (installation(mock).serves = ["runs", 7])],
    ["nothing served named", (mock) => delete installation(mock).serves],
    ["a list reserved that is text", (mock) => (installation(mock).reserved = "inbox")],
    ["a list reserved with a name that is no text", (mock) => (installation(mock).reserved = ["inbox", 7])],
    ["nothing reserved named", (mock) => delete installation(mock).reserved],
    ["a build that is empty", (mock) => (installation(mock).build = "")],
    ["a build that is no text", (mock) => (installation(mock).build = 1)],
    ["no build", (mock) => delete installation(mock).build],
    ["another zone", (mock) => (installation(mock).zone = "Europe/Lisbon")],
    ["one answer fewer", (mock) => mock.answers.pop()],
    ["another target", (mock) => (mock.answers[1]!.asked = "/v1/nodes?limit=1")],
    ["another answer to another route", (mock) => (mock.answers[1]!.answer = { items: [] })],
    ["other chosen projects", (mock) => (mock.chosen = [])],
  ];
  assert.ok(holds(file, answered(file, 4)));
  for (const [what, change] of changes) {
    const mock = answered(file, 4);
    change(mock);
    assert.equal(holds(file, mock), false, what);
  }
  assert.equal(holds(join(tmpdir(), "a-fixture-that-is-not-there.json"), answered(file, 4)), false, "a fixture that is missing");
});

test("a test that replays a fixture reads the revision from the document of the API, and what is served and reserved and the build from the example of the mock", () => {
  const replayed = installation({ log: "cache", after: 0, chosen: null, answers: fixtures("cache", 0).filter((one) => !one.narrowed) });
  const { api } = replayed;
  assert.equal(api.revision, revision());
  assert.equal(typeof api.revision, "number");
  const example = installed();
  assert.deepEqual([replayed.serves, replayed.reserved, replayed.build], [example.serves, example.reserved, example.build]);
  const folder = mkdtempSync(join(tmpdir(), "hive-record-test-"));
  try {
    const document = join(folder, "openapi.json");
    writeFileSync(document, JSON.stringify({ info: { version: "1.12.0" } }));
    assert.equal(revision(document), 12);
    for (const version of ["1.12", "1.12.1", "v1.12.0", 12, null]) {
      writeFileSync(document, JSON.stringify({ info: { version } }));
      assert.throws(() => revision(document), /which is no <major>\.<revision>\.0/, String(version));
    }
    const example = join(folder, "installation.get.json");
    const body = { serves: ["installation", "runs"], reserved: ["inbox"], build: "$build" };
    writeFileSync(example, JSON.stringify({ answer: { status: 200, body } }));
    assert.deepEqual(installed(example), body);
    for (const [name, bad, said] of [
      ["serves", "runs", /as what the mock serves, which is no list of names/],
      ["serves", ["runs", 7], /as what the mock serves, which is no list of names/],
      ["serves", undefined, /null as what the mock serves, which is no list of names/],
      ["reserved", "inbox", /as what the mock reserves, which is no list of names/],
      ["reserved", undefined, /null as what the mock reserves, which is no list of names/],
      ["build", "", /as the build of the mock, which is no text/],
      ["build", 7, /as the build of the mock, which is no text/],
      ["build", undefined, /null as the build of the mock, which is no text/],
    ] as const) {
      writeFileSync(example, JSON.stringify({ answer: { status: 200, body: { ...body, [name]: bad } } }));
      assert.throws(() => installed(example), said, `${name} ${JSON.stringify(bad ?? null)}`);
    }
  } finally {
    rmSync(folder, { recursive: true, force: true });
  }
});
