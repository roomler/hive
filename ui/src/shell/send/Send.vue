<!-- The one control that sends a command: a button that takes a press only where the person meant it
(`guard.ts`). It gives the press with `send`, and the client asks for it with the command
(`Api.command`), so an element that is no such control sends none.

`about` is what the person judged before the press, in words: the question of an item with its
choices, the name of the agent that is stopped. Where it changes under the control, the control takes
no press for a moment. What the person writes in the same form is not part of it.

`waits` is a control that takes no press now, as while a command is on its way: it keeps the focus and
says that it is disabled. With `submit` it is the button of the form around it, and Enter in a field
of the form is a press of it.

The press is used for its command in the handler of `send` at once: after it, and after anything that
the handler waits for, it sends nothing (`press.ts`).

A press that sends nothing is said beside the control, whatever its reason: one that came too soon, so
that the person presses again, and the second one of a double click or of a held key, whose command
was sent. Each such press is said anew, also where the words of the one before still stand. The words
lie over the page, under the control or above it: in the page they would push what stands beside them,
and a control at the right end of its line from under the pointer. They follow the control as it
moves. They go after a while, and as the pointer moves onto them, so that they keep nobody from what
they lie over. An element around the control that has a `transform` would take them out of their
place. -->
<script setup lang="ts">
import { onBeforeUnmount, onMounted, ref, shallowRef, watch } from "vue";

import type { Press } from "../../api/press.ts";
import { useShell } from "../context.ts";
import { type Box, Guard } from "./guard.ts";

/** How long the words of a press that sent nothing stand: long enough to read them twice, and no
 * longer, since they lie over the page. */
const SAID_MS = 6_000;

const props = defineProps<{ about: string; waits?: boolean; submit?: boolean }>();
const emit = defineEmits<{ send: [press: Press] }>();
defineOptions({ inheritAttrs: false });

const { clock } = useShell();
const guard = new Guard(clock);
/** What is said of the last press that sent nothing, and how many were said before it. */
const said = shallowRef<{ why: "early" | "again"; nth: number } | null>(null);
const button = ref<HTMLButtonElement | null>(null);
/** Where the button stands in the window. */
const box = shallowRef<Box | null>(null);

let forget: (() => void) | null = null;
/** What was said of the presses before says nothing of what comes. */
function hush(): void {
  forget?.();
  said.value = null;
}

function say(why: "early" | "again"): void {
  const nth = (said.value?.nth ?? 0) + 1;
  hush();
  said.value = { why, nth };
  forget = clock.after(SAID_MS, hush);
}

/** The place of the words: at the edge of the button, on the side on which the window has more room. */
function place(): Record<string, string> {
  const { left, top, right, bottom } = box.value!;
  const leftwards = left + right > window.innerWidth;
  const upwards = top + bottom > window.innerHeight;
  return {
    left: `${leftwards ? right : left}px`,
    top: `${upwards ? top : bottom}px`,
    maxWidth: leftwards ? `${right}px` : `calc(100vw - ${left}px)`,
    transform: `translate(${leftwards ? "-100%" : "0"}, ${upwards ? "calc(-100% - 0.25em)" : "0.25em"})`,
  };
}

let stop: (() => void) | null = null;
onMounted(() => (stop = guard.watch(window, button.value!, (stands) => (box.value = stands))));
onBeforeUnmount(() => {
  stop?.();
  forget?.();
});

watch(
  () => props.about,
  () => {
    guard.renew();
    hush();
  },
);

function clicked(event: MouseEvent): void {
  // The control sends its command itself, and no form around it is ever sent.
  event.preventDefault();
  if (props.waits) return;
  const taken = guard.take(event, props.about);
  if (typeof taken === "string") {
    // The repeats of a key are one press, and leave what is said of it.
    if (taken === "held" || taken === "kept") {
      const why = taken === "held" ? "early" : "again";
      if (said.value?.why !== why) say(why);
    } else say(taken);
    return;
  }
  hush();
  try {
    emit("send", taken);
  } finally {
    taken.end();
  }
}
</script>

<template>
  <span class="send">
    <button v-bind="$attrs" ref="button" :type="submit ? 'submit' : 'button'" :aria-disabled="waits ? 'true' : undefined" @click="clicked"><slot /></button>
    <span v-if="said?.why === 'early'" :key="said.nth" role="alert" :style="place()" @pointermove="hush">Not sent: that was too soon. Press again.</span>
    <span v-else-if="said" :key="said.nth" role="status" :style="place()" @pointermove="hush">Sent once: the press that followed sent nothing more.</span>
  </span>
</template>

<style scoped>
.send { display: inline-flex; align-items: baseline; max-width: 100%; }
/* Out of the flow and of every box that scrolls, so that the words change the place of nothing. */
.send > [role] { position: fixed; z-index: 1; width: max-content; white-space: normal; padding: 0.25em 0.5em; color: var(--text); background: var(--raised); border: 1px solid var(--line); border-radius: 4px; }
</style>
