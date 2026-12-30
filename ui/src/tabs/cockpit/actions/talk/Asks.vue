<!-- What the session asks the person, after the last line of its conversation: each item of the inbox that waits for
it, over the start of its words, with the buttons that open it (`../Answers.vue`). It is the item that Needs you shows,
answered in the same dialog (`Dialogs.vue`) by the same rules, so an answer given in one place is given in both. The
words are an agent's, so they stand in a box as every text of the conversation does.

An item that was answered leaves the list, and what became of the answer stands here until the person puts it away. It
stands in the conversation of its session alone, since the page holds what was asked for in every conversation. A
reader of the screen is told what became of an answer, and that something new waits. -->
<script setup lang="ts">
import { computed } from "vue";

import type { InboxItemView } from "../../../../api/generated.ts";
import { useShell } from "../../../../shell/context.ts";
import Said from "../../../../transcript/list/Said.vue";
import type { Part } from "../../../../transcript/model/row.ts";
import { shortPart } from "../../../../transcript/model/start.ts";
import type { Known } from "../../../../transcript/now/follow.ts";
import type { TalkGiven } from "../../../../transcript/parts.ts";
import type { Whose } from "../../../../transcript/place.ts";
import Answers from "../Answers.vue";
import { isAsked } from "../answer.ts";
import { asksOf } from "../asked.ts";
import { commandsOf, isOver, wordsOf } from "../commands.ts";
import { ALARMS, titleOf } from "../steer.ts";
import { overItem } from "./asks.ts";
import { rowOf } from "./row.ts";
import { useAsks } from "./useAsks.ts";

const props = defineProps<{ whose: Whose; known: Known | null; behind: boolean; talk: TalkGiven["talk"] }>();
const shell = useShell();
const commands = commandsOf(shell);
const { items, unread } = useAsks(shell, () => props);

/** The words of an item: what the session asks, where that reads, and else the question of the item. */
function wordsOfItem(item: InboxItemView): { text: string; cut: boolean } | null {
  const question = item.said?.question;
  if (question == null) return null;
  const asks = isAsked(item) && !question.cut ? asksOf(question.text) : null;
  return asks === null ? question : { text: asks.questions.map((one) => [one.question.words, ...one.choices.map((choice, place) => `  ${place + 1}. ${choice.label.words}`)].join("\n")).join("\n"), cut: false };
}

const rows = computed(() => {
  const row = props.known === null ? null : rowOf(props.known);
  return items.value.map((item) => {
    const words = wordsOfItem(item);
    const part: Part | null = words === null ? null : { of: "what the session asks", text: { ...words, bytes: 0, masked: 0 }, fields: null, folds: true, mono: false };
    return { item: item.item, state: item.state, over: overItem(item), part, goesOn: part !== null && (part.text.cut || shortPart(part).start !== null), row };
  });
});
/** What became of the answers whose items left the list. That of a stop or an interrupt stands over the field. */
const answered = computed(() => commands.ofAnswers(props.whose.session));
const news = computed(() => {
  const said = commands.news.value;
  return said?.panel === "conversation" && said.of === props.whose.session ? said.text : rows.value.length > 0 ? "The session waits for you, after the last line of the conversation." : "";
});
</script>

<template>
  <div class="talk-asks">
    <p class="hidden" role="status">{{ news }}</p>
    <article v-for="row in rows" :key="row.item" class="row asks-row" :data-ask="row.item">
      <header class="by"><p><span class="who">{{ row.over }}</span></p></header>
      <Said v-if="row.part !== null" :part="row.part" :short="true" />
      <p v-if="row.goesOn" class="note">It goes on. Answer opens it.</p>
      <p v-if="row.part === null" class="problem">Hive does not hold the words of this item.</p>
      <Answers :id="row.row?.id ?? null" place="conversation" :item="row.item" :state="row.state" :name="row.row?.name" :run="row.row?.run" :node="null" />
    </article>
    <p v-if="unread" class="problem" role="status">What waits for you in this session was not read. The page asks again.</p>
    <p v-for="[on, held] in answered" :key="on" class="became">
      <span :class="ALARMS.includes(held.stand.at) ? 'problem' : 'note'">{{ titleOf(held.action) }} <bdi>{{ held.who }}</bdi>: {{ wordsOf(held) }}</span>
      <template v-if="isOver(held)">{{ " " }}<button type="button" @click="commands.putAway(on)">Put away</button></template>
    </p>
  </div>
</template>

<style>
.talk-asks .asks-row { border-left: 3px solid var(--alarm-text); padding-left: 0.75em; margin-bottom: 1em; }
.talk-asks .asks-row .who, .talk-asks .steer .alarm { color: var(--alarm-text); }
.talk-asks > .hidden { position: absolute; width: 1px; height: 1px; margin: 0; overflow: hidden; clip-path: inset(50%); white-space: nowrap; }
/* The buttons of an item, as in the Cockpit (`../Steer.vue`). */
.talk-asks .steer { display: flex; flex-wrap: wrap; align-items: center; gap: 0.25em 0.5em; margin: 0.25em 0; }
.talk-asks .steer .became { flex-basis: 100%; }
</style>
