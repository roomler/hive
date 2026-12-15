<!-- What the page shows where the door is closed: why, and the one command that opens it again. A
page cannot make a code itself, since only the token of api.json makes one. Where another tab of
the page opens it again, this tab takes the new credential and goes on (the event `storage`). -->
<script setup lang="ts">
import type { Closed } from "./open.ts";

defineProps<{ why: Closed }>();

const SAYS: Record<Closed, string> = {
  no_credential: "This page has not been opened with a code.",
  code_refused: "The code of this page was used already, or is older than a minute.",
  ended: "The credential of this page has ended: the daemon restarted, or newer pages took its place.",
};
</script>

<template>
  <main class="closed" aria-labelledby="closed-title">
    <h1 id="closed-title">Hive is closed to this page</h1>
    <p>{{ SAYS[why] }}</p>
    <p>Open it again from a terminal of this machine with <code>hive open</code>.</p>
  </main>
</template>
