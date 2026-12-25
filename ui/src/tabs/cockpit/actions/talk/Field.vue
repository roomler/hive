<!-- The field for a prompt, in the foot of the conversation of a session. Enter sends, by the table of the keys
(`keys.ts`), and so does the button, and Shift with Enter begins a line. The field takes several lines and grows with
them. What was typed is held for the page (`prompts.ts`): it stands also after a move to another place, and a prompt
that was not sent goes back into the field, with the reason in the words of the daemon.

Where the session takes no prompt, the reason stands in the place of the field (`takes.ts`), and beside it what the
person had written, to be copied.

Over the field stands what became of an interrupt or a stop (`Steers.vue`), until the person puts it away. The line
under it always says something, so that the buttons keep their place: why the last prompt was not sent, why the
button waits, or which key sends. The button is the shared control that sends a command (`Send`),
and Enter in the field is a press of it. -->
<script setup lang="ts">
import { computed, ref, useId } from "vue";

import type { Press } from "../../../../api/press.ts";
import { shownNow } from "../../../../shell/clock.ts";
import { useShell } from "../../../../shell/context.ts";
import Send from "../../../../shell/send/Send.vue";
import type { Known } from "../../../../transcript/now/follow.ts";
import type { TalkGiven } from "../../../../transcript/parts.ts";
import type { Whose } from "../../../../transcript/place.ts";
import { commandsOf, wordsOf } from "../commands.ts";
import { ALARMS } from "../steer.ts";
import Dialogs from "./Dialogs.vue";
import { doesOf } from "./keys.ts";
import { promptsOf } from "./prompts.ts";
import { useStartedBy } from "./session.ts";
import Steers from "./Steers.vue";
import { closedOf, inTurn, NOT_KNOWN } from "./takes.ts";
import { useAsks } from "./useAsks.ts";
import { ASKED, EMPTY, IN_TURN, notSent, STILL_RUNS, waitsOf } from "./words.ts";

const props = defineProps<{ whose: Whose; known: Known | null; behind: boolean; talk: TalkGiven["talk"] }>();
const shell = useShell();
const prompts = promptsOf(shell);
const commands = commandsOf(shell);
const by = useStartedBy(shell, () => props);
const { items } = useAsks(shell, () => props);

const id = useId();
const form = ref<HTMLFormElement | null>(null);
const session = computed(() => props.whose.session);
/** Whether the person writes on a keyboard of the screen, where Enter begins a line. */
const touch = typeof window.matchMedia === "function" && window.matchMedia("(hover: none) and (pointer: coarse)").matches;

const closed = computed(() => closedOf(props.whose, props.known, by.value ?? null) ?? (by.value === undefined ? NOT_KNOWN : null));
const draft = computed(() => (props.whose.agent === null ? prompts.draft(session.value) : ""));
/** The last command on the session beside its prompts, from here or from the Cockpit. */
const command = computed(() => (props.whose.agent === null ? (commands.held.value.get(session.value) ?? null) : null));
/** Whether the session goes on after an interrupt, with a prompt that waited behind the turn. */
const goesOn = computed(() => command.value?.action === "interrupt" && command.value.stand.at === "taken" && prompts.sent(session.value).some((one) => one.stand.at !== "taken"));
const busy = computed(() => prompts.sending(session.value) || command.value?.stand.at === "sending");
const waits = computed(() => waitsOf(draft.value, busy.value));
const refused = computed(() => prompts.refused(session.value));
const HOW = touch ? "Enter begins a line, and the button sends." : "Enter sends. Shift and Enter begin a line.";
/** What the line under the field says. That the field is empty is seen. */
const line = computed(() => {
  if (refused.value !== null) return { words: notSent(refused.value), alarm: true };
  if (waits.value !== null && waits.value !== EMPTY) return { words: waits.value, alarm: false };
  if (items.value.some((item) => item.state === "open")) return { words: ASKED, alarm: false };
  return { words: props.known !== null && inTurn(props.known.session) ? `${HOW} ${IN_TURN}` : HOW, alarm: false };
});
/** What the button is about: whose session takes the prompt. What the person writes is no part of it. */
const about = computed(() => `a prompt to the session ${session.value}`);

function pressed(event: KeyboardEvent): void {
  if (doesOf(event, touch) === null) return;
  // Enter begins no line here, also where the prompt waits or the key is held.
  event.preventDefault();
  if (!event.repeat) form.value?.querySelector<HTMLButtonElement>("button[type=submit]")?.click();
}

function send(press: Press): void {
  const { known, talk } = props;
  if (known !== null) void prompts.send(press, session.value, talk.held, shownNow(known.at, known.taken, shell.clock));
}
</script>

<template>
  <form ref="form" class="talk" @submit.prevent>
    <p v-if="command !== null" class="became" role="status">
      <span :class="ALARMS.includes(command.stand.at) ? 'problem' : 'note'">{{ wordsOf(command) }}{{ goesOn ? ` ${STILL_RUNS}` : "" }}</span>
      <template v-if="command.stand.at !== 'sending'">{{ " " }}<button type="button" @click="commands.putAway(session)">Put away</button></template>
    </p>
    <p v-if="closed !== null" class="closed">{{ closed }}</p>
    <template v-if="closed === null || draft !== ''">
      <label :for="id">{{ closed === null ? "Prompt" : "What you wrote and did not send" }}</label>
      <textarea :id="id" rows="2" autocomplete="off" :value="draft" :readonly="closed !== null" :aria-describedby="closed === null ? `${id}-line` : undefined" @input="(event) => prompts.writes(session, (event.target as HTMLTextAreaElement).value)" @keydown="pressed" />
    </template>
    <p v-if="closed === null" :id="`${id}-line`" :class="['why', { problem: line.alarm }]" role="status">{{ line.words }}</p>
    <div v-if="closed === null && known !== null" class="under">
      <Steers :known="known" :busy="busy" />
      <Send submit :about="about" :waits="waits !== null" @send="send">Send</Send>
    </div>
    <Dialogs />
  </form>
</template>

<style>
.talk { display: grid; gap: 0.25em; padding: 0.25em 0; }
.talk label { color: var(--muted); font-size: 0.9em; }
/* It grows with what is written, up to a third of the window, and scrolls from there. */
.talk textarea { box-sizing: border-box; width: 100%; min-height: 3.5em; max-height: 33vh; field-sizing: content; resize: vertical; font: inherit; color: var(--text); background: var(--raised); border: 1px solid var(--line); border-radius: 4px; padding: 0.4em 0.6em; overflow-wrap: anywhere; unicode-bidi: plaintext; }
.talk .under { display: flex; flex-wrap: wrap; align-items: flex-start; justify-content: space-between; gap: 0.25em 1em; }
.talk p { min-width: 0; margin: 0; overflow-wrap: anywhere; }
.talk .why { min-height: 1.5em; }
.talk .why:not(.problem), .talk .closed { color: var(--muted); }
.talk [aria-disabled="true"] { cursor: default; color: var(--muted); }
/* The foot is higher with the field in it, so a line that takes the focus keeps clear of it. */
:root:has(.conversation .talk textarea) { scroll-padding-bottom: 14em; }
/* A field in smaller letters would have a phone zoom into it. */
@media (max-width: 40rem) { .talk textarea { font-size: max(1em, 16px); } }
</style>
