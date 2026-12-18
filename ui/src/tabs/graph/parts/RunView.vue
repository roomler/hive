<!-- One run of the graph as one load gave it, with the card that the address names open. A run
outside the chosen projects is not drawn: the tab says so, and offers the same run with every
project. Else the run is drawn on the canvas as a tree of cards (`../canvas/Canvas.vue`), laid out
at the width of the canvas divided by its zoom (`../layout/layout.ts`), with the folds of the run
kept for the life of the page (`../model/folds.ts`). The run card and each agent card say the words of
`../model/card.ts`; a card of another kind says its own words. -->
<script setup lang="ts">
import { computed, ref } from "vue";

import { write } from "../../../shell/address.ts";
import { runState } from "../../../shell/words.ts";
import Canvas from "../canvas/Canvas.vue";
import type { CardEntry } from "../canvas/keys.ts";
import { fit, layoutWidth, offered, type Zoom } from "../canvas/view.ts";
import { layout } from "../layout/layout.ts";
import type { RunLoaded } from "../load.ts";
import { agentCardOf, type Names, runCardOf } from "../model/card.ts";
import { folds } from "../model/folds.ts";
import { shown, treeOf } from "../model/tree.ts";
import AgentCard from "./AgentCard.vue";
import Inside from "./Inside.vue";
import NameCard from "./NameCard.vue";
import RunCard from "./RunCard.vue";

const props = defineProps<{ loaded: RunLoaded; card: string | null }>();
const emit = defineEmits<{ open: [card: string | null] }>();

const view = computed(() => props.loaded.tree.item.run);
const state = computed(() => runState(view.value));
const everyProject = computed(() => write({ tab: "graph", projects: null, within: [view.value.run.id] }));
const openAgent = computed(() => props.loaded.tree.item.agents.find((agent) => agent.agent.id === props.card) ?? null);

/** The size of the canvas, as it last said it, and a size to lay out in before it has said one. */
const width = ref(1024);
const height = ref(640);
const zoom = ref<Zoom>(1);
const focus = ref<string | null>(null);
/** No find matches a card until the find is built. */
const matched: ReadonlySet<string> = new Set();
/** Moves on each fold of the person, so that the folds of the run are read again. */
const folding = ref(0);

const tree = computed(() => treeOf(props.loaded.tree.item, props.loaded.others));
const folded = computed(() => {
  void folding.value;
  return folds.of(tree.value);
});
const cardsShown = computed(() => shown(tree.value, folded.value));
const zooms = computed(() => offered(width.value));
/** The zoom drawn: the person's, where this width offers it, else 1. */
const drawnZoom = computed<Zoom>(() => (zooms.value.includes(zoom.value) ? zoom.value : 1));
const drawingAt = (at: Zoom) => layout(tree.value, cardsShown.value, layoutWidth(width.value, at));
const drawing = computed(() => drawingAt(drawnZoom.value));
const fitted = computed(() => fit(drawingAt, height.value, zooms.value));

const cards = computed(() => {
  const run = view.value.run.id;
  const names: Names = { nodes: props.loaded.nodes.items, accounts: props.loaded.accounts.items };
  const drawn = new Set(cardsShown.value);
  const entries = new Map<string, CardEntry>();
  const opener = (id: string) => () => emit("open", id === props.card ? null : id);
  entries.set(run, {
    id: run,
    parent: null,
    children: tree.value.roots.some((root) => drawn.has(root)),
    folded: null,
    label: `Run ${view.value.run.name}, ${state.value.words}`,
    component: RunCard,
    props: { words: runCardOf(view.value), open: props.card === run, onOpen: opener(run) },
  });
  const agents = new Map(props.loaded.tree.item.agents.map((agent) => [agent.agent.id, agent]));
  const others = new Map(props.loaded.others.map((other) => [other.id, other]));
  for (const id of cardsShown.value) {
    const node = tree.value.cards.get(id)!;
    const agent = agents.get(id);
    const entry = {
      id,
      parent: node.parent ?? run,
      children: node.children.some((child) => drawn.has(child)),
      folded: node.children.length > 0 ? folded.value.has(id) : null,
    };
    if (agent !== undefined) {
      const words = agentCardOf(props.loaded.tree.item, agent, node, names, props.loaded.at, folded.value.has(id));
      entries.set(id, {
        ...entry,
        label: `${words.number} ${words.name}, ${words.state}`,
        component: AgentCard,
        props: { words, open: props.card === id, onOpen: opener(id) },
      });
    } else {
      const lines = others.get(id)?.words ?? [id];
      const title = lines[0] ?? id;
      entries.set(id, {
        ...entry,
        label: `${title}, ${node.ended ? "ended" : "running"}`,
        component: NameCard,
        props: { title, lines: lines.slice(1), open: props.card === id, onOpen: opener(id) },
      });
    }
  }
  return entries;
});

function fold(card: string): void {
  folds.toggle(view.value.run.id, card);
  folding.value += 1;
}
function size(across: number, down: number): void {
  width.value = across;
  height.value = down;
}
</script>

<template>
  <p v-if="loaded.outside" class="outside">
    The run {{ view.run.name }} lies outside the chosen projects, and is not drawn.
    <a :href="everyProject">Show it with every project</a>
  </p>
  <section v-else class="run" :data-id="view.run.id" :aria-labelledby="`run-${view.run.id}`">
    <h2 :id="`run-${view.run.id}`">{{ view.run.name }} <span class="state">{{ state.words }}</span></h2>
    <p v-if="loaded.failed.length > 0" class="problem">The cards of {{ loaded.failed.join(", ") }} did not load.</p>
    <p v-if="loaded.tree.item.agents.length === 0" class="empty">No agent has started in this run yet.</p>
    <Canvas
      :drawing="drawing"
      :cards="cards"
      :zoom="drawnZoom"
      :zooms="zooms"
      :fitted="fitted"
      :focus="focus"
      :open="card"
      :matched="matched"
      @focus="focus = $event"
      @open="emit('open', $event)"
      @fold="fold"
      @size="size"
      @zoom="zoom = $event"
    />
    <section v-if="openAgent !== null && loaded.inside !== null" class="inside" :aria-label="`Inside ${openAgent.agent.name}`">
      <Inside :loaded="loaded" :inside="loaded.inside" :view="openAgent" @close="emit('open', null)" />
    </section>
  </section>
</template>
