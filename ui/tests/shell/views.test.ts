// The views that are no tab: found by their folders, shown only where the daemon serves what they
// need, opened with a way back that the entry of the history keeps, and never the address.

import assert from "node:assert/strict";
import { test } from "node:test";

import { ref } from "vue";

import type { ProjectId, Resource } from "../../src/api/generated.ts";
import { read, write } from "../../src/shell/address.ts";
import { type Place, router } from "../../src/shell/router.ts";
import { shown, type TabEntry } from "../../src/shell/tabs.ts";
import { collectViews, type ViewEntry, viewsOf } from "../../src/shell/views.ts";

const never = () => Promise.reject(new Error("not drawn in this test"));
const TABS: TabEntry[] = [{ name: "cockpit", title: "Cockpit", order: 1, needs: ["runs"], load: never }];

function entry(name: string, needs: Resource[] = []): ViewEntry {
  return { name, title: name, needs, load: never };
}

/** The entries of a history of the test's own, each with its address and its data, and the page over it. */
function page(url: string, data: unknown = null) {
  const entries = [{ url, data }];
  let at = 0;
  const moves = new Set<() => void>();
  const place: Place = {
    get location() {
      const [pathname = "", search] = entries[at]!.url.split("?");
      return { pathname, search: search === undefined ? "" : `?${search}` };
    },
    history: {
      get state() {
        return structuredClone(entries[at]!.data);
      },
      pushState(data, _unused, url) {
        entries.splice(at + 1, entries.length, { url, data: structuredClone(data) });
        at += 1;
      },
      replaceState(data, _unused, url) {
        entries[at] = { url, data: structuredClone(data) };
      },
    },
    onMove(run) {
      moves.add(run);
      return () => moves.delete(run);
    },
  };
  const go = (by: number): void => {
    at += by;
    for (const run of moves) run();
  };
  const chosen = ref<ProjectId[] | null>(null);
  const routed = router(place);
  return { routed, chosen, views: viewsOf(routed, chosen, ref([entry("talk")])), go, here: () => write(routed.address.value), reloaded: () => page(entries[at]!.url, entries[at]!.data) };
}

test("a view is found by its folder, and one of another name or of the name of a tab is a mistake of a build", () => {
  assert.deepEqual(collectViews({ "../talk/view.ts": { view: entry("talk") } }, TABS).map((view) => view.name), ["talk"]);
  assert.throws(() => collectViews({ "../talk/view.ts": { view: entry("words") } }, TABS), /is named words/);
  assert.throws(() => collectViews({ "../cockpit/view.ts": { view: entry("cockpit") } }, TABS), /a tab and a view are named cockpit/);
});

test("a view is shown only where the daemon serves every resource that it needs", () => {
  const views = [entry("talk", ["transcripts"])];
  assert.deepEqual(shown(views, ["runs"]), []);
  assert.deepEqual(shown(views, ["runs", "transcripts"]), views);
  const { views: ways } = page("/ui/cockpit");
  assert.equal(ways.shows("talk"), true);
  assert.equal(ways.shows("other"), false, "a view that is not shown is no way");
});

test("a view leads back to the place that it was opened from, also after a reload, and its address does not say it", () => {
  const one = page("/ui/graph/r1/a1?project=p1");
  one.chosen.value = ["p1"];
  assert.equal(one.views.address("talk", ["s 1"]), "/ui/talk/s%201?project=p1");
  one.views.open("talk", ["s 1"]);
  assert.equal(one.here(), "/ui/talk/s%201?project=p1");
  assert.equal(one.views.back.value, "/ui/graph/r1/a1?project=p1");
  const again = one.reloaded();
  again.chosen.value = ["p1"];
  assert.equal(again.views.back.value, "/ui/graph/r1/a1?project=p1", "the entry keeps it");
  again.views.goBack();
  assert.equal(again.here(), "/ui/graph/r1/a1?project=p1");
  assert.equal(again.views.back.value, null, "a tab has no way back of its own");
});

test("the way back holds the projects as they are chosen now", () => {
  const one = page("/ui/cockpit?project=p1");
  one.chosen.value = ["p1"];
  one.views.open("talk", ["s1"]);
  one.routed.go({ ...one.routed.address.value, projects: null });
  one.chosen.value = null;
  assert.equal(one.views.back.value, "/ui/cockpit");
});

test("a view that was opened from another leads back through it, and the moves of the browser keep each way", () => {
  const one = page("/ui/cockpit");
  one.views.open("talk", ["s1"]);
  one.views.open("talk", ["s1", "a2"]);
  assert.equal(one.views.back.value, "/ui/talk/s1");
  one.views.goBack();
  assert.deepEqual([one.here(), one.views.back.value], ["/ui/talk/s1", "/ui/cockpit"]);
  one.go(-1);
  assert.deepEqual([one.here(), one.views.back.value], ["/ui/talk/s1/a2", "/ui/talk/s1"]);
  one.go(-2);
  assert.deepEqual([one.here(), one.views.back.value], ["/ui/cockpit", null]);
});

test("a view that a link of another page opened leads to the start, and what the data of an entry holds is read as addresses of the page alone", () => {
  const linked = page("/ui/talk/s1");
  assert.equal(linked.views.back.value, null);
  linked.views.goBack();
  assert.deepEqual(linked.routed.address.value, read("/ui/", ""));
  for (const data of [7, "x", { trail: 1 }, { trail: ["https:/elsewhere", 5, "/v1/runs"] }]) assert.equal(page("/ui/talk/s1", data).views.back.value, null, JSON.stringify(data));
});
