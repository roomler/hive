// The bound of a flow (`./bound.ts`): a flow that stands ends red, with its name and the step that it
// waited for, and what it started ends too. The rules are held with a clock that the test moves, and the
// whole of it in a process of its own, whose flows (`./stood.ts`) move their timers themselves.

import assert from "node:assert/strict";
import { spawnSync } from "node:child_process";
import { dirname } from "node:path";
import { test } from "node:test";
import { fileURLToPath } from "node:url";

import { Bound, CUT_MS, CUTS, FLOW_MS, START_MS, stepsOf } from "./bound.ts";
import { Hand } from "./hand.ts";
import { counts, LOOKS, Watch } from "./watch.ts";

const never = new Promise<string>(() => undefined);

test("a flow at its bound fails in the step that it waits for, which is named, and what it started is ended", async () => {
  const hand = new Hand();
  const bound = new Bound(hand);
  const ended: string[] = [];
  bound.begins("a flow");
  bound.started("the browser", () => ended.push("the browser"));
  bound.started("the mock", () => ended.push("the mock"))();
  const tab = stepsOf("tab", { run: (_script: string) => never, close: () => Promise.resolve("closed") }, bound);
  hand.passes(FLOW_MS - 7_000);
  const waits = tab.run("the page");
  hand.passes(6_999);
  assert.equal(ended.length, 0, "the bound is not over");
  hand.passes(1);
  const why = `The flow "a flow" did not end within ${FLOW_MS / 1_000} s. It waited for tab.run("the page"), which began 7 s before. Steps that it began: 1.`;
  assert.deepEqual(hand.said, [why], "it is said before the flow ends");
  await assert.rejects(waits, { message: why });
  assert.deepEqual(ended, ["the browser"], "what the flow ended itself is left alone");
  // The flow begins nothing more, and still ends what it started.
  assert.throws(() => tab.run("again"), { message: why });
  assert.equal(await tab.close(), "closed");
  bound.started("a late browser", () => ended.push("a late browser"));
  assert.deepEqual(ended, ["the browser", "a late browser"]);
  assert.throws(() => bound.ends(), { message: why }, "whatever the flow waited for, it is red");
  hand.passes(CUT_MS);
  assert.equal(hand.ended, 0, "the flow ended by itself, and so the process goes on");
  // The step that never came is none of the next flow.
  bound.begins("the next");
  bound.goesOn();
  hand.passes(FLOW_MS);
  assert.equal(hand.said[1], `The flow "the next" did not end within ${FLOW_MS / 1_000} s. It waited for no step of the kit. The last was none. Steps that it began: 0.`);
});

test("a loop that never ends is cut at its next step, and a flow that waits for no step ends the process", async () => {
  const hand = new Hand();
  const bound = new Bound(hand);
  const page = stepsOf("tab", { looks: () => Promise.resolve(false), sent: () => [] as string[] }, bound);
  bound.begins("a loop");
  const loop = (async () => {
    while (!(await page.looks())) hand.passes(FLOW_MS / 4);
  })();
  await assert.rejects(loop, { message: `The flow "a loop" did not end within ${FLOW_MS / 1_000} s. It waited for no step of the kit. The last was tab.looks(). Steps that it began: 4.` });
  assert.throws(() => page.sent(), /a loop/, "a loop over what is known at once is cut as well");
  hand.passes(CUT_MS - 1);
  assert.equal(hand.ended, 0);
  hand.passes(1);
  assert.equal(hand.ended, 1);
  assert.deepEqual(hand.said.slice(1), ['The flow "a loop" was cut, and did not end within another 45 s.']);
});

test("each flow has the whole bound, a part of a flow has none of its own, and the last cut that is allowed ends the run", async () => {
  const hand = new Hand();
  const bound = new Bound(hand);
  for (const flow of ["one", "two"]) {
    bound.begins(flow);
    hand.passes(FLOW_MS - 1);
    await bound.step("a step", Promise.resolve());
    bound.goesOn();
    bound.ends();
  }
  bound.begins("whole");
  bound.begins("first");
  hand.passes(FLOW_MS / 2);
  bound.ends();
  bound.begins("second");
  hand.passes(FLOW_MS / 2);
  assert.throws(() => bound.ends(), /The flow "whole"/);
  assert.throws(() => bound.goesOn(), /The flow "whole"/);
  assert.throws(() => bound.ends(), /The flow "whole"/);
  bound.begins("red");
  bound.ends("red", new Error("its own words"));
  for (let cut = 2; cut <= CUTS; cut += 1) {
    assert.equal(hand.ended, 0);
    bound.begins(`flow ${cut}`);
    hand.passes(FLOW_MS);
    assert.throws(() => bound.ends(`flow ${cut}`, new Error("cut")), new RegExp(`The flow "flow ${cut}"`));
  }
  assert.equal(hand.ended, 1);
  const [red, last] = hand.said.slice(CUTS);
  assert.match(red!, /^The flow "red" was red: Error: its own words\n/, "the runner would say it after the last flow alone");
  assert.equal(last, `It is the flow number ${CUTS} that was cut in this run, which ends here.`);
  assert.equal(hand.said.length, CUTS + 2, "of a flow that was cut the reason is said once");
});

test("a start that stands is ended and tried once more, and a second one that stands fails with what is known of it", async () => {
  const hand = new Hand();
  const bound = new Bound(hand);
  bound.begins("a flow");
  /** Starts that come to `ways`, one after the other, and how many of them were begun and ended. */
  const starts = (ways: Promise<string>[]) => {
    const seen = { begun: 0, ended: 0 };
    const comes = bound.starts("the browser", () => ({ comes: ways[seen.begun++]!, end: () => `Process ${(seen.ended += 1)}.` }));
    return { seen, comes };
  };
  /** Lets every promise that is settled be seen. */
  const turn = (): Promise<void> => new Promise((done) => setImmediate(done));

  const good = starts([Promise.resolve("there")]);
  assert.equal(await good.comes, "there");
  assert.deepEqual(good.seen, { begun: 1, ended: 0 });

  const second = starts([never, Promise.resolve("there at last")]);
  hand.passes(START_MS - 1);
  await turn();
  assert.deepEqual(second.seen, { begun: 1, ended: 0 });
  hand.passes(1);
  assert.equal(await second.comes, "there at last");
  assert.deepEqual(second.seen, { begun: 2, ended: 1 });
  assert.deepEqual(hand.said.splice(0), ['In the flow "a flow", the browser stood for 30 s as it started and was ended. It is started once more. Process 1.']);

  const both = starts([never, never]);
  const fails = assert.rejects(both.comes, { message: "the browser did not start: it stood for 30 s, as it did the first time, and was ended. Process 2." });
  hand.passes(START_MS);
  await turn();
  hand.passes(START_MS);
  await fails;
  assert.deepEqual(both.seen, { begun: 2, ended: 2 });

  const refused = starts([Promise.reject(new Error("no such engine"))]);
  await assert.rejects(refused.comes, { message: "no such engine" });
  assert.deepEqual(refused.seen, { begun: 1, ended: 0 }, "what fails by itself is not tried again");
  bound.ends();

  // The bound of the flow ends a start that is under way, which is not tried again.
  bound.begins("a late start");
  hand.passes(FLOW_MS - 1);
  const cut = starts([never, never]);
  hand.passes(1);
  await assert.rejects(cut.comes, /The flow "a late start" did not end/);
  assert.deepEqual(cut.seen, { begun: 1, ended: 1 });
});

const SETUP = new URL("../setup.ts", import.meta.url).href;
const STOOD = fileURLToPath(new URL("./stood.ts", import.meta.url));

/** Runs the flows of `./stood.ts` as `just ui-ends` runs the flows, and gives how they ended. */
function flows(what: string, more: NodeJS.ProcessEnv = {}, options: string[] = []): { status: number | null; signal: NodeJS.Signals | null; said: string } {
  const { NODE_TEST_CONTEXT: _, ...env } = process.env;
  const run = spawnSync(process.execPath, [...options, "--import", SETUP, "--test", "--test-isolation=none", "--test-reporter=spec", STOOD], { env: { ...env, HIVE_STOOD: what, NO_COLOR: "1", ...more }, encoding: "utf8", timeout: 60_000, killSignal: "SIGKILL" });
  assert.equal(run.error, undefined, "it ended by itself, and so did every process that holds its output");
  return { status: run.status, signal: run.signal, said: `${run.stdout}\n${run.stderr}` };
}
/** What the bound says of each flow that is cut, at the start of a line, as the runner never writes it. */
const TELLS = /^The flow "a flow waits for the mock" did not end within 120 s\. It waited for server\.tell\("a line without an answer"\), which began \d+ s before\. Steps that it began: 2\.$/m;
const RED = /^The flow "an ordinary flow is red" was red: AssertionError.*the words of an ordinary red flow$/m;

test("in a run of flows the one that stands is red with its name and its step, its mock ends, and the next flow runs", () => {
  const { status, said } = flows("goes-on");
  assert.equal(status, 1, said);
  // The mock of the first reads nothing, so the flow ends only where the bound ended the mock.
  assert.match(said, /^✖ a flow waits for the mock /m);
  assert.match(said, TELLS);
  // Nothing of the second fails but the bound, since all that it does after is to end what it started.
  assert.match(said, /^✖ a flow waits on its own and then only closes /m);
  assert.match(said, /^✔ the flow after it /m);
});

test("a run that ends itself says why each flow was cut and why each other one was red, in each of its three ways", () => {
  const elsewhere = flows("elsewhere");
  assert.equal(elsewhere.status, 1, elsewhere.said);
  assert.match(elsewhere.said, /^The flow "a flow waits for what is no step" did not end within 120 s\. It waited for no step of the kit\. /m);
  assert.match(elsewhere.said, /^The flow "a flow waits for what is no step" was cut, and did not end within another 45 s\.$/m);
  const every = flows("every");
  assert.equal(every.status, 1, every.said);
  assert.match(every.said, /^The flow "a flow waits for the start of the mock" did not end within 120 s\. It waited for mock\("stand-in"\), which began \d+ s before\. Steps that it began: 1\.$/m);
  assert.match(every.said, /^The flow "a flow waits on its own and then only closes" did not end within 120 s\. /m);
  assert.match(every.said, new RegExp(`^It is the flow number ${CUTS} that was cut in this run, which ends here\\.$`, "m"));
  assert.doesNotMatch(every.said, /the flow after it/);
  const left = flows("left-open");
  assert.equal(left.status, 1, left.said);
  assert.match(left.said, /^The flows are over, and something that one of them left open kept their process alive for 45 s\. The kit did not see the end of: the mock of "left"\.$/m);
  for (const { said } of [elsewhere, every, left]) {
    assert.match(said, TELLS);
    assert.match(said, RED);
  }
});

test("a program that uses the servers of the kit and is no test prints nothing of the runner", () => {
  const { NODE_TEST_CONTEXT: _, ...env } = process.env;
  const servers = new URL("./servers.ts", import.meta.url).href;
  const run = spawnSync(process.execPath, ["--input-type=module", "--eval", `import ${JSON.stringify(servers)};`], { env, encoding: "utf8", timeout: 60_000 });
  assert.deepEqual([run.status, run.stdout], [0, ""], run.stderr);
});

/** A watch whose time and whose looks are in the hand of the test, and what it did. */
function watches(stops: () => void = () => undefined, says?: (what: string) => void): { watch: Watch; hand: Hand; did: string[] } {
  const hand = new Hand();
  const did: string[] = [];
  const watch = new Watch(165_000, 2_000, {
    in: (ms, act) => hand.in(ms, act),
    say(what) {
      says?.(what);
      did.push(what);
    },
    stops() {
      did.push("stops");
      stops();
    },
    kills: () => did.push("kills"),
  });
  return { watch, hand, did };
}
const STANDS = 'The flow "a flow" gave its process no turn for 165 s, so nothing else could end it. The last step that it began was tab.run("a loop"). The run ends here.';

test("the watch ends a run after so many looks without a turn, and says first why each flow before was red", (t) => {
  t.mock.timers.enable({ apis: ["setInterval"] });
  const turns = counts(LOOKS * 10);
  t.mock.timers.tick(30);
  assert.equal(turns[0], 3, "a thread that gives turns counts one in each look");

  const { watch, hand, did } = watches();
  watch.told({ flow: "a red flow", step: "none" });
  watch.told({ red: "The first was red." });
  watch.told({ red: "The second was red." });
  watch.told({ flow: "a flow", step: 'tab.run("a loop")' });
  for (let turn = 1; turn <= 3; turn += 1) {
    for (let look = 0; look < LOOKS; look += 1) assert.equal(watch.looks(turn), false, "one turn in the bound is enough");
  }
  assert.deepEqual(did, []);
  assert.equal(watch.looks(3), true);
  const said = ["The first was red.", "The second was red.", STANDS, "stops"];
  assert.deepEqual(did, said);
  hand.passes(1_999);
  assert.deepEqual(did, said, "the script has its time to hear the debugger");
  hand.passes(1);
  assert.deepEqual(did.slice(said.length), ["It is in no script, but in a call that did not come back.", "kills"]);
});

test("a bound that the watch is told holds from there on, and no look before it counts", () => {
  const { watch, did } = watches();
  watch.told({ flow: "a flow", step: 'tab.run("a loop")' });
  for (let look = 1; look < LOOKS; look += 1) assert.equal(watch.looks(0), false);
  watch.told({ still: 500 });
  for (let look = 1; look < LOOKS; look += 1) assert.equal(watch.looks(0), false, "the whole of the new bound is left");
  assert.equal(watch.looks(0), true);
  assert.deepEqual(did, [STANDS.replace("165 s", "0.5 s"), "stops"]);
});

test("a watch that cannot stop the script, or cannot say so, ends the process all the same", () => {
  const { watch, hand, did } = watches(() => {
    throw new Error("no debugger");
  });
  watch.told({ flow: "a flow", step: 'tab.run("a loop")' });
  for (let look = 0; look < LOOKS; look += 1) watch.looks(0);
  hand.passes(2_000);
  assert.deepEqual(did, [STANDS, "stops", "The watch could not stop its script: Error: no debugger", "kills"], "and does so once");

  const mute = watches(undefined, () => {
    throw new Error("nobody reads");
  });
  assert.throws(() => {
    for (let look = 0; look < LOOKS; look += 1) mute.watch.looks(0);
  }, /nobody reads/);
  assert.deepEqual(mute.did, ["kills"]);
});

// The one test here that waits for real time (docs/testing.md): the watch is a second thread, and what it
// stops the first one with is the debugger of Node, and neither has a clock that a test could move. The flow
// gives the watch its half second (`still`) once it has begun the step that never answers. So no step before
// that one is held to it, however slow the machine is: in `loops` the start of the stand-in alone gives the
// process no turn for a whole second. A script has the whole time to hear the debugger, which the test does
// not wait for, and a call of the system, which never hears it, none.
test("a flow that gives its process no turn is ended by the watch, with its name, its last step and where it is", () => {
  const STILL = /^The flow "a flow gives no turn" gave its process no turn for 0\.5 s, so nothing else could end it\. The last step that it began was server\.tell\("a line without an answer"\)\. The run ends here\.$/m;
  const loops = flows("loops", { HIVE_HEARS_MS: "30000" });
  assert.equal(loops.status, 1, loops.said);
  assert.match(loops.said, RED);
  assert.match(loops.said, STILL);
  assert.match(loops.said, /^    at loops \(.*stood\.ts:\d+:\d+\)$/m);
  assert.doesNotMatch(loops.said, /^It is in no script/m, "the script ended the process");
  // The mock reads nothing and the program never ends. Both hold the output of errors, so this comes once
  // they were ended too. Windows ends them with the process, also where it has no `taskkill`.
  for (const more of process.platform === "win32" ? [{}, { PATH: dirname(STOOD) }] : [{}]) {
    const blocks = flows("blocks", { HIVE_HEARS_MS: "0", ...more });
    assert.deepEqual([blocks.status, blocks.signal], process.platform === "win32" ? [1, null] : [null, "SIGKILL"], blocks.said);
    assert.match(blocks.said, RED);
    assert.match(blocks.said, STILL);
    assert.match(blocks.said, /^It is in no script, but in a call that did not come back\.$/m);
    if (process.platform !== "win32") assert.match(blocks.said, /^It had started the process \d+: \S+ .* -e setInterval/m);
  }
});

test("flows under a debugger have neither a bound nor a watch", () => {
  const { status, said } = flows("held", {}, ["--inspect=127.0.0.1:0"]);
  assert.equal(status, 0, said);
  assert.match(said, /^✔ a flow is held longer than its bound /m);
});
