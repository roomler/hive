// The rule by which the recorder of the fixtures and the servers of the flows find the program of the
// mock, so that both run the mock that one build made. Cargo is stood in by the test, so the tests
// run where no cargo is.

import assert from "node:assert/strict";
import { join } from "node:path";
import { test } from "node:test";
import { fileURLToPath } from "node:url";

import { METADATA, mockProgram, type Ran, type Run } from "./record.ts";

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
