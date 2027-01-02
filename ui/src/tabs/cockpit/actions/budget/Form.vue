<!-- The form of a budget, as a dialog over the page: what the router does with a budget now, the place, the amount, and the
amount said back whole before it counts, with what was spent and what that leaves. It is sent by the shared control alone
(`Send`), whose words hold the amount, so a press that began before the amount stood there sends nothing. -->
<script setup lang="ts">
import { computed, nextTick, ref, useId, watch } from "vue";

import type { CapPage, CostSum } from "../../../../api/generated.ts";
import type { Press } from "../../../../api/press.ts";
import Send from "../../../../shell/send/Send.vue";
import { useDialog } from "../dialog.ts";
import { CHANGED, type Draft } from "./budgets.ts";
import { amount, beside, besideIt, commanded, doesAt, exact, figuresAt, GOES_ON, type Kind, type Known, nameOf, type Names, ofLeft, perOf } from "./says.ts";

const props = defineProps<{ draft: Draft; page: CapPage; late: string | null; names: Names; runs: readonly string[]; spent: { id: string; sum: CostSum | null } | null; waits: string | null }>();
const emit = defineEmits<{ write: [change: Partial<Pick<Draft, "kind" | "id" | "text">>]; anew: []; close: []; send: [press: Press] }>();

const { dialog, words, closed } = useDialog(
  () => "a budget",
  () => emit("close"),
);
const id = useId();
/** What no budget ends is said openly, and the rest in the fold. */
const more = computed(() => beside([props.draft.kind]).filter((line) => line !== GOES_ON));
const TAKES = "Every cap that stands elsewhere goes on holding, as the one of a file. A session that Hive launched under this budget keeps the cap that its harness got.";
const KINDS: readonly [Kind, string][] = [
  ["project", "A project, on each day"],
  ["run", "A run, over its whole life"],
  ["account", "An account, on each day"],
];
const offered = computed((): [string, string][] => {
  const { projects, accounts } = props.names;
  const { kind } = props.draft;
  const ids = kind === "project" ? projects.map(({ project }) => project.id) : kind === "run" ? props.runs : accounts.flatMap(({ account }) => account?.id ?? []);
  return ids.map((of) => [of, nameOf({ kind, id: of }, props.names).slice(kind.length + 1)]);
});
const place = computed(() => (props.draft.id === null ? null : { kind: props.draft.kind, id: props.draft.id }));
const name = computed(() => (place.value === null ? "" : nameOf(place.value, props.names)));
/** The budget that stands there now. */
const stands = computed(() => (place.value === null ? null : commanded(props.page, place.value)));
const before = computed(() => {
  if (place.value === null) return "";
  const { kind } = place.value;
  const own = stands.value === null ? "No budget of a command stands there." : `The cap is ${exact(stands.value.cap)} ${perOf(kind)} until now.`;
  return [own, ...besideIt(props.page, place.value)].join(" ");
});
/** What the place spent, by the list or by the answer that the form asked for, or `null` where nobody knows it. */
const known = computed((): Known | null => {
  if (place.value === null) return null;
  const sum = props.spent?.id === place.value.id ? props.spent.sum : null;
  return figuresAt(props.page, place.value) ?? (sum === null ? null : { spent: sum });
});
const back = computed(() => {
  const read = amount(props.draft.text);
  return "cap" in read && place.value !== null ? `The budget of the ${name.value}: ${exact(read.cap)} ${perOf(place.value.kind)}.` : "";
});
/** What that leaves of the amount in the field, or of the cap that stands while no amount reads. */
const left = computed(() => {
  if (place.value === null) return "";
  const read = amount(props.draft.text);
  const cap = !props.draft.takes && "cap" in read ? read.cap : (stands.value?.cap ?? null);
  return cap === null ? "" : ofLeft(cap, known.value, place.value.kind);
});
const title = computed(() => (props.draft.takes ? "Take a budget away" : props.draft.fixed ? "Change a budget" : "Set a budget"));
// The button that sends and the one that reads anew take each other's place. Where that took the focus, it goes to the
// words on the budget that stands, on which no key does anything.
const standing = ref<HTMLElement | null>(null);
watch(
  () => props.waits === CHANGED,
  () => void nextTick(() => {
    if (document.activeElement === null || document.activeElement === document.body) standing.value?.focus();
  }),
);
const about = computed(() => (props.draft.takes ? `take away the budget of the ${name.value}` : back.value));
</script>

<template>
  <dialog ref="dialog" class="asks budget" :aria-label="title" @cancel.prevent="emit('close')" @close="closed">
    <p ref="words" tabindex="-1">{{ title }}</p>
    <template v-if="!draft.takes"><p v-for="line in doesAt(page, draft.kind)" :key="line" class="router">{{ line }}</p></template>
    <div role="status"><p v-if="late !== null" class="alarm">{{ late }}</p></div>
    <p v-if="draft.fixed"><bdi>{{ name }}</bdi></p>
    <template v-else>
      <label :for="`${id}-kind`">What it caps</label>
      <select :id="`${id}-kind`" :value="draft.kind" @change="(event) => emit('write', { kind: (event.target as HTMLSelectElement).value as Kind })">
        <option v-for="[kind, says] in KINDS" :key="kind" :value="kind">{{ says }}</option>
      </select>
      <label :for="`${id}-place`">Which {{ draft.kind }}</label>
      <select :id="`${id}-place`" :value="draft.id ?? ''" @change="(event) => emit('write', { id: (event.target as HTMLSelectElement).value || null })">
        <option value="">Choose one</option>
        <option v-for="[of, called] in offered" :key="of" :value="of">{{ called }}</option>
      </select>
    </template>
    <p ref="standing" class="stands" tabindex="-1">{{ before }}</p>
    <p v-if="draft.takes">{{ TAKES }}</p>
    <p v-if="draft.takes" class="left">{{ left }}</p>
    <template v-else>
      <label :for="`${id}-amount`">The most that it may spend, as 250usd</label>
      <input :id="`${id}-amount`" type="text" inputmode="text" autocomplete="off" autocapitalize="off" spellcheck="false" :value="draft.text" :aria-describedby="`${id}-why`" @input="(event) => emit('write', { text: (event.target as HTMLInputElement).value })" />
      <p class="back" role="status">{{ back }}</p>
      <p class="left">{{ left }}</p>
      <p>{{ GOES_ON }}</p>
      <details>
        <summary>What else a budget does and does not do</summary>
        <p v-for="line in more" :key="line">{{ line }}</p>
      </details>
    </template>
    <p :id="`${id}-why`" class="why" role="status">{{ waits }}</p>
    <button type="button" @click="emit('close')">Leave it</button>
    <button v-if="waits === CHANGED" type="button" @click="emit('anew')">Read it as it is now</button>
    <Send v-else :about="about" :waits="waits !== null" :class="{ alarm: draft.takes }" @send="(press) => emit('send', press)">{{ draft.takes ? "Take it away" : "Set it" }}</Send>
  </dialog>
</template>

<style>
.budget label { flex-basis: 100%; color: var(--muted); }
.budget details { flex-basis: 100%; margin: 0 0 0.5em; }
.budget :is(select, input) { box-sizing: border-box; width: 100%; font: inherit; color: var(--text); background: var(--raised); border: 1px solid var(--line); border-radius: 4px; padding: 0.4em 0.6em; }
.asks.budget .back { min-height: 1.5em; font-weight: bold; }
/* A field in smaller letters would have a phone zoom into it. */
@media (max-width: 40rem) { .budget :is(select, input) { font-size: max(1em, 16px); } }
</style>
