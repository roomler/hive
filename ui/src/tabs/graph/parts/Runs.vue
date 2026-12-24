<!-- The list of runs, followed through the shell (`../follow.ts`), where the address names no run,
with the empty runs too where the person asked for them. -->
<script setup lang="ts">
import { onUnmounted } from "vue";

import { useShell } from "../../../shell/context.ts";
import { followRuns } from "../follow.ts";
import Picker from "./Picker.vue";

const props = defineProps<{ whole: boolean }>();
const emit = defineEmits<{ pick: [run: string]; whole: [] }>();
const shell = useShell();
const followed = followRuns(shell, props.whole);
/** Shows the empty runs too, and tells the tab, which keeps the choice while a run is drawn. */
function whole(): void {
  emit("whole");
  followed.whole();
}
onUnmounted(() => followed.stop());
</script>

<template>
  <p v-if="followed.problem.value !== null" class="problem" role="status">{{ followed.problem.value }}</p>
  <Picker v-if="followed.loaded.value !== null" :runs="followed.loaded.value" :chosen="shell.chosen.value" :zone="followed.zone.value" :whole="followed.emptyToo.value" @pick="emit('pick', $event)" @more="followed.more()" @whole="whole" />
  <p v-else-if="followed.problem.value === null" role="status">Loading</p>
</template>
