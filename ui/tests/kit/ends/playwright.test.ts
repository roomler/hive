// The launch of a browser where it stands (`./playwright.ts`), with a context of the test in the place
// of the library's, and a program of Node in the place of a browser that says nothing. No browser runs,
// and the test moves the clock.

import assert from "node:assert/strict";
import { type ChildProcess, spawn } from "node:child_process";
import { once } from "node:events";
import { existsSync } from "node:fs";
import { test } from "node:test";

import type { BrowserContext } from "playwright-core";

import { Bound, FLOW_MS, START_MS } from "./bound.ts";
import { Hand } from "./hand.ts";
import { launchWith } from "./playwright.ts";

const ORIGIN = "http://127.0.0.1:1";
const nothing = (): Promise<void> => Promise.resolve();

/** A context whose page never comes to an address, and which closes once the test says so. */
function context() {
  const page = {
    on: () => undefined,
    addInitScript: nothing,
    route: nothing,
    setContent: nothing,
    keyboard: { press: nothing },
    evaluate: () => Promise.resolve(true),
    close: nothing,
    goto: () => new Promise<never>(() => undefined),
  };
  const seen = { closes: 0, closed: (): void => undefined };
  const closing = new Promise<void>((done) => (seen.closed = done));
  const given = { setDefaultTimeout: () => undefined, newPage: () => Promise.resolve(page), pages: () => [page], close: () => ((seen.closes += 1), closing) };
  return { given: given as unknown as BrowserContext, seen };
}

/** Whether the folder `path` goes, which the kit removes once what held it has ended. */
async function goes(path: string): Promise<boolean> {
  for (let looks = 0; looks < 5_000 && existsSync(path); looks += 1) await new Promise((done) => setImmediate(done));
  return !existsSync(path);
}

/** A program that starts another and says so, and neither of which ends. Both hold the output. */
const TREE = `
const { spawn } = require("node:child_process");
spawn(process.execPath, ["-e", "console.log('up'); setInterval(() => undefined, 1e6)"], { stdio: ["ignore", "inherit", "ignore"], windowsHide: true });
setInterval(() => undefined, 1e6);
`;

test("a browser that stands as it starts is ended with every process that it started, and is started once more", async () => {
  const hand = new Hand();
  const of = new Bound(hand);
  of.begins("a flow");
  const { given, seen } = context();
  const profiles: string[] = [];
  let child: ChildProcess | undefined;
  let up: () => void = () => undefined;
  const stands = new Promise<void>((done) => (up = done));
  const launched = launchWith("chromium", {
    of,
    async open(_engine, profile) {
      profiles.push(profile);
      if (profiles.length > 1) return given;
      child = spawn(process.execPath, ["-e", TREE, profile], { detached: process.platform !== "win32", stdio: ["ignore", "pipe", "ignore"], windowsHide: true });
      child.stdout!.once("data", up);
      // The output closes once every process that holds it has ended.
      await once(child, "close");
      throw new Error("the browser closed");
    },
  });
  await stands;
  hand.passes(START_MS);
  const browser = await launched;
  assert.equal(hand.said.length, 1);
  assert.match(hand.said[0]!, /^In the flow "a flow", the browser chromium stood for 30 s as it started and was ended\. It is started once more\. Its process was \d+/);
  assert.ok(hand.said[0]!.includes(`Its process was ${child!.pid}`));
  assert.equal(profiles.length, 2);
  assert.notEqual(profiles[0], profiles[1], "the second has a profile of its own");
  assert.ok(await goes(profiles[0]!), "both processes of the first ended, and its profile is gone");
  seen.closed();
  await browser.close();
  assert.ok(!existsSync(profiles[1]!));
  of.ends();
});

test("at the bound of a flow the step of its tab fails and its browser is closed, once with the closing of the flow", async () => {
  const hand = new Hand();
  const of = new Bound(hand);
  of.begins("a flow");
  const { given, seen } = context();
  let profile = "";
  const browser = await launchWith("firefox", { of, open: (_engine, on) => ((profile = on), Promise.resolve(given)) });
  const tab = await browser.tab(ORIGIN);
  const goto = assert.rejects(tab.goto("/ui/cockpit"), /It waited for tab\.goto\("\/ui\/cockpit"\), which began 120 s before\. Steps that it began: 3\.$/);
  hand.passes(FLOW_MS);
  await goto;
  assert.equal(seen.closes, 1, "the bound closes it");
  const closing = browser.close();
  assert.equal(seen.closes, 1, "the flow waits for the same closing");
  assert.ok(existsSync(profile));
  seen.closed();
  await closing;
  assert.ok(!existsSync(profile));
  assert.throws(() => of.ends(), /The flow "a flow"/);
});

test("a browser that comes after its flow was cut is closed, and is none of the next flow", async () => {
  const hand = new Hand();
  const of = new Bound(hand);
  of.begins("a flow");
  hand.passes(FLOW_MS - 1);
  const { given, seen } = context();
  let profile = "";
  let come: (late: BrowserContext) => void = () => undefined;
  let asked: () => void = () => undefined;
  const opens = new Promise<void>((done) => (asked = done));
  const launched = launchWith("webkit", {
    of,
    open(_engine, on) {
      profile = on;
      asked();
      return new Promise<BrowserContext>((done) => (come = done));
    },
  });
  await opens;
  const fails = assert.rejects(launched, /It waited for launch\("webkit"\)/);
  hand.passes(1);
  await fails;
  assert.throws(() => of.ends());
  of.begins("the next");
  seen.closed();
  come(given);
  assert.ok(await goes(profile), "its profile is gone");
  assert.equal(seen.closes, 1);
  assert.deepEqual(hand.said.slice(1), [], "it was not started again");
  of.ends();
});
