<!-- One run of the graph as one load gave it, with the card that the address names open. A run
outside the chosen projects is not drawn: the tab says so, and offers the same run with every
project. Else the run is drawn on the canvas as a tree of cards (`../canvas/Canvas.vue`), laid out
at the width of the canvas divided by its zoom (`../layout/layout.ts`), with the folds of the run
kept for the life of the page (`../model/folds.ts`). The run card and each agent card say the words of
`../model/card.ts` with their times in the zone of the installation, an agent of more than one
generation with its strip (`../model/strip.ts`), and the count of the findings that stand on them
(`../model/findings.ts`); a card of another kind is drawn by the component of its kind under its
title (`./NameCard.vue`), or says its own words where the kind is not given. The open run card or
agent card lists its findings. Find (`../model/find.ts`) marks the cards whose words hold its text, those
in a folded subtree too, and goes to the next of them, unfolding the cards above it. -->
<script setup lang="ts">
import { computed, ref } from "vue";

import { write } from "../../../shell/address.ts";
import { runState } from "../../../shell/words.ts";
import Canvas from "../canvas/Canvas.vue";
import type { CardEntry } from "../canvas/keys.ts";
import { fit, layoutWidth, offered, type Zoom } from "../canvas/view.ts";
import { layout } from "../layout/layout.ts";
import type { CardKind } from "../kinds.ts";
import type { RunLoaded } from "../load.ts";
import { type AgentCardWords, agentCardOf, type Names, runCardOf, wordsOf } from "../model/card.ts";
import { find, going } from "../model/find.ts";
import { countOf, countWords, findingsOf } from "../model/findings.ts";
import { folds } from "../model/folds.ts";
import { type Strip, stripOf } from "../model/strip.ts";
import { shown, treeOf } from "../model/tree.ts";
import AgentCard from "./AgentCard.vue";
import Find from "./Find.vue";
import Findings from "./Findings.vue";
import Inside from "./Inside.vue";
import NameCard from "./NameCard.vue";
import RunCard from "./RunCard.vue";

const props = defineProps<{ loaded: RunLoaded; card: string | null; zone: string; kinds: readonly CardKind[] }>();
const emit = defineEmits<{ open: [card: string | null] }>();

const view = computed(() => props.loaded.tree.item.run);
const state = computed(() => runState(view.value, props.zone));
const everyProject = computed(() => write({ tab: "graph", projects: null, within: [view.value.run.id] }));
const openAgent = computed(() => props.loaded.tree.item.agents.find((agent) => agent.agent.id === props.card) ?? null);
const findings = computed(() =>
  findingsOf(view.value.run.id, props.loaded.findings, new Set(props.loaded.tree.item.agents.map((agent) => agent.agent.id))),
);
/** The findings of the open card, where it is the run card or an agent card. */
const openFindings = computed(() =>
  props.card !== null && (props.card === view.value.run.id || openAgent.value !== null) ? (findings.value.byCard.get(props.card) ?? []) : null,
);

/** The size of the canvas, as it last said it, and a size to lay out in before it has said one. */
const width = ref(1024);
const height = ref(640);
const zoom = ref<Zoom>(1);
const focus = ref<string | null>(null);
/** The text of find. */
const text = ref("");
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

/** The words of every agent card of the tree, those in a folded subtree too, by its id. */
const agentWords = computed(() => {
  const names: Names = { nodes: props.loaded.nodes.items, accounts: props.loaded.accounts.items };
  const words = new Map<string, AgentCardWords>();
  for (const agent of props.loaded.tree.item.agents) {
    const node = tree.value.cards.get(agent.agent.id);
    if (node !== undefined) words.set(agent.agent.id, agentCardOf(props.loaded.tree.item, agent, node, names, props.loaded.at));
  }
  return words;
});
/** The strip of every agent of more than one generation, by its id. */
const strips = computed(() => {
  const strips = new Map<string, Strip>();
  for (const agent of props.loaded.tree.item.agents) {
    const strip = stripOf(props.loaded.tree.item.sessions, agent.agent.id, props.loaded.at);
    if (strip !== null) strips.set(agent.agent.id, strip);
  }
  return strips;
});
const found = computed(() => {
  const words = new Map<string, readonly string[]>();
  for (const [id, card] of agentWords.value) words.set(id, wordsOf(card, strips.value.get(id) ?? null));
  for (const other of props.loaded.others) words.set(other.id, other.words);
  return find(text.value, words, tree.value.order);
});
const matched = computed<ReadonlySet<string>>(() => new Set(found.value.cards));

const cards = computed(() => {
  const run = view.value.run.id;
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
    props: { words: runCardOf(view.value, props.zone), findings: countWords(countOf(findings.value, run)), open: props.card === run, onOpen: opener(run) },
  });
  const agents = new Map(props.loaded.tree.item.agents.map((agent) => [agent.agent.id, agent]));
  const others = new Map(props.loaded.others.map((other) => [other.id, other]));
  const kinds = new Map(props.kinds.map((kind) => [kind.name, kind]));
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
      const words = agentWords.value.get(id)!;
      const strip = strips.value.get(id) ?? null;
      entries.set(id, {
        ...entry,
        label: `${words.number} ${words.name}, ${words.state}`,
        component: AgentCard,
        props: { words, strip, findings: countWords(countOf(findings.value, id)), open: props.card === id, onOpen: opener(id) },
      });
    } else {
      const other = others.get(id);
      const lines = other?.words ?? [id];
      const title = lines[0] ?? id;
      const kind = other === undefined ? undefined : kinds.get(other.kind);
      entries.set(id, {
        ...entry,
        label: `${title}, ${node.ended ? "ended" : "running"}`,
        component: NameCard,
        props: { title, lines: lines.slice(1), body: kind?.component ?? null, card: other ?? null, open: props.card === id, onOpen: opener(id) },
      });
    }
  }
  return entries;
});

function fold(card: string): void {
  folds.toggle(view.value.run.id, card);
  folding.value += 1;
}
/** Goes to the next card that find matched: unfolds the cards above it, and puts it in focus. */
function goNext(): void {
  const to = going(found.value, focus.value, tree.value);
  if (to === null) return;
  folds.unfold(view.value.run.id, to.unfold);
  folding.value += 1;
  focus.value = to.card;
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
    <Find :text="text" :found="found" @text="text = $event" @next="goNext" />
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
    <Findings v-if="openFindings !== null" :findings="openFindings" :more="findings.more" />
  </section>
</template>
