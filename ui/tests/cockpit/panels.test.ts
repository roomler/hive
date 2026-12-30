// The component layer of the panels: the page of the Cockpit drawn on the server from the answers
// that the mock gave for the sample runs at their checkpoints (`fixtures/`), whole and narrowed, at
// the time of those answers, which the page shows until the daemon's time reaches its next whole
// minute, and from views of the test's own for each empty state, an unknown cost, the windows of
// D16 and the caches of D19, and held to its stored output. The stored output is the HTML with a
// line for each block, so that a person reads what each panel says, and every figure in it was
// compared by hand with the answer that it came from.

import assert from "node:assert/strict";
import { existsSync, mkdirSync, mkdtempSync, readdirSync, rmSync, writeFileSync } from "node:fs";
import { tmpdir } from "node:os";
import { join } from "node:path";
import { after, before, test } from "node:test";

import { defineComponent, h, ref } from "vue";

import { Api } from "../../src/api/client.ts";
import type { LimitView } from "../../src/api/generated.ts";
import { all } from "../../src/shell/live/marks.ts";
import { load, type Loaded } from "../../src/tabs/cockpit/load.ts";
import { agentsOf, pageOf } from "../../src/tabs/cockpit/model/page.ts";
import type { CockpitPage } from "../../src/tabs/cockpit/model/rows.ts";
import type { CockpitPart } from "../../src/tabs/cockpit/parts.ts";
import { mount } from "../kit/mount.ts";
import { chosen, checkpoints, fixtures, replay, SAMPLES } from "../kit/record.ts";
import { Renderer, UI } from "../kit/render.ts";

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
    { chosen: narrowed ? chosen(log, after) : null, zone: ZONE, inbox: true, opened: new Set(opened ? (ended?.items ?? []).map((view) => view.run.id) : []) },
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

test("Runs says how many empty runs the two lists left out and how they are seen, and nothing where they left out none", async () => {
  const load = structuredClone(await loaded("export-214", 4332, false));
  const said = async (live: number, ended: number): Promise<string[]> => {
    load.live.left_out = live;
    load.ended.left_out = ended;
    const html = await draw(pageOf(load, { now: Date.parse(load.at), zone: ZONE, projects: "projects: all" }));
    return [...html.matchAll(/<p class="more"[^>]*>([^<]*nothing was asked[^<]*)<\/p>/g)].map((found) => found[1]!);
  };
  assert.deepEqual(await said(0, 0), []);
  assert.deepEqual(await said(0, 1), ["1 run in which nothing was asked is left out here: hive runs --empty shows them too."]);
  assert.deepEqual(await said(12, 269), ["281 runs in which nothing was asked are left out here: hive runs --empty shows them too."]);
  load.ended.next = "the-next-page";
  assert.equal((await said(12, 269)).length, 1, "beside a list that the API cut as well");
});

test("Runs with nothing but empty runs says how many, and neither that none is live nor that none ended", async () => {
  const load = structuredClone(await loaded("ep-8-plan", 0, false));
  assert.deepEqual([load.live.items.length, load.ended.items.length], [0, 0], "the log holds no run there");
  load.live.left_out = 1;
  load.ended.left_out = 2;
  const html = await draw(pageOf(load, { now: Date.parse(load.at), zone: ZONE, projects: "projects: all" }));
  assert.match(html, /No run to show\./);
  assert.match(html, /3 runs in which nothing was asked are left out here/);
  assert.doesNotMatch(html, /No run is live/);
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

test("a folder gives one part or several, in the order of the names of the folders and then of the list, and no two parts share a name", async () => {
  // The module is loaded through Vite, whose glob import finds the folders.
  const { collect } = await renderer.module<typeof import("../../src/tabs/cockpit/parts.ts")>("/src/tabs/cockpit/parts.ts");
  const nothing = defineComponent({ setup: () => () => null });
  const part = (name: string, panel: CockpitPart["panel"], place: CockpitPart["place"]): CockpitPart => ({ name, panel, place, component: nothing });
  const launch = { part: part("launch", "runs", "foot") };
  const found = collect({
    "./launch/part.ts": launch,
    "./actions/part.ts": { part: [part("actions/runs", "runs", "agent"), part("actions/needs", "needs", "row")] },
  });
  assert.deepEqual(found.map((one) => one.name), ["actions/runs", "actions/needs", "launch"], "the list keeps its own order");
  for (const name of ["launch", "launch/needs", "actionsful", "actions/"]) {
    assert.throws(() => collect({ "./launch/part.ts": launch, "./actions/part.ts": { part: [part(name, "needs", "row")] } }), new RegExp(`the part of ./actions/part.ts is named ${name}`));
  }
  assert.throws(() => collect({ "./actions/part.ts": { part: [part("actions", "runs", "agent"), part("actions", "needs", "row")] } }), /two parts are named actions/);
});

test("a part stands beside an agent with a live session of its own, given that session, and beside no other agent", async () => {
  const load = await loaded("export-214", 4332, false);
  // Two nodes, so that a part is told on which one the session runs.
  const [home] = load.nodes.items;
  load.nodes.items.push({ ...home!, node: "019af000-0000-7000-8000-000000000002", name: null, home: false });
  const page = pageOf(load, { now: Date.parse(load.at), zone: ZONE, projects: "projects: all" });
  const beside = defineComponent({
    props: { id: String, number: Number, name: String, run: String, node: String },
    setup: (props) => () => h("button", { type: "button", "aria-label": `Stop #${props.number} ${props.name}`, title: `${props.run} on ${props.node}` }, `Stop ${props.id}`),
  });
  const reads = defineComponent({
    props: { id: String, name: String, ended: String },
    setup: (props) => () => h("em", `${props.name} ${props.id} ${props.ended ?? "lives"}`),
  });
  const said = (text: string): CockpitPart["component"] => defineComponent({ setup: () => () => h("i", text) });
  const html = await draw(page, [
    { name: "actions/agents", panel: "runs", place: "agent", component: beside },
    { name: "conversation", panel: "runs", place: "agent", ended: true, component: reads },
    { name: "actions/runs", panel: "runs", place: "row", component: said("beside a run") },
    { name: "launch", panel: "runs", place: "foot", component: said("at the foot") },
  ]);
  const trees = [...load.trees.values()].map((tree) => tree.item);
  const live = trees.flatMap((tree) =>
    tree.agents
      .filter((view) => view.agent.hosting === "own_session")
      .map((view) => tree.sessions.find((one) => one.session.id === view.current))
      .filter((session) => session !== undefined && session.state !== "ended")
      .map((session) => session!.session.id),
  );
  const agents = trees.flatMap((tree) => tree.agents);
  assert.ok(live.length > 0 && live.length < agents.length, "the checkpoint holds an agent with a live session and one with none");
  // Every button counts, whatever it was given: one beside another agent would be given no session.
  assert.deepEqual([...html.matchAll(/<button[^>]*>Stop ([^<]*)</g)].map((match) => match[1]), live);
  const rows = page.runs.flatMap((run) => run.agents ?? []);
  // A part that says so stands beside an agent whose last session ended as well, and is told when.
  const read = rows.filter((row) => row.session !== null || row.last !== null).map((row) => `${row.name} ${row.session ?? row.last!.session} ${row.last?.ended ?? "lives"}`);
  assert.deepEqual([...html.matchAll(/<em[^>]*>([^<]*)</g)].map((match) => match[1]), read);
  assert.ok(read.length > live.length, "the checkpoint holds an agent whose last session ended");
  assert.deepEqual(
    [...html.matchAll(/aria-label="(Stop [^"]*)"/g)].map((match) => match[1]),
    live.map((id) => rows.find((row) => row.session === id)!).map((row) => `Stop #${row.number} ${row.name}`),
    "a part names the agent as its row does",
  );
  assert.deepEqual(new Set([...html.matchAll(/title="([^"]*)"/g)].map((match) => match[1])), new Set(["shop-backend/export-214 on laptop"]), "and its run and its node");
  for (const cell of html.matchAll(/<td class="parts"[^>]*>(.*)<\/td>/g)) assert.doesNotMatch(cell[1]!, /beside a run|at the foot/, "a part of another place stands beside no agent");
  assert.equal(html.split("beside a run").length - 1, page.runs.length);
  assert.equal(html.split("at the foot").length - 1, 1);
  assert.equal(html.split('<td class="parts"').length - 1, agents.length, "every row has the cell, so the columns stand");
  assert.equal(html.split(">Actions</th>").length - 1, trees.length);

  // A worker inside its parent's session has none of its own, whatever the tree names for it.
  const tree = trees.find((one) => one.agents.some((view) => view.agent.hosting !== "own_session"))!;
  const session = tree.sessions.find((one) => one.state !== "ended")!;
  const named = { ...tree, agents: tree.agents.map((view) => (view.agent.hosting === "own_session" ? view : { ...view, current: session.session.id })) };
  const hosted = agentsOf(named, load, { now: Date.parse(load.at), zone: ZONE, projects: "projects: all" }, 0);
  for (const [at, view] of named.agents.entries()) {
    if (view.agent.hosting !== "own_session") assert.deepEqual([hosted[at]!.session, hosted[at]!.last], [null, null], view.agent.name);
  }
});

test("times are written in UTC where the browser does not know the zone of the installation, and the head says so", async (t) => {
  const load = await loaded("export-214", 4332, false);
  const html = await draw(pageOf(load, { now: Date.parse(load.at), zone: ZONE, projects: "projects: all" }), [], "Nowhere/Invented");
  t.assert.snapshot(html.split("\n").filter((line) => line.includes("summary")).join("\n"), asText);
});

test("a part beside an agent stands for one session: where the agent goes on in another, the question of the last is closed and a fresh part stands", async () => {
  const load = await loaded("export-214", 4332, false);
  const page = pageOf(load, { now: Date.parse(load.at), zone: ZONE, projects: "projects: all" });
  const agent = page.runs.flatMap((run) => run.agents ?? []).find((row) => row.session !== null)!;
  const first = agent.session!;
  const second = first.replace(/.$/, (last) => (last === "0" ? "1" : "0"));
  /** The page in which that agent holds `session`. */
  const holding = (session: string): CockpitPage => ({
    ...page,
    runs: page.runs.map((run) => ({ ...run, agents: run.agents?.map((row) => (row.id === agent.id ? { ...row, session } : row)) ?? null })),
  });
  // A part that asks before it acts, as a stop does, and reads its session as it acts.
  const stopped: string[] = [];
  const asks = defineComponent({
    props: { id: { type: String, required: true }, number: Number, name: String },
    setup(props) {
      const asking = ref(false);
      return () =>
        asking.value
          ? h("button", { onClick: () => stopped.push(props.id) }, `Stop ${props.id} now`)
          : h("button", { onClick: () => (asking.value = true) }, `Stop ${props.id}`);
    },
  });
  const drawn = await mount(PAGE, { page: holding(first), parts: [{ name: "actions", panel: "runs", place: "agent", component: asks }], cursor: "a", zone: null });
  try {
    await drawn.click(`Stop ${first}`);
    assert.ok(drawn.buttons().includes(`Stop ${first} now`), "the part asks about the session");
    await drawn.update({ page: { ...holding(first), today: page.today }, cursor: "b" });
    assert.ok(drawn.buttons().includes(`Stop ${first} now`), "a page drawn again for the same session leaves the question");
    await drawn.update({ page: holding(second), cursor: "c" });
    const buttons = drawn.buttons();
    assert.ok(buttons.includes(`Stop ${second}`), "a fresh part stands for the session that the agent holds now");
    assert.deepEqual(buttons.filter((text) => text.endsWith("now") || text.includes(first)), [], "nothing is asked of either session");
    assert.deepEqual(stopped, []);
  } finally {
    await drawn.close();
  }
});

test("a panel marks each part and nothing beside it, so the flows of the Cockpit leave out the parts alone", async () => {
  const part = defineComponent({ setup: () => () => h("i", "a part") });
  const places = [
    ...(["needs", "runs", "limits", "cache"] as const).map((panel) => ({ panel, place: "row" as const })),
    { panel: "runs" as const, place: "agent" as const },
    ...(["needs", "runs", "limits", "spend", "cache"] as const).map((panel) => ({ panel, place: "foot" as const })),
  ];
  const parts = places.map(({ panel, place }): CockpitPart => ({ name: `actions/${panel}-${place}`, panel, place, component: part }));
  const marked = new Set<string>();
  let nothing = 0;
  for (const { log } of SAMPLES) {
    for (const at of checkpoints(log)) {
      const load = await loaded(log, at, false);
      const page = pageOf(load, { now: Date.parse(load.at), zone: ZONE, projects: "projects: all" });
      const html = await draw(page, parts);
      for (const [, name] of html.matchAll(/data-part="([^"]+)"/g)) marked.add(name!);
      if (page.nothing) {
        assert.deepEqual([...html.matchAll(/data-part="([^"]+)"/g)].map(([, name]) => name), ["actions/runs-foot"], "where nothing ran, the foot of Runs alone stands under the sentence");
        nothing += 1;
      }
      const without = html
        .replace(/<i data-part="[^"]+"[^>]*>a part<\/i>/g, "")
        .replace(/<td class="parts" data-part(="")?><\/td>/g, "")
        .replace(/<th scope="col" data-part(="")?>Actions<\/th>/g, "");
      const plain = await draw(page);
      assert.doesNotMatch(plain, /data-part/, "a page with no part marks nothing");
      assert.equal(without, plain, `${log} after ${at}: without what is marked, the page is the one that no part stands on`);
    }
  }
  assert.deepEqual([...marked].sort(), parts.map((one) => one.name).sort(), "every part is drawn and marked at some checkpoint");
  assert.ok(nothing > 0, "a sample run begins with nothing");
});

/** The folders of the Cockpit in `ui` whose part no browser flow of its own holds. */
function unheld(ui: string): string[] {
  const cockpit = join(ui, "src", "tabs", "cockpit");
  const held = (folder: string): boolean => {
    const ends = join(ui, "tests", folder, "ends");
    return existsSync(ends) && readdirSync(ends).some((file) => file.endsWith(".ends.ts"));
  };
  return readdirSync(cockpit).filter((folder) => existsSync(join(cockpit, folder, "part.ts")) && !held(folder));
}

test("each folder of a part has browser flows of its own, since the flows of the Cockpit leave its parts out", (t) => {
  assert.deepEqual(unheld(UI), [], "a part stands on the page and no flow holds it: write ui/tests/<folder>/ends/<folder>.ends.ts");

  const ui = mkdtempSync(join(tmpdir(), "hive-parts-"));
  t.after(() => rmSync(ui, { recursive: true, force: true }));
  const file = (...path: string[]): void => {
    mkdirSync(join(ui, ...path.slice(0, -1)), { recursive: true });
    writeFileSync(join(ui, ...path), "");
  };
  file("src", "tabs", "cockpit", "model", "page.ts");
  file("src", "tabs", "cockpit", "actions", "part.ts");
  file("src", "tabs", "cockpit", "launch", "part.ts");
  file("tests", "actions", "ends", "actions.ends.ts");
  file("tests", "launch", "launch.test.ts");
  assert.deepEqual(unheld(ui), ["launch"]);
});
