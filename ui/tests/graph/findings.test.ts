// The findings of a run on the cards that they concern, from answers of the view of the findings
// made in the test: two runs, `r1` with its agents `a1` and `a2` and `r9` of another project, each
// with findings of detectors shown and not shown. The names are invented.

import assert from "node:assert/strict";
import { after, before, test } from "node:test";

import type { FindingView, FindingViewPage } from "../../src/api/generated.ts";
import { countOf, countWords, FINDINGS_MOST, findingsOf, loadFindings, measure, wordsOf } from "../../src/tabs/graph/model/findings.ts";
import { Renderer } from "../kit/render.ts";
import { answering } from "./answers.ts";

const FINDINGS = "/src/tabs/graph/parts/Findings.vue";

/** A finding made in the test. */
function finding(event: string, run: string, agent: string | null, made: Partial<FindingView> = {}): FindingView {
  return {
    event,
    at: "2026-03-02T11:00:00Z",
    run,
    project: run === "r1" ? "p1" : "p9",
    detector: "cost.retries",
    about: "cost",
    agent,
    session: null,
    subject: null,
    numbers: [{ name: "cost", value: { kind: "money", money: 4_100_000 } }],
    rests_on: 3,
    statement: `the sentence of ${event}`,
    shown: true,
    ...made,
  };
}

/** The findings that the server knows, newest first, of both runs. */
const KNOWN: FindingView[] = [
  finding("e6", "r1", "a2", { detector: "time.waiting", about: "time", numbers: [{ name: "waiting", value: { kind: "duration", duration: 3_720_000 } }], rests_on: 1 }),
  finding("e5", "r9", "a1"),
  finding("e4", "r1", "a1", { shown: false, statement: "a finding of a detector not shown" }),
  finding("e3", "r1", null, { about: "structure", numbers: [], rests_on: 0 }),
  finding("e2", "r1", "gone", { subject: "shell-tool" }),
  finding("e1", "r1", "a1"),
];

/** The answer of the view of the findings, narrowed by its `run` as the server narrows it. */
function page(target: string, cursor: string): FindingViewPage | undefined {
  const url = new URL(target, "http://the-page.invalid");
  if (url.pathname !== "/v1/findings") return undefined;
  const run = url.searchParams.get("run");
  return { at: "2026-03-02T11:00:30Z", cursor, items: KNOWN.filter((one) => run === null || one.run === run), narrowed: null, next: null };
}

const AGENTS = new Set(["a1", "a2"]);

let renderer: Renderer;
before(async () => {
  renderer = await Renderer.start();
});
after(async () => {
  await renderer.close();
});

test("the page asks the findings of its run alone, as many as one answer gives", async () => {
  const { api, asked } = answering(page);
  const answer = await loadFindings(api, "r1");
  assert.deepEqual(asked, [`/v1/findings?run=r1&limit=${FINDINGS_MOST}`]);
  assert.equal(FINDINGS_MOST, 1_000);
  const findings = findingsOf("r1", answer, AGENTS);
  assert.equal(findings.others, 0, "the server gave the findings of the run asked alone");
  assert.deepEqual([...findings.byCard.values()].flat().map((one) => one.id).sort(), ["e1", "e2", "e3", "e4", "e6"]);
});

test("a finding stands on the card of the agent that it names, and else on the run card", () => {
  const findings = findingsOf("r1", page("/v1/findings?run=r1", "c1")!, AGENTS);
  assert.deepEqual(findings.byCard.get("a1")?.map((one) => one.id), ["e4", "e1"], "newest first");
  assert.deepEqual(findings.byCard.get("a2")?.map((one) => one.id), ["e6"]);
  assert.deepEqual(findings.byCard.get("r1")?.map((one) => one.id), ["e3", "e2"], "about the run, and about an agent that the tree does not hold");
  assert.equal(findings.more, false);
});

test("a finding of another run in an answer stands on no card, and is counted", () => {
  const findings = findingsOf("r1", page("/v1/findings", "c1")!, AGENTS);
  assert.equal(findings.others, 1);
  assert.ok([...findings.byCard.values()].flat().every((one) => one.id !== "e5"));
  assert.equal(findingsOf("r1", { ...page("/v1/findings?run=r1", "c1")!, next: "t2" }, AGENTS).more, true);
});

test("a card counts the findings whose detector is shown, and keeps the others", () => {
  const findings = findingsOf("r1", page("/v1/findings?run=r1", "c1")!, AGENTS);
  assert.equal(countOf(findings, "a1"), 1);
  assert.equal(findings.byCard.get("a1")?.length, 2);
  assert.equal(countOf(findings, "a2"), 1);
  assert.equal(countOf(findings, "r1"), 2);
  assert.equal(countOf(findings, "a9"), 0);
  assert.equal(countOf(null, "a1"), 0);
  assert.deepEqual([0, 1, 2].map(countWords), ["", "1 finding", "2 findings"], "a card that shows none says no count");
});

test("the numbers of a finding are written in the shell's words by their unit, and what it rests on", () => {
  assert.equal(measure({ kind: "money", money: 4_100_000 }), "$4.10");
  assert.equal(measure({ kind: "duration", duration: 3_720_000 }), "1h02m");
  assert.equal(measure({ kind: "tokens", tokens: 12_000 }), "12000 tokens");
  assert.equal(measure({ kind: "count", count: 7 }), "7");
  assert.equal(measure({ kind: "share", share: 460_000 }), "46%");
  const [e6, , , e3, e2] = KNOWN.map(wordsOf);
  assert.deepEqual([e6!.numbers, e6!.restsOn, e6!.about, e6!.detector], [["waiting 1h02m"], "rests on 1 event", "time", "time.waiting"]);
  assert.deepEqual([e3!.numbers, e3!.restsOn], [[], ""], "no event counted says nothing");
  assert.equal(e2!.restsOn, "rests on 3 events");
  assert.equal(e2!.subject, "shell-tool");
  assert.equal(e3!.subject, null);
});

test("a card's findings say their sentences, and those of detectors not shown stand apart in a disclosure", async () => {
  const findings = findingsOf("r1", page("/v1/findings?run=r1", "c1")!, AGENTS);
  const html = await renderer.render(FINDINGS, { findings: findings.byCard.get("a1")!, more: false });
  const [open, closed] = html.split("<details");
  assert.match(open!, /the sentence of e1/);
  assert.doesNotMatch(open!, /a finding of a detector not shown/);
  assert.match(closed!, /<summary[^>]*>1 finding of detectors that are not shown<\/summary>/);
  assert.match(closed!, /a finding of a detector not shown/);
  assert.match(open!, /\$4\.10/);
  assert.match(open!, /rests on 3 events/);
  assert.doesNotMatch(html, /More findings/);
  const run = await renderer.render(FINDINGS, { findings: findings.byCard.get("r1")!, more: true });
  assert.match(run, /<span class="word"[^>]*title="shell-tool"[^>]*>shell-tool<\/span>/);
  assert.doesNotMatch(run, /<details/);
  assert.match(run, /More findings are about this run than the page asked\./);
  const none = await renderer.render(FINDINGS, { findings: [], more: false });
  assert.match(none, /No finding is shown for this card\./);
});
