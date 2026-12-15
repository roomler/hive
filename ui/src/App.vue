<!-- The frame of the page: the door opening or closed, the daemon that does not answer, or the
shell. -->
<script setup lang="ts">
import Closed from "./shell/door/Closed.vue";
import type { Page } from "./shell/boot.ts";
import Shell from "./shell/Shell.vue";

defineProps<{ page: Page }>();
</script>

<template>
  <p v-if="page.booted.value.state === 'opening'" class="alone" role="status">Opening Hive</p>
  <main v-else-if="page.booted.value.state === 'unreached'" class="alone" aria-labelledby="unreached-title">
    <h1 id="unreached-title">The daemon of Hive does not answer</h1>
    <p>Start it on this machine, then load this page again.</p>
  </main>
  <Closed v-else-if="page.booted.value.state === 'closed'" :why="page.booted.value.why" />
  <Shell v-else :shell="page.booted.value.shell" :router="page.router" :notice="page.notice.value" />
</template>
