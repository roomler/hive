<!-- The dialogs that the person opened in a conversation, as the Cockpit draws them: the question before a stop
(`../Ask.vue`), and the item of the inbox that they answer or put aside (`../Item.vue`). They stand
at the end of the page and not in the conversation, so that no style of the view reaches into them: the words of an
agent in a dialog are drawn as those of the Cockpit are (`said.css`), wherever the person came from. -->
<script setup lang="ts">
import { computed, defineAsyncComponent, onBeforeUnmount } from "vue";

import { useShell } from "../../../../shell/context.ts";
import { answeringOf } from "../answering.ts";
import Ask from "../Ask.vue";
import { questionOf } from "../question.ts";

/** It is loaded as the person opens the first item (`../Became.vue`). */
const Item = defineAsyncComponent(() => import("../Item.vue"));

const shell = useShell();
const question = questionOf(shell);
const asked = computed(() => (question.asked.value?.panel === "conversation" ? question.asked.value : null));
const answering = answeringOf(shell);
const item = computed(() => (answering.asked.value?.place === "conversation" ? answering.asked.value : null));

// The person left the page, and nothing asks behind it.
onBeforeUnmount(() => {
  if (asked.value !== null) question.keep();
  if (item.value !== null) answering.close();
});
</script>

<template>
  <Teleport to="body">
    <div class="over-talk">
      <Ask v-if="asked !== null" :asked="asked" :where="question.where.value" :waits="question.waits()" @keep="question.keep()" @confirm="(press) => question.confirm(press)" />
      <Item
        v-if="item !== null"
        :asked="item"
        :stand="answering.stand.value"
        :where="answering.where.value"
        :waits="answering.waits()"
        :draft="answering.draft()"
        @draft="(text) => answering.writes(text)"
        @close="answering.close()"
        @answer="(press, choice) => answering.answer(press, choice)"
        @aside="(press, minutes) => answering.aside(press, minutes)"
      />
    </div>
  </Teleport>
</template>

<style src="./said.css"></style>
