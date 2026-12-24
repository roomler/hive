<!-- The declared standing rules, as a dialog over the page, to be read whole and then confirmed as a whole.

A text of a file stands in a line of its own with a bar beside it, which only the page draws, so that none
looks like Hive's own words. Until every line rested in sight (`../sight.ts`) the way to a yes waits, and
the foot says so. The yes is two steps: the button at the foot asks, and the answer to that question is the
control that sends (`Send`), which takes no press that began before the question stood. Nothing in the
dialog takes a text, so nothing that is pasted answers. -->
<script setup lang="ts">
import { computed, nextTick, onBeforeUnmount, onMounted, ref, watch } from "vue";

import type { Press } from "../../../../api/press.ts";
import { useShell } from "../../../../shell/context.ts";
import Send from "../../../../shell/send/Send.vue";
import { useDialog } from "../dialog.ts";
import { type Lies, Sight } from "../sight.ts";
import { CHANGED } from "./confirming.ts";
import type { Shown } from "./says.ts";

/** `over`: what is said over the rules. `waits`: why they take no yes, or `null`. */
const props = defineProps<{ shown: Shown; over: string | null; waits: string | null }>();
const emit = defineEmits<{ close: []; anew: []; confirm: [press: Press] }>();

const { dialog, words, closed } = useDialog(
  () => props.shown,
  () => emit("close"),
);
/** Whether the person asked to confirm, so that the question stands. */
const asks = ref(false);
const question = ref<HTMLElement | null>(null);
/** Whether the window was too small for the whole question, which counts what a yes takes out. Other rules
 * have a question of their own. */
const small = ref(false);

/** Where the first line lies that did not rest in sight yet: `null` where each did, and `undefined` until it
 * was measured. */
const rest = ref<Lies | null | undefined>(undefined);
const lines = (): HTMLElement[] => [...(dialog.value?.querySelectorAll<HTMLElement>(".body > .line") ?? [])];
const sight = new Sight(useShell().clock, lines, () => {
  rest.value = null;
  for (const line of lines()) {
    const lies = sight.unseen(line);
    if (lies !== null) {
      rest.value = lies;
      return;
    }
  }
});
const look = (): void => sight.look();
/** A new size of the window, and a zoom, begin the reading again. */
function anew(): void {
  small.value = false;
  sight.forgets();
  look();
}
async function reads(): Promise<void> {
  sight.ends();
  sight.forgets();
  rest.value = undefined;
  asks.value = small.value = false;
  await nextTick();
  if (dialog.value !== null) look();
}
watch(() => props.shown, reads);
onMounted(() => {
  window.addEventListener("resize", anew);
  window.visualViewport?.addEventListener("resize", anew);
  window.visualViewport?.addEventListener("scroll", look);
  void reads();
});
onBeforeUnmount(() => {
  window.removeEventListener("resize", anew);
  window.visualViewport?.removeEventListener("resize", anew);
  window.visualViewport?.removeEventListener("scroll", look);
  sight.ends();
});

const HOW: Record<Lies, string> = {
  above: "Scroll up to what you have not seen.",
  below: "Scroll down to the end.",
  beside: "Move to what stands beside.",
  wide: "Zoom out, as no whole line fits.",
  here: "Leave it in sight for a moment.",
};
/** Why the button that asks waits, or nothing. */
const why = computed(() => {
  if (props.waits !== null) return props.waits;
  if (small.value) return "The question does not fit in this window. Make it larger, or zoom out.";
  if (rest.value === null) return "";
  return `It waits until you have seen all of it.${rest.value === undefined ? "" : ` ${HOW[rest.value]}`}`;
});

async function ask(): Promise<void> {
  if (why.value !== "") return;
  asks.value = true;
  await nextTick();
  // What does not fit is cut off, so a question that is not whole takes no yes.
  const [foot, frame] = [question.value?.parentElement, dialog.value].map((part) => part?.getBoundingClientRect());
  if (foot === undefined || frame === undefined) return;
  small.value = foot.top < frame.top || foot.bottom > frame.bottom;
  if (!small.value) question.value?.focus();
}
// What takes the yes away takes its question away as well, and the person goes on at the first words.
watch(why, async (now) => {
  if (now === "" || !asks.value) return;
  asks.value = false;
  await nextTick();
  words.value?.focus();
});
</script>

<template>
  <dialog ref="dialog" class="asks rules" aria-label="The standing rules" @scroll.capture="look" @cancel.prevent="emit('close')" @close="closed">
    <div class="body" tabindex="0" role="group" aria-label="What your files declare">
      <p ref="words" class="of" tabindex="-1">The standing rules that your files declare</p>
      <p v-if="over !== null" class="alarm" role="alert">{{ over }}</p>
      <template v-for="(line, at) in shown.lines" :key="at">
        <hr v-if="line === null" />
        <p v-else-if="'words' in line" class="line text" role="group" aria-label="A text of a file" dir="ltr"><bdi>{{ line.words }}</bdi></p>
        <p v-else class="line">{{ line.says }}</p>
      </template>
    </div>
    <div class="foot">
      <button type="button" @click="emit('close')">Close</button>
      <template v-if="asks">
        <p ref="question" tabindex="-1">{{ shown.asked }}</p>
        <Send :about="shown.asked" @send="(press) => emit('confirm', press)">Confirm the standing rules</Send>
      </template>
      <template v-else>
        <button v-if="waits === CHANGED" type="button" @click="emit('anew')">Read them as they are now</button>
        <button v-else type="button" aria-describedby="rules-why" :aria-disabled="why !== ''" @click="ask">Confirm…</button>
        <p id="rules-why" class="alarm" role="status">{{ why }}</p>
      </template>
    </div>
    <span class="round" tabindex="0" @focus="words?.focus()" />
  </dialog>
</template>

<style>
.asks.rules { width: min(52em, calc(100vw - 1em)); height: 94vh; max-height: 94vh; margin-top: 3vh; padding: 0; overflow: hidden; }
.asks.rules[open] { display: flex; flex-flow: column nowrap; align-items: stretch; gap: 0; }
.rules .body { flex: 1 1 0; min-height: 0; padding: 0.5em 1em; overflow-y: auto; scrollbar-gutter: stable; }
.rules .body > .line { margin: 0 0 0.25em; line-height: 1.4; }
/* The bar is drawn by the page alone, and the text of a file never reaches it. A row that goes on with a long
   text stands further in than its first one, so that it never looks like the next text. */
.rules .body > .text { margin-left: 1em; padding-left: 2.5em; text-indent: -2em; border-left: 3px solid var(--line); font-family: var(--mono); white-space: pre-wrap; overflow-wrap: anywhere; }
.rules .body > hr { margin: 0.75em 0; border: 0; border-top: 1px solid var(--line); }
/* The foot keeps its height, so that nothing over it moves as what it says changes. */
.rules .foot { flex: none; box-sizing: border-box; display: flex; flex-wrap: wrap; align-items: baseline; gap: 0.25em 0.75em; min-height: 6em; padding: 0.5em 1em; border-top: 1px solid var(--line); }
.rules .foot > p { flex: 1 1 16em; min-width: 0; margin: 0; }
@media (max-height: 20em) { .asks.rules { width: 100vw; max-width: 100vw; height: 100vh; max-height: 100vh; margin: 0; } .rules .foot { min-height: 0; } }
</style>
