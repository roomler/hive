<!-- The form of a new session, as a dialog over the page: the project in whose folder it runs, that folder where the
project has several, the tier where the person gives it, and its brief, which is its first prompt. It is sent by the
shared control alone (`Send`), and Enter in the brief begins a line. What was written stands until the launch was
recorded, also where the person closes the form (`launching.ts`). -->
<script setup lang="ts">
import { computed, useId } from "vue";

import type { Press } from "../../../../api/press.ts";
import type { ProjectView, Tier } from "../../../../api/generated.ts";
import Send from "../../../../shell/send/Send.vue";
import { useDialog } from "../dialog.ts";
import { type Draft, type LaunchStand, launchWaits, type Named, saidOfLaunch } from "./launching.ts";

/** `line`: what is said of the tier of the launch where a budget lowered it. */
const props = defineProps<{ draft: Draft; named: Named; stand: LaunchStand | null; line?: string | null; projects: readonly ProjectView[] }>();
const emit = defineEmits<{ write: [change: Partial<Draft>]; close: []; launch: [press: Press] }>();

const { dialog, words, closed } = useDialog(
  () => "a new session",
  () => emit("close"),
);
const id = useId();
/** The tiers, in the order of the form of the terminal UI. */
const TIERS: readonly Tier[] = ["deep", "standard", "fast", "bulk", "max"];
/** Whether a launch is on its way or recorded, so that this form sends no second one. */
const goes = computed(() => props.stand?.at === "sending" || props.stand?.at === "recorded");
const waits = computed(() => launchWaits(props.draft, props.projects, props.stand, props.named));
const path = computed(() => props.projects.find((view) => view.project.id === props.draft.project)?.path ?? "");
const failed = computed(() => props.stand?.at === "refused" || props.stand?.at === "unknown" || props.stand?.at === "away");
</script>

<template>
  <dialog ref="dialog" class="asks launches" aria-label="A new session" @cancel.prevent="emit('close')" @close="closed">
    <p ref="words" tabindex="-1">A new session</p>
    <label :for="`${id}-project`">Project</label>
    <select :id="`${id}-project`" :value="draft.project ?? ''" :disabled="goes" @change="(event) => emit('write', { project: (event.target as HTMLSelectElement).value || null })">
      <option value="">Choose a project</option>
      <option v-for="view in projects" :key="view.project.id" :value="view.project.id">{{ view.path }}</option>
    </select>
    <label :for="`${id}-folder`">Folder, or empty for the only one that the project has on this node</label>
    <input :id="`${id}-folder`" type="text" autocomplete="off" autocapitalize="off" spellcheck="false" :value="draft.folder" :readonly="goes" @input="(event) => emit('write', { folder: (event.target as HTMLInputElement).value })" />
    <label :for="`${id}-tier`">Tier</label>
    <select :id="`${id}-tier`" :value="draft.tier ?? ''" :disabled="goes" @change="(event) => emit('write', { tier: ((event.target as HTMLSelectElement).value || null) as Tier | null })">
      <option value="">As the rules of the project say</option>
      <option v-for="tier in TIERS" :key="tier" :value="tier">{{ tier }}</option>
    </select>
    <label :for="`${id}-brief`">What it is to do</label>
    <textarea :id="`${id}-brief`" rows="6" autocomplete="off" :value="draft.brief" :readonly="goes" :aria-describedby="`${id}-line`" @input="(event) => emit('write', { brief: (event.target as HTMLTextAreaElement).value })" />
    <p v-if="stand !== null" :class="['stand', { alarm: failed }]" role="status">{{ saidOfLaunch(stand) }}{{ line == null ? "" : ` ${line}` }}</p>
    <p :id="`${id}-line`" class="why">{{ goes ? "" : waits }}</p>
    <button type="button" @click="emit('close')">Close</button>
    <Send :about="`a new session in ${path}`" :waits="goes || waits !== null" @send="(press) => emit('launch', press)">Launch</Send>
  </dialog>
</template>

<style>
.launches label { flex-basis: 100%; color: var(--muted); }
.launches :is(select, input, textarea) { box-sizing: border-box; width: 100%; font: inherit; color: var(--text); background: var(--raised); border: 1px solid var(--line); border-radius: 4px; padding: 0.4em 0.6em; }
.launches textarea { resize: vertical; overflow-wrap: anywhere; unicode-bidi: plaintext; }
.asks.launches .why { min-height: 1.5em; color: var(--muted); }
/* A field in smaller letters would have a phone zoom into it. */
@media (max-width: 40rem) { .launches :is(select, input, textarea) { font-size: max(1em, 16px); } }
</style>
