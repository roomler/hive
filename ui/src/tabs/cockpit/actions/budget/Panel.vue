<!-- What the foot of Spend shows of the budgets (`Budgets.vue`): each cap that stands, with what was spent and what is left
of it, the buttons that change one or take it away, and what became of the last command. The form is loaded as the person
opens it. A cap of a file has no button: it is changed in its file. -->
<script setup lang="ts">
import { computed, onBeforeUnmount, onMounted } from "vue";

import { useShell } from "../../../../shell/context.ts";
import { budgetsOf, NOT_YET } from "./budgets.ts";
import List from "./List.vue";
import { later } from "./later.ts";

const Form = later(() => import("./Form.vue"));

const budgets = budgetsOf(useShell());
const { now, open, became, names, runs, spent } = budgets;
onMounted(() => budgets.begins());
onBeforeUnmount(() => budgets.ends());

const says = computed(() => (now.value.at === "reading" ? "The budgets are being read." : now.value.at === "not_yet" ? NOT_YET : now.value.at === "failed" ? `${now.value.why} The page asks for them again.` : now.value.late));
</script>

<template>
  <div :aria-busy="now.at === 'reading'">
    <div role="status"><p v-if="says !== null" :class="{ alarm: now.at === 'failed' || now.at === 'read' }">{{ says }}</p></div>
    <List v-if="now.at === 'read'" :page="now.page" :names="names" :waits="became?.at === 'sending'" @opens="(place, text, takes) => budgets.opens(place, text, takes)" />
    <div role="status" :class="{ alarm: became?.at === 'wrong' }"><p v-for="(line, at) in became?.words" :key="at">{{ line }}</p></div>
    <Form v-if="open !== null && now.at === 'read'" :draft="open" :page="now.page" :late="now.late" :names="names" :runs="runs" :spent="spent" :waits="budgets.waits()" @write="(change) => budgets.writes(change)" @anew="budgets.anew()" @close="budgets.close()" @send="(press) => void budgets.send(press)" />
  </div>
</template>
