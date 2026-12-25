<!-- The list of runs to pick from, where the address names no run: the live runs, then the runs
that ended, newest first, a page at a time. The empty runs, in which nothing was asked, are left out:
the foot says how many, with a button that shows them too, and once they are shown it says so to a reader
of the screen as well. A button that leaves with the focus in it gives the focus to the heading of what it
brought, and never to the top of the page. Each run is a link to its address in the graph, which
the tab follows within the page; where it stands is said in words, its times in the zone of the
installation. -->
<script setup lang="ts">
import { computed, nextTick, ref, watch } from "vue";

import type { ProjectId, RunView } from "../../../api/generated.ts";
import { write } from "../../../shell/address.ts";
import { runState } from "../../../shell/words.ts";
import type { RunsLoaded } from "../load.ts";

const props = defineProps<{ runs: RunsLoaded; chosen: ProjectId[] | null; zone: string; whole: boolean }>();
const emit = defineEmits<{ pick: [run: string]; more: []; whole: [] }>();

/** A run of the list as the picker shows it. */
interface Picked {
  id: string;
  name: string;
  project: string;
  state: string;
  href: string;
}

function picked(view: RunView): Picked {
  return {
    id: view.run.id,
    name: view.run.name,
    project: view.project_path,
    state: runState(view, props.zone).words,
    href: write({ tab: "graph", projects: props.chosen, within: [view.run.id] }),
  };
}

const live = computed(() => props.runs.live.items.map(picked));
const ended = computed(() => props.runs.ended.items.map(picked));
/** What it says of the empty runs that were left out. */
const empty = computed(() => (props.runs.empty === 1 ? "1 run in which nothing was asked is left out." : `${props.runs.empty} runs in which nothing was asked are left out.`));

const top = ref<HTMLElement | null>(null);
const below = ref<HTMLElement | null>(null);
const moreButton = ref<HTMLElement | null>(null);
const wholeButton = ref<HTMLElement | null>(null);

/** Called before the list is drawn again: where `button` holds the focus and leaves with that, the
 * focus goes to `heading`. The tests that mount the list draw it without a document. */
function keepsFocus(button: HTMLElement | null, heading: HTMLElement | null): void {
  if (button === null || heading === null || button.ownerDocument?.activeElement !== button) return;
  void nextTick(() => {
    if (button.isConnected) return;
    heading.tabIndex = -1;
    heading.focus();
  });
}
// The empty runs come into both lists, and more ended runs into the second alone.
watch(
  () => props.runs,
  () => {
    keepsFocus(wholeButton.value, top.value);
    keepsFocus(moreButton.value, below.value);
  },
);

/** Follows a link within the page, unless the person asks for another window. */
function pick(event: MouseEvent, run: string): void {
  if (event.button !== 0 || event.ctrlKey || event.metaKey || event.shiftKey || event.altKey) return;
  event.preventDefault();
  emit("pick", run);
}
</script>

<template>
  <section class="picker" aria-labelledby="picker-live">
    <h2 id="picker-live" ref="top">Live runs</h2>
    <ul v-if="live.length > 0">
      <li v-for="run in live" :key="run.id" :data-id="run.id">
        <a :href="run.href" @click="pick($event, run.id)">{{ run.name }}</a> <span>{{ run.project }}</span> <span class="state">{{ run.state }}</span>
      </li>
    </ul>
    <p v-else class="empty">{{ runs.live.left_out ? "No live run to show." : "No run is live." }}</p>
    <p v-if="runs.live.next != null" class="more">More runs are live than this list holds.</p>
    <h2 ref="below">Ended runs</h2>
    <ul v-if="ended.length > 0">
      <li v-for="run in ended" :key="run.id" :data-id="run.id">
        <a :href="run.href" @click="pick($event, run.id)">{{ run.name }}</a> <span>{{ run.project }}</span> <span class="state">{{ run.state }}</span>
      </li>
    </ul>
    <p v-else class="empty">{{ runs.ended.left_out ? "No ended run to show." : "No run has ended." }}</p>
    <button v-if="runs.more" ref="moreButton" type="button" @click="emit('more')">More ended runs</button>
    <p v-if="runs.empty > 0" class="more">{{ empty }} <button ref="wholeButton" type="button" @click="emit('whole')">Show them too</button></p>
    <p class="more" role="status">{{ whole ? "The runs in which nothing was asked are shown too." : "" }}</p>
  </section>
</template>
