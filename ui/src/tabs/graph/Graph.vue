<!-- The Execution graph: the list of runs where the address names none, which it says where the
address names something else, else the run of the address
as a tree of cards, with the card that the address names open beside it. It reads its place from
the address and writes it there (`./place.ts`), and finds the cards of other kinds by a glob import
of their folders (`./kinds.ts`). A run is followed by a component keyed by its id, so a change of
run stops the following of the run before and starts anew. -->
<script setup lang="ts">
import { computed, ref } from "vue";

import { useShell } from "../../shell/context.ts";
import { type CardKind, collect } from "./kinds.ts";
import Run from "./parts/Run.vue";
import Runs from "./parts/Runs.vue";
import { namesOf, placeOf } from "./place.ts";

const shell = useShell();
const place = computed(() => placeOf(shell.within.value));
const modules = import.meta.glob<{ kind: CardKind }>("./cards/*/card.ts", { eager: true });
const kinds: CardKind[] = collect(modules);
/** Whether the list shows the empty runs too, as the person asked: kept while the tab is open, also
 * while a run is drawn in the place of the list. */
const whole = ref(false);

/** Goes to a run, with no card open. */
function pick(run: string): void {
  shell.goWithin(namesOf({ run, card: null }));
}
/** Opens a card of the run that is drawn, or goes back to the run with `null`. */
function open(card: string | null): void {
  const run = place.value.run;
  if (run !== null) shell.goWithin(namesOf({ run, card }));
}
</script>

<template>
  <p v-if="place.unknown" class="problem" role="status">The address names no run. Pick one from the list.</p>
  <Runs v-if="place.run === null" :whole="whole" @pick="pick" @whole="whole = true" />
  <Run v-else :key="place.run" :run="place.run" :card="place.card" :kinds="kinds" @open="open" />
</template>
