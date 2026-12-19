<!-- The run card: the run's name, its project, its trigger, its shape and its ticket, its state, its
run time beside its agent time, its requests, its agents, its tasks, its cost and the count of its
findings, each word of which is `../model/card.ts`'s or `../model/findings.ts`'s. It takes the width of the drawing and the canvas's height for it. Its name
is the button that opens it. Its first line is `top`, since the theme's `.head` is the bar of a page
and would take room from the box, and it leaves the room of the canvas's button to fold at its end
(`--fold-room`), so it holds the name alone, a word, which is cut for room. The state, which can
hold two times, is a figure and is never cut, so it stands on a line of its own, as on the agent
card. Its figures take three lines, so that none leaves the card on a page of 320 pixels. -->
<script setup lang="ts">
import type { RunCardWords } from "../model/card.ts";

defineProps<{ words: RunCardWords; findings: string; open: boolean; onOpen: () => void }>();
</script>

<template>
  <article class="run" :class="words.tone" :data-id="words.id">
    <p class="top">
      <button type="button" class="name" tabindex="-1" :aria-pressed="open" :title="words.name" @click="onOpen">{{ words.name }}</button>
    </p>
    <p class="line">
      <span class="state">{{ words.state }}</span>
    </p>
    <p class="line">
      <span class="word" :title="words.project">{{ words.project }}</span>
      <span>{{ words.trigger }}</span>
      <span v-if="words.shape !== ''" class="word" :title="words.shape">{{ words.shape }}</span>
      <span v-if="words.ticket !== ''">{{ words.ticket }}</span>
    </p>
    <p class="line">
      <span>{{ words.duration }}</span>
      <span>{{ words.agentTime }}</span>
    </p>
    <p class="line">
      <span>{{ words.requests }}</span>
      <span>{{ words.agents }}</span>
      <span v-if="words.tasks !== ''">tasks {{ words.tasks }}</span>
    </p>
    <p class="line">
      <span>{{ words.cost }}</span>
      <span v-if="findings !== ''" class="findings">{{ findings }}</span>
    </p>
  </article>
</template>

<style scoped>
.run {
  padding: 0.375rem 0.5rem;
  font-size: 0.875rem;
  line-height: 1.3;
}
p {
  display: flex;
  flex-wrap: nowrap;
  gap: 0.75rem;
  margin: 0 0 0.125rem;
  white-space: nowrap;
}
span {
  flex: none;
}
.word,
.name {
  flex: 0 1 auto;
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
.needs .state {
  color: var(--alarm-text);
  font-weight: 600;
}
.quiet .state {
  color: var(--muted);
}
</style>
