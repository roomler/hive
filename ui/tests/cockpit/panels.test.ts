// The component layer of the panels: the page of the Cockpit drawn on the server from the answers
// that the mock gave for the sample runs at their checkpoints (`fixtures/`), whole and narrowed, at
// the time of those answers, which the page shows until the daemon's time reaches its next whole
// minute, and from views of the test's own for each empty state, an unknown cost, the windows of
// D16 and the caches of D19, and held to its stored output. The stored output is the HTML with a
// line for each block, so that a person reads what each panel says, and every figure in it was
// compared by hand with the answer that it came from.

import assert from "node:assert/strict";
import { after, before, test } from "node:test";

import { defineComponent, h } from "vue";

import { Api } from "../../src/api/client.ts";
import type { LimitView } from "../../src/api/generated.ts";
import { all } from "../../src/shell/live/marks.ts";
import { load, type Loaded } from "../../src/tabs/cockpit/load.ts";
import { pageOf } from "../../src/tabs/cockpit/model/page.ts";
import type { CockpitPage } from "../../src/tabs/cockpit/model/rows.ts";
import type { CockpitPart } from "../../src/tabs/cockpit/parts.ts";
import { chosen, checkpoints, fixtures, replay, SAMPLES } from "../kit/record.ts";
import { Renderer } from "../kit/render.ts";

const ZONE = "UTC";
const PAGE = "/src/tabs/cockpit/Page.vue";

let renderer: Renderer;
before(async () => {
  renderer = await Renderer.start();
});
after(async () => {
  await renderer.close();
});

/** The HTML of a component with a line for each block, for a person to read. */
function lines(html: string): string {
  return html
    .replace(/<!--[[\]]?-->/g, "")
    .replace(/<(section|h2|h3|p|ol|li|article|table|caption|thead|tbody|tr|dl|dt|dd|div)\b/g, "\n<$1")
    .trim();
}

/** Stored as it reads, a line for each line. */
const asText = { serializers: [(value: unknown) => String(value)] };

async function loaded(log: string, after: number, narrowed: boolean, opened = true): Promise<Loaded> {
  const recorded = fixtures(log, after);
  const ended = recorded.find((one) => one.narrowed === narrowed && one.asked.includes("ended=true"))?.answer as
    | { items: { run: { id: string } }[] }
    | undefined;
  return load(
    new Api(replay(recorded, narrowed), { token: () => "a-credential-of-the-test" }),
    { chosen: narrowed ? chosen(log, after) : null, zone: ZONE, opened: new Set(opened ? (ended?.items ?? []).map((view) => view.run.id) : []) },
    all(),
    null,
    () => 0,
  );
}

async function draw(page: CockpitPage, parts: CockpitPart[] = [], zone: string | null = null): Promise<string> {
  return lines(await renderer.render(PAGE, { page, parts, cursor: "the-cursor-of-the-load", zone }));
}

for (const { log } of SAMPLES) {
  for (const at of checkpoints(log)) {
    for (const narrowed of [false, true]) {
      test(`${log} after ${at} events${narrowed ? ", narrowed to its project" : ""}`, async (t) => {
        const load = await loaded(log, at, narrowed);
        const projects = narrowed ? `projects: ${load.projects.items.find((view) => view.project.id === load.narrowed?.[0])?.path}` : "projects: all";
        t.assert.snapshot(await draw(pageOf(load, { now: Date.parse(load.at), zone: ZONE, projects })), asText);
      });
    }
  }
}

test("the tab draws no h1, which the shell draws, and each panel heads itself with an h2", async () => {
  for (const { log } of SAMPLES) {
    for (const at of checkpoints(log)) {
      const load = await loaded(log, at, true);
      const html = await draw(pageOf(load, { now: Date.parse(load.at), zone: ZONE, projects: "projects: one" }));
      const headings = [...html.matchAll(/<h([1-6])\b/g)].map((found) => Number(found[1]));
      assert.ok(!headings.includes(1), `${log} after ${at}: an h1`);
      assert.equal(headings.filter((level) => level === 2).length, 5, `${log} after ${at}: one h2 for each panel`);
      assert.ok(headings.every((level, index) => index === 0 || level <= (headings[index - 1] ?? 0) + 1), `${log} after ${at}: a level skipped`);
    }
  }
});

test("an installation where nothing has run shows one sentence in the place of the panels", async (t) => {
  const load = await loaded("ep-8-plan", 0, false);
  t.assert.snapshot(await draw(pageOf(load, { now: Date.parse(load.at), zone: ZONE, projects: "projects: all" })), asText);
});

test("each panel says that it is empty where it has nothing to show", async (t) => {
  const load = await loaded("ep-8-plan", 0, true);
  const page = pageOf(load, { now: Date.parse(load.at), zone: ZONE, projects: "projects: media" });
  t.assert.snapshot(await draw(page), asText);
});

test("an ended run that is not opened shows a button that opens it", async (t) => {
  const load = await loaded("nightly-import", 127, false, false);
  const html = await draw(pageOf(load, { now: Date.parse(load.at), zone: ZONE, projects: "projects: all" }));
  t.assert.snapshot(html.split("\n").filter((line) => line.includes("runs") || line.startsWith("<article") || line.startsWith("<h3")).join("\n"), asText);
});

test("an unknown cost, the windows of D16 and the caches of D19 read as they mean", async (t) => {
  const load = structuredClone(await loaded("export-214", 4332, true));
  const run = load.live.items[0]!;
  run.cost = { money: 18_399_997, unpriced: 2 };
  load.accounts.items[0]!.narrowed_today = { money: 0, unpriced: 1 };
  load.costs.day.rows[0]!.amounts.cost = { money: 18_399_997, unpriced: 2 };
  load.costs.day.total.cost = { money: 18_399_997, unpriced: 2 };
  const limit = load.accounts.items[3]!.limits[0]!;
  const window = (change: Partial<LimitView>): LimitView => ({ ...limit, ...change });
  load.accounts.items[3]!.limits = [
    window({ used_now: 800_000, burn_per_hour: 90_000, used_up_at: "2030-01-04T22:54:00.000Z" }),
    window({ used_now: 1_000_000, used_up_at: "2030-01-04T21:40:00.000Z" }),
    window({ used_now: 300_000, limit: { ...limit.limit, window: { kind: "weekly" }, resets_at: null } }),
  ];
  const tree = load.trees.get(run.run.id)!.item;
  const sessions = tree.sessions;
  // The session that the coordinator is in now, by its name, which no making of the logs moves.
  const current = tree.agents.find((view) => view.agent.name === "coordinator")?.current ?? null;
  const coordinator = sessions.findIndex((session) => session.session.id === current);
  assert.ok(current !== null && coordinator !== -1, "the tree holds the coordinator's session");
  sessions[coordinator] = {
    ...sessions[coordinator]!,
    cache: { warm: true, lifetime: 3_600_000, cold_at: "2030-01-04T22:52:00.000Z", cold_start: { money: 4_100_000, unpriced: 0 } },
  };
  const html = await draw(pageOf(load, { now: Date.parse(load.at), zone: ZONE, projects: "projects: shop-backend" }));
  t.assert.snapshot(html, asText);
});

test("Runs counts a quiet run apart and says when it went quiet, when it closes and the time left", async () => {
  const load = structuredClone(await loaded("export-214", 4332, false));
  const run = load.live.items[0]!;
  load.live.items = [
    { ...run, run: { ...run.run, id: "a-quiet-run", name: "session-a" }, needs_you: 0, quiet_since: "2030-01-04T21:54:00.000Z", closes_at: "2030-01-04T22:54:00.000Z" },
    run,
  ];
  const page = pageOf(load, { now: Date.parse("2030-01-04T22:14:00.000Z"), zone: ZONE, projects: "projects: all" });
  const html = (await draw(page)).split("\n");
  assert.ok(html.some((line) => line.includes('<h2 id="runs-title">Runs (1 live, 1 quiet)</h2>')), "the count of the quiet runs stands apart");
  const quiet = html.findIndex((line) => line.includes('data-id="a-quiet-run"'));
  assert.ok(quiet > html.findIndex((line) => line.includes(`data-id="${run.run.id}"`)), "the quiet run stands after the run that runs");
  assert.match(html[quiet] ?? "", /class="run quiet"/);
  assert.ok(
    html.slice(quiet).some((line) => line.includes('<span class="state">quiet since 21:54, closes 22:54, in 40m</span>')),
    "the state of the quiet run, with the time left to its close",
  );
});

test("a list that the API cut says so: the count says + and the foot says that there are more", async (t) => {
  const load = structuredClone(await loaded("export-214", 4332, false));
  load.needs.next = "page-2";
  load.live.next = "page-2";
  const page = pageOf(load, { now: Date.parse(load.at), zone: ZONE, projects: "projects: all" });
  const html = await draw({ ...page, more: { ...page.more, ended: true } });
  t.assert.snapshot(html.split("\n").filter((line) => /<h2|class="more"/.test(line)).join("\n"), asText);
});

test("Runs with no run, where the API cut the list of the runs that ended today, says that none is live and that more ended", async (t) => {
  const load = await loaded("ep-8-plan", 0, true);
  const page = pageOf(load, { now: Date.parse(load.at), zone: ZONE, projects: "projects: media" });
  const html = (await draw({ ...page, more: { ...page.more, ended: true } })).split("\n");
  const from = html.findIndex((line) => line.includes('aria-labelledby="runs-title"'));
  const to = html.findIndex((line, index) => index > from && line.startsWith("<section"));
  assert.ok(from !== -1 && to !== -1, "the page draws Runs and a panel after it");
  t.assert.snapshot(html.slice(from, to).join("\n"), asText);
});

test("a part of another block stands beside each row of its panel and at its foot", async (t) => {
  const load = await loaded("export-214", 4332, false);
  const beside = defineComponent({ props: { id: { type: String, required: true } }, setup: (props) => () => h("button", { type: "button" }, `Answer ${props.id.slice(0, 8)}`) });
  const foot = defineComponent({ setup: () => () => h("p", "A part at the foot") });
  const parts: CockpitPart[] = [
    { name: "actions", panel: "needs", place: "row", component: beside },
    { name: "launch", panel: "needs", place: "foot", component: foot },
  ];
  const html = await draw(pageOf(load, { now: Date.parse(load.at), zone: ZONE, projects: "projects: all" }), parts);
  t.assert.snapshot(html.split("\n").filter((line) => /needs|Answer|A part/.test(line)).join("\n"), asText);
});

test("times are written in UTC where the browser does not know the zone of the installation, and the head says so", async (t) => {
  const load = await loaded("export-214", 4332, false);
  const html = await draw(pageOf(load, { now: Date.parse(load.at), zone: ZONE, projects: "projects: all" }), [], "Nowhere/Invented");
  t.assert.snapshot(html.split("\n").filter((line) => line.includes("summary")).join("\n"), asText);
});
