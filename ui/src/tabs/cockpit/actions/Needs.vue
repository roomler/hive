<!-- The actions of a row of Needs you: the answer to its item of the inbox and putting it aside, and
stop and pause of the session that waits, each where the row has the one and the other. -->
<script setup lang="ts">
import Actions from "./Actions.vue";
import Answers from "./Answers.vue";

const props = defineProps<{ id: string | null; name?: string; run?: string; node?: string | null; item?: string | null }>();
</script>

<template>
  <div class="actions" :hidden="item == null && id === null">
    <Answers v-if="item != null" :id="id" :key="item" :item="item" :name="name" :run="run" :node="node" />
    <Actions v-bind="props" />
  </div>
</template>
