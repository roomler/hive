// The routes that the page asks and no flow of the Cockpit holds, against the server of the flows:
// the mock, and the daemon from the join with B14 (`../kit/ends/servers.ts`). The client of the
// page asks each by its id (`../../src/api/routes.ts`), with the credential that a code of an
// opening gave, through the origin of the page, and each answer is the one that the oracle's own
// request of the same target gives. These are the routes that stand in `ROUTES` for the graph of
// B18 before it is built: the uses of every agent of a run, the events of a run, narrowed to kinds
// and read page by page after a cursor, and the findings about a run. No browser runs here: the client is the page's, and
// `fetch` is the one of the process.

import assert from "node:assert/strict";
import { readFileSync } from "node:fs";
import { join } from "node:path";
import { test } from "node:test";
import { fileURLToPath } from "node:url";

import { Api } from "../../src/api/client.ts";
import { server } from "../kit/ends/servers.ts";

/** The golden log with the most agents, whose agents each used a tool, and whose run compacted a
 * session. */
const LOG = "ep-7";

/** The kinds that the graph of B18 is to read inside a card. */
const INSIDE = ["session.compacted", "skill.loaded"];

/** The last checkpoint of a golden log, by `after`. */
function last(log: string): number {
  const views = JSON.parse(readFileSync(join(fileURLToPath(new URL("../../..", import.meta.url)), "crates", "hive-testkit", "logs", log, "views.json"), "utf8")) as {
    checkpoints: { after: number }[];
  };
  return views.checkpoints.at(-1)!.after;
}

test("the server answers the routes of the graph, agents.uses, events.list and findings.list, as the client of the page asks them", async () => {
  const running = await server(LOG);
  try {
    await running.release?.(last(LOG));
    let token: string | null = null;
    const api = new Api((target, init) => fetch(`${running.origin}${target}`, init), { token: () => token });
    token = await api.open(await running.code());
    const run = (await api.get("runs.list")).items[0]?.run.id;
    assert.ok(run !== undefined, `${LOG} holds a run`);

    const tree = await api.get("runs.tree", { values: { run } });
    for (const view of tree.item.agents) {
      const uses = await api.get("agents.uses", { values: { agent: view.agent.id } });
      assert.deepEqual(uses, await running.ask(`/v1/agents/${encodeURIComponent(view.agent.id)}/uses`), `the uses of ${view.agent.name}`);
      assert.ok(uses.item.tools.length > 0, `${view.agent.name} used a tool`);
    }

    const inside = await api.get("events.list", { query: { run, kind: INSIDE, limit: 1_000 } });
    assert.deepEqual(inside, await running.ask(`/v1/events?run=${run}&kind=${INSIDE.join(",")}&limit=1000`));
    const kinds = inside.items.map((item) => (item.state === "read" ? item.event.kind : item.state));
    assert.ok(kinds.length > 0 && kinds.every((kind) => INSIDE.includes(kind)), `the events of the kinds asked alone: ${kinds.join(" ")}`);

    const first = await api.get("events.list", { query: { run, limit: 100 } });
    assert.deepEqual(first, await running.ask(`/v1/events?run=${run}&limit=100`));
    assert.ok(first.items.length === 100 && first.next != null, "the run holds more events than a page of a hundred");
    const after = first.next;
    const second = await api.get("events.list", { query: { run, after, limit: 100 } });
    assert.deepEqual(second, await running.ask(`/v1/events?run=${run}&after=${encodeURIComponent(after)}&limit=100`));
    assert.notDeepEqual(second.items[0], first.items[0], "the page after the cursor goes on from it");

    const findings = await api.get("findings.list", { query: { run } });
    assert.deepEqual(findings, await running.ask(`/v1/findings?run=${run}`));
    assert.ok(findings.items.every((finding) => finding.run === run), "the findings about the run asked alone");
  } finally {
    await running.stop();
  }
});
