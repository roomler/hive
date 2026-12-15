<!-- The Cockpit: Needs you, Runs, Limits, Spend and Cache, live and narrowed to the chosen
projects. It follows the installation ([`./follow.ts`]): it loads what is stale at the pace of the
shell, and shows each figure at the daemon's time, which moves on at each of its whole minutes.
The head names the projects of the load that the panels show. The shell draws the title of the
tab; the panels are its sections. -->
<script setup lang="ts">
import { computed, onUnmounted } from "vue";

import { useShell } from "../../shell/context.ts";
import { zoneOr } from "../../shell/words.ts";
import { follow, pageNow } from "./follow.ts";
import Page from "./Page.vue";
import { PARTS } from "./parts.ts";

const shell = useShell();
const followed = follow(shell);
onUnmounted(() => followed.stop());

const zone = computed(() => zoneOr(shell.installation.value.zone));
const page = computed(() => pageNow(followed, shell));
</script>

<template>
  <p v-if="followed.problem.value !== null" class="problem" role="status">{{ followed.problem.value }}</p>
  <Page
    v-if="page !== null"
    :page="page"
    :parts="PARTS"
    :cursor="followed.loaded.value?.cursor ?? ''"
    :zone="zone === shell.installation.value.zone ? null : shell.installation.value.zone"
    @open="followed.open"
  />
  <p v-else-if="followed.problem.value === null" role="status">Loading</p>
</template>
