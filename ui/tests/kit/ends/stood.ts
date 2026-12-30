// Flows that stand, for the test of their bound (`./bound.test.ts`), which runs this file in a process
// of its own with the timers in the hand of the test: a flow moves them on once it stands. The mock is
// its stand-in, and no browser runs. `HIVE_STOOD` says which flows run: `goes-on`, `elsewhere`, `every`
// or `left-open`.

import assert from "node:assert/strict";
import { createServer } from "node:net";
import { mock as made, test } from "node:test";
import { fileURLToPath } from "node:url";

import { CUT_MS, FLOW_MS } from "./bound.ts";
import { mock, type Parts } from "./servers.ts";

const STAND_IN = fileURLToPath(new URL("./mock-stand-in.ts", import.meta.url));
const parts = (...changed: string[]): Parts => ({
  command: () => [process.execPath, STAND_IN, ...changed],
  preview: async (_port, _api, letGo) => {
    await letGo();
    return { close: () => Promise.resolve() };
  },
});

const what = process.env.HIVE_STOOD;
made.timers.enable({ apis: ["setTimeout"] });
/** Moves the timers on once whoever calls this waits. */
const passes = (ms: number): void => void setImmediate(() => made.timers.tick(ms));

/** The mock reads nothing, so that neither the line is answered nor `stop` ends it. */
async function tells(): Promise<void> {
  const server = await mock("stand-in", parts("--deaf"));
  try {
    passes(FLOW_MS);
    await server.tell!("a line without an answer");
  } finally {
    await server.stop();
  }
}

/** The mock never says where it listens. */
async function starts(): Promise<void> {
  passes(FLOW_MS);
  await mock("stand-in", parts("--silent"));
}

/** The flow waits for what is no step of the kit, and then only ends what it started. */
async function closes(): Promise<void> {
  const server = await mock("stand-in", parts());
  await new Promise<void>((done) => {
    setImmediate(() => {
      made.timers.tick(FLOW_MS);
      done();
    });
  });
  await server.stop();
}

if (what !== "goes-on") {
  test("an ordinary flow is red", () => assert.fail("the words of an ordinary red flow"));
}
test("a flow waits for the mock", tells);

if (what === "every") test("a flow waits for the start of the mock", starts);
if (what === "goes-on" || what === "every") test("a flow waits on its own and then only closes", closes);

test("the flow after it", async () => {
  const server = await mock("stand-in", parts());
  await server.release!(1);
  await server.stop();
});

if (what === "elsewhere") {
  test("a flow waits for what is no step", async () => {
    // The tick that cuts the flow arms the next timer, so the second tick comes in a turn of its own.
    setImmediate(() => {
      made.timers.tick(FLOW_MS);
      passes(CUT_MS);
    });
    await new Promise<never>(() => undefined);
  });
}

if (what === "left-open") {
  test("a flow leaves a listener and a mock open", async () => {
    await new Promise<void>((done) => createServer().listen(0, "127.0.0.1", done));
    await mock("left", parts());
    // Long after the last flow is over.
    setInterval(() => made.timers.tick(CUT_MS), 50);
  });
}
