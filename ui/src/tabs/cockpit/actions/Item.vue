<!-- The item of the inbox that is open (`answering.ts`), as a dialog over the page. It stands outside the
list, so that no move, change or leaving of a row touches it. Where its focus goes stands in `dialog.ts`.

A question that the session asks (`asked.ts`) stands with its choices, each with a button that takes it into the
field, and the person's words answer it. It has no yes of its own.

The words of the item are an agent's, so they stand in boxes beside the buttons and never on one, and a
button says the number of its option alone. The body of the dialog scrolls and its foot stands still, so
the foot always says what the person has not had in sight yet, and why the item takes no answer. Until
every line of every text rested in sight (`sight.ts`), no answer is taken but the refusal of a permission.
Each button that waits says why beside it, which describes it to a reader of the screen. Each button that
sends stands in a row of its own, after the words that it answers with, and keeps its place whatever is
said beside it: a control that moves under the pointer takes no press. What sends a command is the shared control (`Send`), which takes no press
that began before the person could see what it is about. -->
<script setup lang="ts">
import { computed, nextTick, onBeforeUnmount, onMounted, ref, useId, watch } from "vue";

import type { Press } from "../../../api/press.ts";
import { useShell } from "../../../shell/context.ts";
import Send from "../../../shell/send/Send.vue";
import { unseenOf } from "../model/page.ts";
import { NO_QUESTION, NO_TEXT, NO_THEN, type Text } from "../model/rows.ts";
import Words from "../panels/Words.vue";
import { aboutOf, itemNames, itemSaid, offerOf, refuses, TIMES, wordsWait } from "./answer.ts";
import type { Opened, Read } from "./answering.ts";
import { askSaid, chosenIn, pressed } from "./asked.ts";
import { useDialog } from "./dialog.ts";
import { type Lies, Sight } from "./sight.ts";
import type { Where } from "./steer.ts";

/** `where`: what the page knows of the node. `waits`: why the item takes no answer now, or `null`.
 * `draft`: what the person wrote. */
const props = defineProps<{ asked: Opened; stand: Read; where: Where; waits: string | null; draft: string }>();
const emit = defineEmits<{ close: []; draft: [text: string]; answer: [press: Press, choice: number | null]; aside: [press: Press, minutes: number] }>();

const id = useId();
const { dialog, words, closed } = useDialog(
  () => props.asked,
  () => emit("close"),
);

const item = computed(() => (props.stand.at === "read" ? props.stand.item : null));
const answers = computed(() => props.asked.deed === "answer");
const title = computed(() => `${answers.value ? "Answer" : "Put aside"} ${itemSaid(props.asked.row, item.value?.number ?? null, props.where)}`);
const names = computed(() => itemNames(props.asked.row, item.value, props.where));
const offer = computed(() => (item.value !== null && answers.value ? offerOf(item.value) : null));
const attach = computed(() => (item.value?.way.kind === "attach" ? (item.value.way.command ?? null) : null));
const about = computed(() => (item.value === null ? "" : aboutOf(item.value)));
/** What Hive says of the words before the answers: that some are missing or were cut. */
const asks = computed(() => offer.value?.asks ?? null);
const questions = computed(() => asks.value?.read?.questions ?? []);
/** Whether the question of the item stands as its text: where it is no question of the session, where that does not
 * read, and where it holds more than is drawn. */
const asText = computed(() => asks.value === null || asks.value.read === null || asks.value.read.more);
/** The choices that the field holds. */
const chosen = computed(() => (asks.value?.read == null ? [] : chosenIn(asks.value.read, props.draft)));
function pick(question: number, choice: number): void {
  const read = asks.value?.read ?? null;
  if (read === null) return;
  emit("draft", pressed(read, props.draft, question, choice));
  shows();
}
/** Brings the button that sends the field whole into sight where the end of the body cuts it, as in a low window: what
 * the person does next is a press of it. One that lies further down stays where it is, since the person still reads. */
function shows(): void {
  const body = dialog.value?.querySelector(".body");
  const button = body?.querySelector(".own .send > button")?.getBoundingClientRect();
  if (body == null || button === undefined) return;
  const end = body.getBoundingClientRect().top + body.clientTop + body.clientHeight;
  if (button.top < end && button.bottom > end) body.scrollTop += Math.ceil(button.bottom - end);
}
const isPicked = (question: number, choice: number): boolean => chosen.value.some(([q, c]) => q === question && c === choice);
const unseen = computed(() => (item.value === null ? [] : unseenOf(item.value)));

/** What of the item did not rest in sight yet, by its name and where it lies, or `null` until it was
 * measured. */
const rest = ref<{ of: string; lies: Lies }[] | null>(null);
/** The texts of the item, and what Hive says of one that is missing or was cut. */
const texts = (): HTMLElement[] => [...(dialog.value?.querySelectorAll<HTMLElement>("[data-of] :is(.words > p, .cut, .missing)") ?? [])];
const sight = new Sight(useShell().clock, texts, () => {
  const parts = new Map<string, Lies>();
  for (const text of texts()) {
    const of = text.closest<HTMLElement>("[data-of]")!.dataset.of!;
    const lies = sight.unseen(text);
    if (lies !== null && !parts.has(of)) parts.set(of, lies);
  }
  rest.value = [...parts].map(([of, lies]) => ({ of, lies }));
});

/** The dialog scrolled, or a text changed its size. */
const look = (): void => sight.look();

/** A new size of the window, and a zoom, begin the reading again. */
function anew(): void {
  sight.forgets();
  look();
}

let observer: ResizeObserver | null = null;
async function reads(): Promise<void> {
  observer?.disconnect();
  sight.ends();
  sight.forgets();
  rest.value = null;
  await nextTick();
  if (dialog.value === null || offer.value === null) return;
  observer = new ResizeObserver(look);
  for (const text of dialog.value.querySelectorAll("[data-of] .words > p")) observer.observe(text);
  look();
}
watch([about, answers], () => void reads());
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
  observer?.disconnect();
  sight.ends();
});

/** Whether the item has words that the person has to have in sight before an answer. */
const unread = computed(() => rest.value === null || rest.value.length > 0);
/** Whether the item takes an answer here once it was read. */
const takes = computed(() => props.waits === null && offer.value !== null && (offer.value.options.length > 0 || offer.value.words));
/** What brings a text to rest in sight, by where it lies. */
const HOW: Record<Lies, string> = {
  above: "Scroll up to it.",
  below: "Scroll down to it.",
  beside: "Move to it.",
  wide: "Zoom out, as no whole line of it fits.",
  here: "Leave it in sight for a moment.",
};
/** What the foot says of the first text that did not rest in sight yet, and of so many others. */
const unseenYet = (of: string, others: number, lies: Lies): string => `Not seen long enough: ${of}${others === 0 ? "" : ` and ${others} more`}. ${HOW[lies]}`;
const refusal = computed(() => (offer.value?.options.some((option) => refuses(item.value!, option)) ? " A refusal need not wait." : ""));
/** What the foot says is still to be done before an answer. */
const more = computed(() => {
  if (!takes.value || !unread.value) return "";
  const [first, ...others] = rest.value ?? [];
  return `${first === undefined ? "It waits until you have seen the whole item." : unseenYet(first.of, others.length, first.lies)}${refusal.value}`;
});
/** The longest words that the foot may say of this item, for each place where a text may lie. They are drawn
 * and not shown, so the foot has their room from the start: one that grew and shrank with what it says
 * would move its button, and would cover a line of the item or bare one with no scroll. */
const rooms = computed(() => {
  if (offer.value === null || (offer.value.options.length === 0 && !offer.value.words)) return [];
  const { options, answer } = offer.value;
  const last = options.at(-1);
  const longest = last !== undefined ? `what follows option ${last.number}` : answer !== null ? "the answer in force" : "the question";
  const choices = questions.value.map((one) => one.choices.length);
  const most = Math.max(0, ...choices);
  const named = most > 0 ? `choice ${most} of question ${questions.value.length}` : longest;
  const others = 2 * options.length + (answer === null ? 0 : 1) + choices.reduce((sum, count) => sum + 1 + 2 * count, 0);
  return (Object.keys(HOW) as Lies[]).map((lies) => `${unseenYet(named.length > longest.length ? named : longest, others, lies)}${refusal.value}`);
});
/** What a reader of the screen is told once nothing is left to be done. */
const whole = computed(() => (takes.value && !unread.value ? "The whole item was in sight." : ""));

/** Why a button waits, or nothing where it takes a press. */
function why(refusal: boolean): string {
  if (props.waits !== null) return "It takes no answer now, as the foot says.";
  return unread.value && !refusal ? "It waits until the whole item was in sight." : "";
}

/** The texts of an option, each with what is said where it is missing. */
const textsOf = (number: number, text: Text | null, then: Text | null) => [
  { label: null, of: `option ${number}`, text, missing: NO_TEXT },
  { label: "then", of: `what follows option ${number}`, text: then, missing: NO_THEN },
];
</script>

<template>
  <dialog ref="dialog" class="asks item" :aria-label="title" @scroll.capture="look" @cancel.prevent="emit('close')" @close="closed">
    <div class="body" tabindex="0" role="group" aria-label="The item">
      <p ref="words" class="of" tabindex="-1">{{ answers ? "Answer" : "Put aside" }} {{ item === null ? "the item" : `item ${item.number}` }}</p>
      <dl><div v-for="[label, name] in names" :key="label"><dt>{{ label }}</dt><dd><bdi>{{ name }}</bdi></dd></div></dl>
      <template v-if="stand.at === 'read' && offer">
        <p v-if="unseen.length > 0" class="alarm unseen">{{ unseen.join(" ") }}</p>
        <p v-if="offer.only" class="alarm only">{{ offer.only }}<template v-if="attach"> This command attaches to it: <code>{{ attach }}</code></template></p>
        <div class="said">
          <p v-if="asks !== null" class="asks-you">{{ askSaid(asks.read) }}</p>
          <template v-for="(one, q) in questions" :key="q">
            <p class="label">{{ questions.length > 1 ? `Question ${q + 1}` : "The question" }}{{ one.several ? ", more than one may be chosen" : "" }}</p>
            <div v-if="one.header !== null" :data-of="`the name of question ${q + 1}`"><Words :text="one.header" :of="`the name of question ${q + 1}`" /></div>
            <div :data-of="`question ${q + 1}`"><Words :text="one.question" :of="`question ${q + 1}`" /></div>
            <ol v-if="one.choices.length > 0" class="options choices">
              <li v-for="(choice, c) in one.choices" :key="c">
                <p class="label">{{ c + 1 }}.</p>
                <div :data-of="`choice ${c + 1} of question ${q + 1}`"><Words :text="choice.label" :of="`choice ${c + 1} of question ${q + 1}`" /><Words v-if="choice.description !== null" :text="choice.description" :of="`what choice ${c + 1} of question ${q + 1} means`" /></div>
                <div v-if="offer.words" class="does"><button type="button" :aria-pressed="isPicked(q, c)" :aria-label="`Choose ${c + 1} of question ${q + 1}`" @click="pick(q, c)">{{ isPicked(q, c) ? "Chosen" : "Choose" }} {{ c + 1 }}</button></div>
              </li>
            </ol>
          </template>
          <p v-if="asks !== null && asText" class="label">{{ asks.read === null ? "The call" : "The call holds more than stands above" }}</p>
          <div v-if="asText" data-of="the question"><Words v-if="offer.question !== null" :text="offer.question" of="the question" /><p v-else class="missing">{{ NO_QUESTION }}</p></div>
          <ol v-if="offer.options.length > 0" class="options">
            <li v-for="option in offer.options" :key="option.number">
              <template v-for="part in textsOf(option.number, option.text, option.then)" :key="part.of">
                <p class="label">{{ part.label ?? (asks !== null ? "Or give no answer" : `${option.number}.${option.recommended ? " recommended" : ""}`) }}</p>
                <div :data-of="part.of"><Words v-if="part.text !== null" :text="part.text" :of="part.of" /><p v-else class="missing">{{ part.missing }}</p></div>
              </template>
              <div class="does">
                <Send :about="about" :aria-describedby="`${id}-${option.number}`" :waits="why(refuses(stand.item, option)) !== ''" @send="(press) => emit('answer', press, option.number - 1)">{{ asks === null ? `Answer ${option.number}` : "Give no answer" }}</Send>
                <p :id="`${id}-${option.number}`" class="why">{{ why(refuses(stand.item, option)) }}</p>
              </div>
            </li>
          </ol>
          <template v-if="offer.answered !== null"><p class="label">{{ offer.answered }}</p><div v-if="offer.answer !== null" data-of="the answer in force"><Words :text="offer.answer" of="the answer in force" /></div></template>
        </div>
        <div v-if="offer.words" class="own">
          <label>{{ asks === null ? "In your own words" : "Your answer" }} <textarea :value="draft" rows="3" autocomplete="off" @focus="shows" @input="(event) => emit('draft', (event.target as HTMLTextAreaElement).value)" /></label>
          <div class="does">
            <Send :about="about" :aria-describedby="`${id}-own`" :waits="(why(false) || wordsWait(stand.item, draft)) !== null" @send="(press) => emit('answer', press, null)">Send</Send>
            <p :id="`${id}-own`" class="why">{{ why(false) || wordsWait(stand.item, draft) }}</p>
          </div>
        </div>
      </template>
      <template v-else-if="stand.at === 'read'">
        <p>It stays {{ stand.item.state === "answered" ? "answered" : "open" }}, and stands at the end of the list until then.</p>
        <div v-for="time in TIMES" :key="time.minutes" class="does">
          <Send :about="title" :aria-describedby="`${id}-${time.minutes}`" :waits="why(true) !== ''" @send="(press) => emit('aside', press, time.minutes)">For {{ time.words }}</Send>
          <p :id="`${id}-${time.minutes}`" class="why">{{ why(true) }}</p>
        </div>
      </template>
      <p v-else-if="stand.at === 'reading'" role="status">Reading the item.</p>
      <p v-else role="alert" class="alarm">{{ stand.why }} The page asks for it again.</p>
    </div>
    <div class="foot">
      <button type="button" @click="emit('close')">Close</button>
      <p class="alarm" role="status">{{ waits }}</p>
      <p v-if="waits === null" class="alarm more">{{ more }}</p>
      <p v-for="room in rooms" :key="room" class="alarm room" aria-hidden="true">{{ room }}</p>
      <p class="hidden" role="status">{{ whole }}</p>
    </div>
    <!-- Tab goes round in the dialog. Past the last control Firefox goes on at the field, and to no option. -->
    <span class="round" tabindex="0" @focus="words?.focus()" />
  </dialog>
</template>

<style>
/* The words of an item may be many, so it stands higher than a question. Its body scrolls, and its foot
 * keeps the room of what it says, so that nothing moves as that changes. */
.asks.item { width: min(48em, calc(100vw - 1em)); height: 94vh; max-height: 94vh; margin-top: 3vh; padding: 0; overflow: hidden; }
.asks.item[open] { display: flex; flex-flow: column nowrap; align-items: stretch; gap: 0; }
.item .body { flex: 1 1 0; min-height: 0; padding: 0.5em 1em; overflow-y: auto; scrollbar-gutter: stable; }
.item .foot { flex: none; display: grid; grid-template-columns: auto minmax(0, 1fr); align-items: start; gap: 0.5em; min-height: 4em; padding: 0.25em 1em; border-top: 1px solid var(--line); }
.item .foot > p { grid-area: 1 / 2; min-width: 0; margin: 0; }
.item .foot > .room { visibility: hidden; }
.item .said { min-width: 0; }
.item .does { grid-column: 1 / -1; display: flex; flex-wrap: wrap; align-items: flex-start; gap: 0.25em 0.5em; margin: 0.25em 0; }
.item .does .why { flex: 1 1 12em; min-height: 1.5em; margin: 0; color: var(--muted); }
/* A box that is a container would hold the words of a control that sends, which lie over the page. */
.cockpit .item .said { container-type: normal; }
@media (max-width: 30em) { .cockpit .item .said .options li { grid-template-columns: minmax(0, 1fr); } .item .does .why { min-height: 3em; } }
/* The dialog scrolls, so no text in it scrolls in a box of its own. */
.cockpit .item .said .words { max-height: none; }
/* In a window as low as that of a page at four times its size, all of it is the dialog's. */
@media (max-height: 20em) { .asks.item { width: 100vw; max-width: 100vw; height: 100vh; max-height: 100vh; margin: 0; } .item .foot { min-height: 0; padding-block: 0; } }
.item code { overflow-wrap: anywhere; user-select: all; }
/* The field keeps its height, so that the button under it stays where it is. */
.item textarea { display: block; box-sizing: border-box; width: 100%; font: inherit; resize: none; }
</style>
