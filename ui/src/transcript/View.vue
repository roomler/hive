<!-- The conversation of a session, or of an in-session worker of it, read while it goes on. Its address
says whose (`./place.ts`), so a reload and a link open it again. The way back leads to the place that it was
opened from, and to the first tab where a link opened it. A component keyed by whose it is follows it, so
that another conversation starts anew. -->
<script setup lang="ts">
import { computed } from "vue";

import { useShell } from "../shell/context.ts";
import { useViews } from "../shell/views.ts";
import { BASE } from "../shell/address.ts";
import Conversation from "./Conversation.vue";
import { followed } from "./door.ts";
import { whoseOf } from "./place.ts";

const shell = useShell();
const views = useViews();
const whose = computed(() => whoseOf(shell.within.value));
const back = computed(() => views?.back.value ?? null);
const words = computed(() => (back.value === null ? "To the start of Hive" : "Back to where you were"));

/** Follows the link back within the page, unless the person asks for another window. */
function goBack(event: MouseEvent): void {
  if (views === null || !followed(event)) return;
  event.preventDefault();
  views.goBack();
}
</script>

<template>
  <div class="conversation">
    <Conversation v-if="whose !== null" :key="`${whose.session} ${whose.agent}`" :whose="whose">
      <a class="back" :href="back ?? BASE" @click="goBack">{{ words }}</a>
    </Conversation>
    <p v-if="whose === null"><a class="back" :href="back ?? BASE" @click="goBack">{{ words }}</a></p>
    <p v-if="whose === null" class="problem" role="status">The address names no conversation. Open one from the card of an agent, or from an item that needs you.</p>
  </div>
</template>
