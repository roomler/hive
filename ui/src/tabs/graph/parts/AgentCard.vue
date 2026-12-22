<!-- The card of an agent: its lines as `docs/concepts/run.md` names them, each word of which is
`../model/card.ts`'s, and the count of its findings, `../model/findings.ts`'s. A word that does not fit is cut with the mark and keeps its whole in its
title; a figure is never cut. The box of the card is the canvas's, so no line of it sets a size,
and a card holds its lines at any figure. Its title is the button that opens it. A state that needs
the person is said by its words and its weight, never by colour alone. An agent of more than one
generation shows the strip of its generations (`./Strip.vue`) under its session. Its first line is
`top`, since the theme's `.head` is the bar of a page and would take room from the box, and it leaves
the room of the canvas's button to fold at its end (`--fold-room`). Where the agent runs takes two
lines, the harness with the tier or the model and the account with the node, and its hosting stands
after its state, since the five do not fit beside each other in the width of a card. The time and its
parts take two lines for the same reason. A worker in its parent's session says so once, in the place
of its harness. -->
<script setup lang="ts">
import { computed } from "vue";

import type { AgentCardWords } from "../model/card.ts";
import type { Strip as StripOf } from "../model/strip.ts";
import Strip from "./Strip.vue";

const props = withDefaults(defineProps<{ words: AgentCardWords; strip?: StripOf | null; findings: string; open: boolean; onOpen: () => void }>(), { strip: null });

/** The lines of where the agent runs, of the words that there are, each keyed by its place, since two
 * of them, as an account and a node of one name, may read alike. A line of no word is left out. */
const placed = computed(() =>
  [
    [["harness", props.words.harness], ["tier", props.words.tier]],
    [["account", props.words.account], ["node", props.words.node]],
  ]
    .map((line) => line.filter(([, word]) => word !== ""))
    .filter((line) => line.length > 0),
);

/** Whether the line of the state says the hosting, which the first line of the place says already of a
 * worker in its parent's session. */
const hosted = computed(() => props.words.hosting !== props.words.harness);
</script>

<template>
  <article class="agent" :class="words.ink" :data-id="words.id">
    <p class="top">
      <button type="button" class="name" tabindex="-1" :aria-pressed="open" :title="`${words.number} ${words.name}`" @click="onOpen">{{ words.number }} {{ words.name }}</button>
      <span v-if="words.role !== ''" class="word" :title="words.role">{{ words.role }}</span>
    </p>
    <p v-if="words.orphan !== null || words.level !== null" class="note">
      <span v-if="words.level !== null">{{ words.level }}</span>
      <span v-if="words.orphan !== null" class="word" :title="words.orphan">{{ words.orphan }}</span>
    </p>
    <p v-for="line in placed" :key="line[0]![0]" class="line">
      <span v-for="[place, word] in line" :key="place" class="word" :title="word">{{ word }}</span>
    </p>
    <p v-if="words.generation !== '' || words.cache !== null || words.context !== null" class="line">
      <span v-if="words.generation !== ''">{{ words.generation }}</span>
      <span v-if="words.cache !== null">{{ words.cache }}</span>
      <span v-if="words.context !== null">{{ words.context }}</span>
    </p>
    <Strip v-if="strip !== null" :strip="strip" />
    <p class="line">
      <span class="state">{{ words.state }}</span>
      <span v-if="words.tasks !== ''">tasks {{ words.tasks }}</span>
      <span v-if="hosted" class="word" :title="words.hosting">{{ words.hosting }}</span>
    </p>
    <p class="line">
      <span>{{ words.duration }}</span>
      <span>{{ words.model }}</span>
    </p>
    <p class="line">
      <span>{{ words.tools }}</span>
      <span>{{ words.waiting }}</span>
    </p>
    <p class="line">
      <span>{{ words.requests }}</span>
      <span>{{ words.cost }}</span>
      <span v-if="findings !== ''" class="findings">{{ findings }}</span>
    </p>
    <p v-if="words.below !== null" class="below">
      <span>{{ words.below.agents }}</span>
      <span>{{ words.below.cost }}</span>
      <span class="state">{{ words.below.state }}</span>
    </p>
  </article>
</template>

<style scoped>
.agent {
  padding: 0.375rem 0.5rem;
  font-size: 0.8125rem;
  line-height: 1.25;
}
p {
  display: flex;
  flex-wrap: nowrap;
  gap: 0.5rem;
  margin: 0 0 0.125rem;
  white-space: nowrap;
}
.word,
.name {
  min-inline-size: 0;
  overflow: hidden;
  text-overflow: ellipsis;
}
.name {
  font-weight: 600;
}
.top {
  padding-inline-end: var(--fold-room, 0);
}
.line span,
.below span,
.note span {
  flex: none;
}
.line .word,
.note .word {
  flex: 0 1 auto;
}
.below {
  border-block-start: 1px solid var(--line);
  padding-block-start: 0.125rem;
}
.alarm .state {
  color: var(--alarm-text);
  font-weight: 600;
}
.dim .state {
  color: var(--muted);
}
</style>
