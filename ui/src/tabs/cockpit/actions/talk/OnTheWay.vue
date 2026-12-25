<!-- The prompts that the person sent and that the conversation does not hold yet, after its last line, each with
where it stands (`words.ts`) and its words as text alone. As soon as the conversation holds one, its line there
stands alone (`prompts.ts`). A prompt that was not sent, or of which that is not known, stands until the person takes
its words back into the field or puts it away. A reader of the screen is told each change once. -->
<script setup lang="ts">
import { computed, onScopeDispose, watch } from "vue";

import { useShell } from "../../../../shell/context.ts";
import Said from "../../../../transcript/list/Said.vue";
import type { Part } from "../../../../transcript/model/row.ts";
import type { Known } from "../../../../transcript/now/follow.ts";
import type { TalkGiven } from "../../../../transcript/parts.ts";
import type { Whose } from "../../../../transcript/place.ts";
import { promptsOf } from "./prompts.ts";
import { Taken } from "./taken.ts";
import { isOver } from "./takes.ts";
import { saidOfPrompt } from "./words.ts";

const props = defineProps<{ whose: Whose; known: Known | null; behind: boolean; talk: TalkGiven["talk"] }>();
const shell = useShell();
const prompts = promptsOf(shell);
/** The prompts of the session. A worker in it takes none, so its conversation shows none. */
const sent = computed(() => (props.whose.agent === null ? prompts.sent(props.whose.session) : []));
const view = computed(() => props.known?.session ?? null);

const rows = computed(() =>
  sent.value.map((one) => ({
    ...one,
    words: saidOfPrompt(one.stand, view.value),
    alarm: one.stand.at === "refused" || one.stand.at === "unknown",
    /** Whether it moves on by itself, so that nothing is left to the person. */
    waits: one.stand.at === "sending" || ((one.stand.at === "sent" || one.stand.at === "taken") && !(view.value !== null && isOver(view.value))),
    part: { of: "what you sent", text: { text: one.text, bytes: 0, cut: false, masked: 0 }, fields: null, folds: false, mono: false } satisfies Part,
  })),
);
const news = computed(() => rows.value.at(-1)?.words ?? "");

watch(
  () => [props.talk.changes.value, sent.value] as const,
  () => {
    if (props.whose.agent === null) prompts.saw(props.whose.session, props.talk.held);
  },
  { immediate: true },
);

const taken = new Taken(shell, prompts, () => props.whose.session);
watch(
  () => [props.whose.session, ...sent.value.filter((one) => one.stand.at === "sent").map((one) => one.nth)].join(" "),
  () => (props.whose.agent === null ? taken.changed() : taken.ends()),
  { immediate: true },
);
onScopeDispose(() => taken.ends());
</script>

<template>
  <div class="on-the-way">
    <p class="hidden" role="status">{{ news }}</p>
    <article v-for="row in rows" :key="row.nth" class="row person" :data-sent="row.stand.at">
      <header class="by">
        <p><span class="who">You</span> <span :class="row.alarm ? 'problem' : 'note'">{{ row.words }}</span></p>
        <template v-if="!row.waits">
          <button type="button" @click="prompts.takeBack(whose.session, row.nth)">Take the words back</button>
          <button type="button" @click="prompts.putAway(whose.session, row.nth)">Put away</button>
        </template>
      </header>
      <Said :part="row.part" :short="false" />
    </article>
  </div>
</template>

<style>
/* For a reader of the screen alone. */
.on-the-way > .hidden { position: absolute; width: 1px; height: 1px; margin: 0; overflow: hidden; clip-path: inset(50%); white-space: nowrap; }
.on-the-way [data-sent] .text { border-left-style: dashed; }
</style>
