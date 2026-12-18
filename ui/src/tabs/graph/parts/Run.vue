<!-- One run of the graph, followed through the shell (`../follow.ts`), with the card that the
address names open. What a load gave is drawn by `./RunView.vue`, its times in the zone of the
installation. -->
<script setup lang="ts">
import { onUnmounted, watch } from "vue";

import { useShell } from "../../../shell/context.ts";
import { follow } from "../follow.ts";
import type { CardKind } from "../kinds.ts";
import RunView from "./RunView.vue";

const props = defineProps<{ run: string; card: string | null; kinds: readonly CardKind[] }>();
const emit = defineEmits<{ open: [card: string | null] }>();
const shell = useShell();
const followed = follow(shell, props.run, props.card, props.kinds);
onUnmounted(() => followed.stop());
watch(
  () => props.card,
  (card) => followed.open(card),
);
</script>

<template>
  <p v-if="followed.problem.value !== null" class="problem" role="status">{{ followed.problem.value }}</p>
  <RunView
    v-if="followed.loaded.value !== null"
    :loaded="followed.loaded.value"
    :card="card"
    :zone="followed.zone.value"
    :kinds="kinds"
    @open="emit('open', $event)" />
  <p v-else-if="followed.problem.value === null" role="status">Loading</p>
</template>
