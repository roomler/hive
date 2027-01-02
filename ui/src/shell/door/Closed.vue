<!-- What the page shows where the door is closed: why, and the one command that opens it again. A
page cannot make a code itself, since only the token of api.json makes one. Where the daemon laid
the page to a session, that command would lead back here, so its own sentence stands alone: it says
what helps. Where another tab of the page opens it again, this tab takes the new credential and goes
on (the event `storage`). A start of the daemon ends the credential of every page, so after each update of
Hive the person reads this, and reads it again where they load the page again before they open it. -->
<script setup lang="ts">
import type { Closed, OfASession } from "./open.ts";

defineProps<{ why: Closed }>();

const SAYS: Record<Exclude<Closed, OfASession>, string> = {
  no_credential: "This page has not been opened with a code, or Hive was started anew since it was.",
  code_refused: "The code of this page was used already, or is older than a minute.",
  ended: "Hive was started anew, as after an update, or newer pages took the place of this one.",
};
</script>

<template>
  <main class="closed" aria-labelledby="closed-title">
    <h1 id="closed-title">Hive is closed to this page</h1>
    <p v-if="typeof why === 'object'">{{ why.said }}</p>
    <template v-else>
      <p>{{ SAYS[why] }}</p>
      <p>Open it again from a terminal of this machine with <code>hive open</code>. Hive then comes in a new tab, and this page goes on where it stood.</p>
    </template>
  </main>
</template>
