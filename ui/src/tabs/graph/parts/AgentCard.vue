<!-- The card of an agent: its lines as `docs/concepts/run.md` names them, each word of which is
`../model/card.ts`'s, and the count of its findings, `../model/findings.ts`'s. A word that does not
fit is cut with the mark and keeps its whole in its title; a figure is never cut. So on every line
that holds figures the words between them give way (`./Figure.vue`), and on the line of what the card
and its subtree add up to the words after the number of agents, where the number, the cost and the
state stay whole. The box of the card is the canvas's, so no line of it sets a size, and a card holds
its lines at any figure. Its title is the button that opens it. A state that needs the person is said by its words and its weight, never by colour alone. An agent of more than one
generation shows the strip of its generations (`./Strip.vue`) under its session. Its first line is
`top`, since the theme's `.head` is the bar of a page and would take room from the box, and it leaves
the room of the canvas's button to fold at its end (`--fold-room`). Where the agent runs takes two
lines, the harness with the tier or the model and the account with the node, and its hosting stands
after its state, since the five do not fit beside each other in the width of a card. The time and its
parts take two lines for the same reason. A worker in its parent's session says so once, in the place
of its harness. No class of the graph is one of the theme's (`tests/graph/rules.test.ts`). -->
<script setup lang="ts">
import { computed } from "vue";

import type { AgentCardWords } from "../model/card.ts";
import { AGENT_LINE_HOLDS, NAME_HOLDS, tight } from "../model/figure.ts";
import type { Strip as StripOf } from "../model/strip.ts";
import Figure from "./Figure.vue";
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

/** What the tasks of the agent say, or nothing. */
const tasks = computed(() => (props.words.tasks === "" ? "" : `tasks ${props.words.tasks}`));

/** Whether each line with figures may be too wide for its card. The hosting gives way whole before
 * the words beside a figure, so it counts as an empty word. */
const lines = computed(() => {
  const words = props.words;
  const wide = (...said: (string | null)[]): boolean => tight(said.filter((one) => one !== null), AGENT_LINE_HOLDS);
  return {
    session: wide(words.generation, words.cache, words.context),
    state: wide(words.state, tasks.value, hosted.value ? "" : null),
    model: wide(words.duration, words.model),
    tools: wide(words.tools, words.waiting),
    cost: wide(words.requests, words.cost, props.findings),
  };
});

/** Whether the first line holds the number and the name whole. */
const short = computed(() => `${props.words.number} ${props.words.name}`.length <= NAME_HOLDS);
</script>

<template>
  <article class="agent" :class="words.ink" :data-id="words.id">
    <p class="top">
      <button type="button" class="opener" :class="{ short }" tabindex="-1" :aria-pressed="open" :title="`${words.number} ${words.name}`" @click="onOpen">{{ words.number }} {{ words.name }}</button>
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
      <Figure v-if="words.generation !== ''" :said="words.generation" :tight="lines.session" />
      <Figure v-if="words.cache !== null" :said="words.cache" :tight="lines.session" />
      <Figure v-if="words.context !== null" :said="words.context" :tight="lines.session" />
    </p>
    <Strip v-if="strip !== null" :strip="strip" />
    <p class="line">
      <Figure class="state" :said="words.state" :tight="lines.state" late />
      <Figure v-if="tasks !== ''" :said="tasks" :tight="lines.state" />
      <span v-if="hosted" class="word hosting" :title="words.hosting">{{ words.hosting }}</span>
    </p>
    <p class="line">
      <Figure :said="words.duration" :tight="lines.model" />
      <Figure :said="words.model" :tight="lines.model" />
    </p>
    <p class="line">
      <Figure :said="words.tools" :tight="lines.tools" />
      <Figure :said="words.waiting" :tight="lines.tools" />
    </p>
    <p class="line">
      <Figure :said="words.requests" :tight="lines.cost" late />
      <Figure :said="words.cost" :tight="lines.cost" />
      <Figure v-if="findings !== ''" class="findings" :said="findings" :tight="lines.cost" />
    </p>
    <p v-if="words.inAll !== null" class="in-all" :title="words.inAll.whole">
      <span class="counted"><span>{{ words.inAll.agents }}</span> <span class="word">{{ words.inAll.counted }}</span></span>
      <span :title="words.inAll.atLeast ?? undefined" :aria-hidden="words.inAll.atLeast === null ? undefined : true">{{ words.inAll.cost }}</span>
      <span v-if="words.inAll.atLeast !== null" class="unseen">{{ words.inAll.atLeast }}</span>
      <span class="state">{{ words.inAll.state }}</span>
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
  --gap: 0.5rem;
  gap: var(--gap);
  margin: 0 0 0.125rem;
  white-space: nowrap;
}
.word,
.opener {
  min-inline-size: 0;
  overflow: hidden;
  text-overflow: ellipsis;
}
/* The role gives way before the number of the agent: a short name stands whole, and a long one keeps
the room of a number of five figures and the mark, inside the room at the sides of a button. */
.opener {
  min-inline-size: 7em;
  font-weight: 600;
}
.short {
  flex: none;
  min-inline-size: 0;
  max-inline-size: 100%;
}
.top {
  padding-inline-end: var(--fold-room, 0);
}
.line span,
.in-all span,
.note span {
  flex: none;
}
.line .word,
.note .word,
.in-all .counted,
.in-all .word {
  flex: 0 1 auto;
}
/* The hosting gives way before the words beside the figures of its line. */
.line .hosting {
  flex-shrink: 100000000;
}
/* The number of agents and the words after it, a space apart, of which the words alone shrink. */
.in-all .counted {
  display: flex;
  gap: 0.25em;
  min-inline-size: 0;
}
/* Words for a reader of the screen alone. */
.unseen {
  position: absolute;
  inline-size: 1px;
  block-size: 1px;
  overflow: hidden;
  clip-path: inset(50%);
}
.in-all {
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
