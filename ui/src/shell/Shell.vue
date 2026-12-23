<!-- The shell: the head with the project filter, the links of the tabs that are built, the tab of
the address under its title, and a line that says how live the page is. The head always names the
choice of projects, so that a narrowed view is never taken for the whole. Where the address names a
view that is no tab ([`./views.ts`]), it stands in the place of the tab, and no link is the current one.

Accessibility: the skip link comes first, and the order of the focus is the order of reading. The
links of the tabs are links, and the current one says so to a reader (`aria-current`) and to the
eye by its weight and its bar, never by its colour alone. A change of tab moves the focus to the
title of the tab. The page has no shortcut of a single key. The status line is read out as it
changes. -->
<script setup lang="ts">
import { computed, defineAsyncComponent, nextTick, provide, ref, watch } from "vue";

import type { ProjectId } from "../api/generated.ts";
import { toProjects, toTab, write } from "./address.ts";
import { SHELL, type Shell } from "./context.ts";
import Filter from "./filter/Filter.vue";
import type { LiveState } from "./live/store.ts";
import type { Router } from "./router.ts";
import { collect, shown, type TabEntry } from "./tabs.ts";
import { collectViews, type ViewEntry, VIEWS, viewsOf } from "./views.ts";

/** Every tab that is built, found by its folder. */
const TABS = collect(import.meta.glob<{ tab: TabEntry }>("../tabs/*/tab.ts", { eager: true }));
/** Every view that is built, found by its folder. */
const BUILT = collectViews(import.meta.glob<{ view: ViewEntry }>("../*/view.ts", { eager: true }), TABS);

/** What the status line says of the live stream. */
const LIVE: Record<LiveState, string> = {
  idle: "",
  connecting: "Connecting to the live stream",
  live: "Live",
  retrying: "The live stream broke: connecting again",
  busy: "The daemon serves as many live pages as it can: waiting for a place",
  paused: "Paused while the page is hidden",
  ended: "The credential of this page has ended",
};

/** `notice`: what the status line says of the choice of projects, or nothing. */
const props = defineProps<{ shell: Shell; router: Router; notice: string }>();
provide(SHELL, props.shell);

const tabs = computed(() => shown(TABS, props.shell.installation.value.serves));
const views = computed(() => shown(BUILT, props.shell.installation.value.serves));
provide(VIEWS, viewsOf(props.router, props.shell.chosen, views));
const current = computed(() => [...tabs.value, ...views.value].find((one) => one.name === props.router.address.value.tab) ?? null);
const view = computed(() => (current.value === null ? null : defineAsyncComponent(current.value.load)));
const said = computed(() => [props.notice, LIVE[props.shell.live.state.value]].filter((text) => text !== "").join(". "));

const main = ref<HTMLElement | null>(null);
const title = ref<HTMLElement | null>(null);

// A root address, or one that names a tab that is not shown, stands for the start of the first tab
// shown.
watch(
  [tabs, current, () => props.router.address.value],
  ([list, one, address]) => {
    const first = list[0];
    if (first !== undefined && one === null) {
      props.router.go(toTab(address, first.name), true);
    }
  },
  { immediate: true },
);

// A change of tab moves the focus to its title, so that a reader hears where they are.
watch(
  () => current.value?.name,
  (now, before) => {
    if (before !== undefined && now !== undefined && now !== before) void nextTick(() => title.value?.focus());
  },
);

/** Follows the link of a tab in the page, to the start of the tab, but where the person asks for
 * another tab or window. */
function follow(event: MouseEvent, tab: TabEntry): void {
  if (event.button !== 0 || event.metaKey || event.ctrlKey || event.shiftKey || event.altKey) return;
  event.preventDefault();
  props.router.go(toTab(props.router.address.value, tab.name));
}

/** Moves the focus to the tab, and leaves the address as it is. */
function skip(event: MouseEvent): void {
  event.preventDefault();
  main.value?.focus();
}

function choose(chosen: ProjectId[] | null): void {
  props.router.go(toProjects(props.router.address.value, chosen));
}
</script>

<template>
  <a class="skip" href="#tab" @click="skip">Skip to the tab</a>
  <header class="head">
    <span class="name">Hive</span>
    <Filter :tree="shell.projects.value" :chosen="shell.chosen.value" @choose="choose" />
  </header>
  <nav class="tabs" aria-label="Tabs">
    <a
      v-for="tab in tabs"
      :key="tab.name"
      :href="write(toTab(router.address.value, tab.name))"
      :aria-current="tab === current ? 'page' : undefined"
      @click="follow($event, tab)"
      >{{ tab.title }}</a
    >
  </nav>
  <main id="tab" ref="main" tabindex="-1">
    <template v-if="current !== null">
      <h1 ref="title" class="title" tabindex="-1">{{ current.title }}</h1>
      <component :is="view" :key="current.name" />
    </template>
    <template v-else>
      <h1 class="title">Hive</h1>
      <p>The daemon serves none of the tabs of this page yet.</p>
    </template>
  </main>
  <p class="live" role="status">{{ said }}</p>
</template>
