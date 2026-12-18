<!-- The list of runs to pick from, where the address names no run: the live runs, then the runs
that ended, newest first, a page at a time. Each run is a link to its address in the graph, which
the tab follows within the page; where it stands is said in words, its times in the zone of the
installation. -->
<script setup lang="ts">
import { computed } from "vue";

import type { ProjectId, RunView } from "../../../api/generated.ts";
import { write } from "../../../shell/address.ts";
import { runState } from "../../../shell/words.ts";
import type { RunsLoaded } from "../load.ts";

const props = defineProps<{ runs: RunsLoaded; chosen: ProjectId[] | null; zone: string }>();
const emit = defineEmits<{ pick: [run: string]; more: [] }>();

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

/** Follows a link within the page, unless the person asks for another window. */
function pick(event: MouseEvent, run: string): void {
  if (event.button !== 0 || event.ctrlKey || event.metaKey || event.shiftKey || event.altKey) return;
  event.preventDefault();
  emit("pick", run);
}
</script>

<template>
  <section class="picker" aria-labelledby="picker-live">
    <h2 id="picker-live">Live runs</h2>
    <ul v-if="live.length > 0">
      <li v-for="run in live" :key="run.id" :data-id="run.id">
        <a :href="run.href" @click="pick($event, run.id)">{{ run.name }}</a> <span>{{ run.project }}</span> <span class="state">{{ run.state }}</span>
      </li>
    </ul>
    <p v-else class="empty">No run is live.</p>
    <p v-if="runs.live.next != null" class="more">More runs are live than this list holds.</p>
    <h2>Ended runs</h2>
    <ul v-if="ended.length > 0">
      <li v-for="run in ended" :key="run.id" :data-id="run.id">
        <a :href="run.href" @click="pick($event, run.id)">{{ run.name }}</a> <span>{{ run.project }}</span> <span class="state">{{ run.state }}</span>
      </li>
    </ul>
    <p v-else class="empty">No run has ended.</p>
    <button v-if="runs.more" type="button" @click="emit('more')">More ended runs</button>
  </section>
</template>
