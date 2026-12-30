<!-- The way to a new session, at the foot of the runs: the button that opens the form (`Form.vue`), which is loaded
then, and what became of the last launch while the form is closed. As soon as the daemon knows the session, the page
goes to its conversation where the form is still open, since the person waits for it there, and else a link leads to
it. Where a budget lowered the tier of the launch, that stands beside it (`became.ts`). -->
<script setup lang="ts">
import { computed, defineAsyncComponent, watch } from "vue";

import { useShell } from "../../../../shell/context.ts";
import { useViews } from "../../../../shell/views.ts";
import Door from "../../../../transcript/Door.vue";
import { view } from "../../../../transcript/view.ts";
import { loweredIn } from "./became.ts";
import { launchable, launchingOf, onlyOne, saidOfLaunch } from "./launching.ts";

const Form = defineAsyncComponent(() => import("./Form.vue"));

const shell = useShell();
const views = useViews();
const launching = launchingOf(shell);
const { draft, named, stand, open } = launching;
const lowered = loweredIn(shell);
const projects = computed(() => launchable(shell.projects.value));
/** The session of the launch, as soon as the page knows its id. */
const session = computed(() => (stand.value?.at === "recorded" || stand.value?.at === "there" ? stand.value.session : null));
const line = computed(() => (session.value === null ? null : (lowered.lines.value.get(session.value) ?? null)));
const failed = computed(() => stand.value?.at === "refused" || stand.value?.at === "unknown" || stand.value?.at === "away");

function opens(event: Event): void {
  // A press of the mouse gives a button no focus in WebKit, and the form gives it back to the button.
  (event.currentTarget as HTMLElement).focus();
  launching.opens(onlyOne(projects.value, shell.chosen.value));
}

watch(stand, (now) => {
  if (now?.at !== "there" || !open.value || views?.shows(view.name) !== true) return;
  launching.closes();
  launching.putAway();
  views.open(view.name, [now.session]);
});
</script>

<template>
  <div class="new-session">
    <button type="button" aria-haspopup="dialog" @click="opens">New session</button>
    <p v-if="stand !== null && !open" role="status">
      <span :class="{ alarm: failed }">{{ saidOfLaunch(stand) }}</span>
      <template v-if="line !== null">{{ " " }}<span class="lowered">{{ line }}</span></template>
      <template v-if="stand.at === 'there'">{{ " " }}<Door :whose="{ session: stand.session, agent: null }" of="the new session" /></template>
      <template v-if="stand.at !== 'sending'">{{ " " }}<button type="button" @click="launching.dismisses()">Put away</button></template>
    </p>
    <Form v-if="open" :draft="draft" :named="named" :stand="stand" :line="line" :projects="projects" @write="(change) => launching.writes(change)" @close="launching.closes()" @launch="(press) => launching.send(press, projects)" />
  </div>
</template>

<style>
.new-session { margin: 0.5em 0; }
.new-session > p { margin: 0.25em 0; overflow-wrap: anywhere; }
</style>
