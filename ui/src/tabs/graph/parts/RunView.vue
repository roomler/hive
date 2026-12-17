<!-- One run of the graph as one load gave it, with the card that the address names open. A run
outside the chosen projects is not drawn: the tab says so, and offers the same run with every
project. Until the canvas draws the tree of cards, the run stands as its name and its state, and its
agents as a list in the order of the tree, each of which opens its card. -->
<script setup lang="ts">
import { computed } from "vue";

import { write } from "../../../shell/address.ts";
import { runState } from "../../../shell/words.ts";
import type { RunLoaded } from "../load.ts";

const props = defineProps<{ loaded: RunLoaded; card: string | null }>();
const emit = defineEmits<{ open: [card: string | null] }>();

const view = computed(() => props.loaded.tree.item.run);
const state = computed(() => runState(view.value));
const everyProject = computed(() => write({ tab: "graph", projects: null, within: [view.value.run.id] }));
const openAgent = computed(() => props.loaded.tree.item.agents.find((agent) => agent.agent.id === props.card) ?? null);
</script>

<template>
  <p v-if="loaded.outside" class="outside">
    The run {{ view.run.name }} lies outside the chosen projects, and is not drawn.
    <a :href="everyProject">Show it with every project</a>
  </p>
  <section v-else class="run" :data-id="view.run.id" :aria-labelledby="`run-${view.run.id}`">
    <h2 :id="`run-${view.run.id}`">{{ view.run.name }} <span class="state">{{ state.words }}</span></h2>
    <p v-if="loaded.failed.length > 0" class="problem">The cards of {{ loaded.failed.join(", ") }} did not load.</p>
    <ol class="agents">
      <li v-for="agent in loaded.tree.item.agents" :key="agent.agent.id" :data-id="agent.agent.id">
        <button type="button" :aria-pressed="agent.agent.id === card" @click="emit('open', agent.agent.id === card ? null : agent.agent.id)">{{ agent.agent.name }}</button>
      </li>
    </ol>
    <p v-if="loaded.tree.item.agents.length === 0" class="empty">No agent has started in this run yet.</p>
    <section v-if="openAgent !== null && loaded.inside !== null" class="inside" :aria-label="`Inside ${openAgent.agent.name}`">
      <p>{{ openAgent.agent.name }}: {{ loaded.inside.uses.item.tools.length }} tools used, {{ loaded.inside.events.items.length }} compactions and loaded skills.</p>
    </section>
  </section>
</template>
