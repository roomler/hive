<!-- The run card: the run's name, its project, its trigger, its shape and its ticket, its state, its
run time beside its agent time, its requests, its agents, its tasks, its cost and the count of its
findings, each word of which is `../model/card.ts`'s or `../model/findings.ts`'s. It takes the width of the drawing and the canvas's height for it. Its name
is the button that opens it. Its first line is `top`, since the theme's `.head` is the bar of a page
and would take room from the box, and it leaves the room of the canvas's button to fold at its end
(`--fold-room`), so it holds the name alone, a word, which is cut for room. The state, which can
hold two times, stands on a line of its own. Its figures take three lines, so that none of their
words is cut on a page of 320 pixels at the figures of most runs; where they do not fit, the words
give way and no figure does (`./Figure.vue`). -->
<script setup lang="ts">
import { computed } from "vue";

import type { RunCardWords } from "../model/card.ts";
import { RUN_LINE_HOLDS, tight } from "../model/figure.ts";
import Figure from "./Figure.vue";

const props = defineProps<{ words: RunCardWords; findings: string; open: boolean; onOpen: () => void }>();

/** What the tasks of the run say, or nothing. */
const tasks = computed(() => (props.words.tasks === "" ? "" : `tasks ${props.words.tasks}`));

/** Whether each line with figures may be too wide for the card. */
const lines = computed(() => {
  const words = props.words;
  const wide = (...said: string[]): boolean => tight(said.filter((one) => one !== ""), RUN_LINE_HOLDS);
  return {
    state: wide(words.state),
    time: wide(words.duration, words.agentTime),
    requests: wide(words.requests, words.agents, tasks.value),
    cost: wide(words.cost, props.findings),
  };
});
</script>

<template>
  <article class="run" :class="words.tone" :data-id="words.id">
    <p class="top">
      <button type="button" class="opener" tabindex="-1" :aria-pressed="open" :title="words.name" @click="onOpen">{{ words.name }}</button>
    </p>
    <p class="line">
      <Figure class="state" :said="words.state" :tight="lines.state" />
    </p>
    <p class="line">
      <span class="word" :title="words.project">{{ words.project }}</span>
      <span>{{ words.trigger }}</span>
      <span v-if="words.shape !== ''" class="word" :title="words.shape">{{ words.shape }}</span>
      <span v-if="words.ticket !== ''">{{ words.ticket }}</span>
    </p>
    <p class="line">
      <Figure :said="words.duration" :tight="lines.time" />
      <Figure :said="words.agentTime" :tight="lines.time" />
    </p>
    <p class="line">
      <Figure :said="words.requests" :tight="lines.requests" late />
      <Figure :said="words.agents" :tight="lines.requests" />
      <Figure v-if="tasks !== ''" :said="tasks" :tight="lines.requests" />
    </p>
    <p class="line">
      <Figure :said="words.cost" :tight="lines.cost" />
      <Figure v-if="findings !== ''" class="findings" :said="findings" :tight="lines.cost" />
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
  --gap: 0.75rem;
  gap: var(--gap);
  margin: 0 0 0.125rem;
  white-space: nowrap;
}
span {
  flex: none;
}
.word,
.opener {
  flex: 0 1 auto;
  min-inline-size: 0;
  overflow: hidden;
  text-overflow: ellipsis;
}
.opener {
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
