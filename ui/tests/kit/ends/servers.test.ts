// The servers of the flows keep the port that they chose: it is held while the mock starts, so a
// mock that tries that port first takes another; where another listener takes it before the preview
// binds it, the mock is stopped and begins again on a new port, and after `TRIES` ports so taken it
// fails with a sentence that names the last. A mock that ends before it says anything fails the
// server with its sentence, and is stopped with its home removed. The program of the mock is stood
// in by `mock-stand-in.ts` and the preview by a listener that lets the port go and binds as Vite does
// with `strictPort`, so the test runs where no mock is built and no browser is. Whether a mock is
// stopped is asked of its process and never of its port, which any program may have once it is free.

import assert from "node:assert/strict";
import type { ChildProcess } from "node:child_process";
import { subscribe, unsubscribe } from "node:diagnostics_channel";
import { existsSync, mkdtempSync, readFileSync, rmSync } from "node:fs";
import { createServer, type Server as Listener } from "node:net";
import { tmpdir } from "node:os";
import { join } from "node:path";
import { test } from "node:test";
import { fileURLToPath } from "node:url";

import { mock, type Parts, takenEveryTime, TRIES } from "./servers.ts";

const STAND_IN = fileURLToPath(new URL("./mock-stand-in.ts", import.meta.url));

/** A listener on `port` of the loopback. */
async function listen(port: number): Promise<Listener> {
  const listener = createServer((socket) => socket.destroy());
  await new Promise<void>((done, fail) => {
    listener.once("error", fail);
    listener.listen(port, "127.0.0.1", done);
  });
  return listener;
}

function shut(listener: Listener): Promise<void> {
  return new Promise<void>((done) => listener.close(() => done()));
}

/** Whether `child` has ended, as the system told this process, which started it. */
function ended(child: ChildProcess): boolean {
  return child.exitCode !== null || child.signalCode !== null;
}

/** Whether the process `pid` still runs. */
function alive(pid: number): boolean {
  try {
    process.kill(pid, 0);
    return true;
  } catch (error) {
    return (error as NodeJS.ErrnoException).code === "EPERM";
  }
}

/** A try of the mock that came as far as the preview: the port of the preview, the address of the
 * mock and its process. */
interface Try {
  port: number;
  api: string;
  child: ChildProcess;
}

/** The parts of the mock with the stand-in program, given `modes` before the arguments of the mock,
 * and a preview that lets the port go, after which another listener takes the chosen port on each of
 * the first `taken` tries. Each try holds the very process of its mock, which Node names on its
 * channel `child_process` as it is started. */
function standIns(taken: number, modes: string[] = []): { parts: Parts; tries: Try[]; end(): Promise<void> } {
  const tries: Try[] = [];
  const started: ChildProcess[] = [];
  const onStart = (message: unknown): void => void started.push((message as { process: ChildProcess }).process);
  subscribe("child_process", onStart);
  const held: Listener[] = [];
  const parts: Parts = {
    command: () => [process.execPath, STAND_IN, ...modes],
    async preview(port, api, letGo) {
      tries.push({ port, api, child: started.at(-1)! });
      await letGo();
      if (tries.length <= taken) held.push(await listen(port));
      const server = await listen(port).catch((error: unknown) => {
        throw (error as NodeJS.ErrnoException).code === "EADDRINUSE" ? new Error(`Port ${port} is already in use`) : error;
      });
      held.push(server);
      return { close: () => shut(server) };
    },
  };
  const end = async (): Promise<void> => {
    unsubscribe("child_process", onStart);
    await Promise.all(held.map(shut));
  };
  return { parts, tries, end };
}

test("a port that another listener takes before the preview binds it makes the mock begin again on a new port", async () => {
  const { parts, tries, end } = standIns(1);
  try {
    const server = await mock("stand-in", parts);
    try {
      assert.equal(tries.length, 2);
      assert.notEqual(tries[1]!.port, tries[0]!.port);
      assert.equal(server.origin, `http://127.0.0.1:${tries[1]!.port}`);
      assert.equal(ended(tries[0]!.child), true, "the mock of the first try is stopped");
      assert.equal(ended(tries[1]!.child), false, "the mock of the second try runs");
      await server.release?.(3);
    } finally {
      await server.stop();
    }
    assert.equal(ended(tries[1]!.child), true, "the mock is stopped with the server");
  } finally {
    await end();
  }
});

test("where another listener takes every port that it chooses, the mock fails after its tries with a sentence that names the port", async () => {
  const { parts, tries, end } = standIns(Number.POSITIVE_INFINITY);
  try {
    await assert.rejects(mock("stand-in", parts), (error: Error) => {
      assert.equal(tries.length, TRIES);
      assert.equal(error.message, takenEveryTime(tries.at(-1)!.port));
      assert.match(error.message, new RegExp(`port ${tries.at(-1)!.port} `));
      return true;
    });
    for (const { child } of tries) assert.equal(ended(child), true, "every mock that it started is stopped");
  } finally {
    await end();
  }
});

test("the port of the preview is held while the mock starts, so a mock that tries that port first takes another and the first try succeeds", async () => {
  const { parts, tries, end } = standIns(0, ["--origin-first"]);
  try {
    const server = await mock("stand-in", parts);
    try {
      assert.equal(tries.length, 1);
      assert.equal(server.origin, `http://127.0.0.1:${tries[0]!.port}`);
      assert.notEqual(new URL(tries[0]!.api).port, String(tries[0]!.port));
    } finally {
      await server.stop();
    }
  } finally {
    await end();
  }
});

test("a flow gives the mock arguments of its own and the lines of its input, and fails where the mock does not say that it did as told", async () => {
  const { parts, end } = standIns(0);
  try {
    const server = await mock("stand-in", parts, ["--transcripts", "7"]);
    try {
      await server.release?.(3);
      await server.tell?.("append 2");
    } finally {
      await server.stop();
    }
    const without = await mock("stand-in", parts);
    try {
      await assert.rejects(without.tell!("append 2"), { message: 'the mock said "no conversation" to append 2' });
    } finally {
      await without.stop();
    }
  } finally {
    await end();
  }
});

test("a mock that ends before it says anything fails the server with its sentence, and is stopped with its home removed", async () => {
  const told = mkdtempSync(join(tmpdir(), "hive-ends-told-"));
  const file = join(told, "told.json");
  const { parts, tries, end } = standIns(0, ["--end-at-once", file]);
  try {
    await assert.rejects(mock("stand-in", parts), { message: "the mock ended its output" });
    assert.equal(tries.length, 0, "no preview is started");
    const { home, pid } = JSON.parse(readFileSync(file, "utf8")) as { home: string; pid: number };
    assert.equal(existsSync(home), false, "the home is removed");
    assert.equal(alive(pid), false, "the program of the mock has ended");
  } finally {
    await end();
    rmSync(told, { recursive: true, force: true });
  }
});
