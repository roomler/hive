<!-- The list of runs, followed through the shell (`../follow.ts`), where the address names no run. -->
<script setup lang="ts">
import { onUnmounted } from "vue";

import { useShell } from "../../../shell/context.ts";
import { followRuns } from "../follow.ts";
import Picker from "./Picker.vue";

const emit = defineEmits<{ pick: [run: string] }>();
const shell = useShell();
const followed = followRuns(shell);
onUnmounted(() => followed.stop());
</script>

<template>
  <p v-if="followed.problem.value !== null" class="problem" role="status">{{ followed.problem.value }}</p>
  <Picker v-if="followed.loaded.value !== null" :runs="followed.loaded.value" :chosen="shell.chosen.value" :zone="followed.zone.value" @pick="emit('pick', $event)" @more="followed.more()" />
  <p v-else-if="followed.problem.value === null" role="status">Loading</p>
</template>
