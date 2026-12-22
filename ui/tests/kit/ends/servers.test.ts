// The servers of the flows keep the port that they chose: it is held while the mock starts, so a
// mock that tries that port first takes another; where another listener takes it before the preview
// binds it, the mock is stopped and begins again on a new port, and after `TRIES` ports so taken it
// fails with a sentence that names the last. A mock that ends before it says anything fails the
// server with its sentence, and is stopped with its home removed. The program of the mock is stood
// in by `mock-stand-in.ts` and the preview by a listener that lets the port go and binds as Vite does
// with `strictPort`, so the test runs where no mock is built and no browser is.

import assert from "node:assert/strict";
import { existsSync, mkdtempSync, readFileSync, rmSync } from "node:fs";
import { connect, createServer, type Server as Listener } from "node:net";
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

/** Whether something listens on the port of `url`. */
function answers(url: string): Promise<boolean> {
  const { hostname, port } = new URL(url);
  return new Promise<boolean>((done) => {
    const socket = connect(Number(port), hostname);
    socket.once("connect", () => {
      socket.destroy();
      done(true);
    });
    socket.once("error", () => done(false));
  });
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

/** The parts of the mock with the stand-in program, given `modes` before the arguments of the mock,
 * and a preview that lets the port go, after which another listener takes the chosen port on each of
 * the first `taken` tries. */
function standIns(taken: number, modes: string[] = []): { parts: Parts; tries: { port: number; api: string }[]; end(): Promise<void> } {
  const tries: { port: number; api: string }[] = [];
  const held: Listener[] = [];
  const parts: Parts = {
    command: () => [process.execPath, STAND_IN, ...modes],
    async preview(port, api, letGo) {
      tries.push({ port, api });
      await letGo();
      if (tries.length <= taken) held.push(await listen(port));
      const server = await listen(port).catch((error: unknown) => {
        throw (error as NodeJS.ErrnoException).code === "EADDRINUSE" ? new Error(`Port ${port} is already in use`) : error;
      });
      held.push(server);
      return { close: () => shut(server) };
    },
  };
  return { parts, tries, end: async () => void (await Promise.all(held.map(shut))) };
}

test("a port that another listener takes before the preview binds it makes the mock begin again on a new port", async () => {
  const { parts, tries, end } = standIns(1);
  try {
    const server = await mock("stand-in", parts);
    try {
      assert.equal(tries.length, 2);
      assert.notEqual(tries[1]!.port, tries[0]!.port);
      assert.equal(server.origin, `http://127.0.0.1:${tries[1]!.port}`);
      assert.equal(await answers(tries[0]!.api), false, "the mock of the first try is stopped");
      await server.release?.(3);
    } finally {
      await server.stop();
    }
    assert.equal(await answers(tries[1]!.api), false, "the mock is stopped with the server");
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
    for (const { api } of tries) assert.equal(await answers(api), false, "every mock that it started is stopped");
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
