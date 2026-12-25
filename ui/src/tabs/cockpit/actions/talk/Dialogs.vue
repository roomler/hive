<!-- The question before a stop that the person asked for in a conversation (`question.ts`), as the Cockpit draws it
(`../Ask.vue`). It stands at the end of the page and not in the conversation, so that no style of the view reaches
into it: the words of an agent in a dialog are drawn as those of the Cockpit are (`said.css`), wherever the person
came from. -->
<script setup lang="ts">
import { computed, onBeforeUnmount } from "vue";

import { useShell } from "../../../../shell/context.ts";
import Ask from "../Ask.vue";
import { questionOf } from "../question.ts";

const shell = useShell();
const question = questionOf(shell);
const asked = computed(() => (question.asked.value?.panel === "conversation" ? question.asked.value : null));

// The person left the page, and nothing asks behind it.
onBeforeUnmount(() => {
  if (asked.value !== null) question.keep();
});
</script>

<template>
  <Teleport to="body">
    <div class="over-talk">
      <Ask v-if="asked !== null" :asked="asked" :where="question.where.value" :waits="question.waits()" @keep="question.keep()" @confirm="(press) => question.confirm(press)" />
    </div>
  </Teleport>
</template>

<style src="./said.css"></style>
