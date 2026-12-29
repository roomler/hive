<!-- The items of a conversation as a list that is drawn in part: the rows near the window, and in the place
of the others their room (`./reading.ts`). It is a feed of WAI-ARIA, whose items a reader of the screen
walks one by one: as the reader moves, the page scrolls, and the rows after are drawn. How many items there
are is not known, since the harness writes more, so no item says it.

The row that holds the focus stays drawn wherever the page is scrolled to, so the focus is never lost and
the next key goes on from it. Near the start of what is held the list asks for the lines before it. -->
<script setup lang="ts">
import { computed, nextTick, onBeforeUnmount, onMounted, reactive, ref, shallowRef, watch } from "vue";

import { useShell } from "../../shell/context.ts";
import type { Conversation } from "../read/follow.ts";
import Item from "./Item.vue";
import { goesTo, TAKES } from "./keys.ts";
import { type Port, Reading } from "./reading.ts";

/** `over`: how much of the window, from its top, the line that stays in sight covers. */
const props = defineProps<{ of: Conversation; zone: string; today: string; over: () => number }>();
const emit = defineEmits<{ older: []; below: [count: number] }>();

/** How long a jump holds against a glide of the browser that began before it. No glide lasts as long, and a drag of
 * the bar, of which a browser may tell the page nothing, waits no longer. So long as well may a move of the page be
 * that of a key, the wheel or a finger. */
const HOLD_MS = 1_000;

/** How many rows are drawn before the list was measured once. */
const FIRST = 30;

const { clock } = useShell();
const { held } = props.of;
const reading = new Reading();
const list = ref<HTMLElement | null>(null);
/** The rows that are drawn, by their numbers. */
const drawn = shallowRef<number[]>([]);
/** The items that the person opened. */
const opened = reactive(new Set<string>());
/** The row that holds the focus, or `null`. */
let focused: number | null = null;
let epoch = held.epoch;

/** The rows, and the room of those between them. */
const pieces = computed(() => {
  void props.of.changes.value;
  void measured.value;
  const { heights } = reading;
  const found: ({ key: string; room: number } | { key: string; row: number })[] = [];
  let last = heights.first;
  const room = (to: number): void => {
    const between = heights.top(to) - heights.top(last);
    if (to > last) found.push({ key: `room-${found.length === 0 ? "first" : to === heights.end ? "last" : "between"}`, room: between });
  };
  for (const row of drawn.value) {
    if (row < held.first || row >= held.end) continue;
    room(row);
    found.push({ key: held.at(row).id, row });
    last = row + 1;
  }
  room(heights.end);
  return found;
});

/** Takes what came since, and chooses the rows. While the page follows the end, the oldest items go where
 * there are too many: nobody reads there, and none of them holds the focus. */
function takes(): void {
  if (epoch === held.epoch) props.of.bounds(reading.follows, focused);
  if (epoch !== held.epoch) {
    epoch = held.epoch;
    focused = null;
    opened.clear();
    reading.begin(held.first, held.end - held.first);
    held.inserted();
    return;
  }
  const inserted = held.inserted();
  reading.grew(held.first, held.end - inserted.length);
  for (const row of inserted) {
    reading.inserted(row);
    if (focused !== null && row <= focused) focused += 1;
  }
}

function chosen(): void {
  const { from, to } = reading.drawn;
  const rows: number[] = [];
  if (focused !== null && focused < from) rows.push(focused);
  for (let row = from; row < to; row += 1) rows.push(row);
  if (focused !== null && focused >= to) rows.push(focused);
  if (rows.length !== drawn.value.length || rows.some((row, n) => row !== drawn.value[n])) drawn.value = rows;
  emit("below", reading.below);
}

/** The window over the list, below the line that stays at its top, once the list is drawn. */
const port: Port = {
  scrolled: () => window.scrollY,
  below: () => document.documentElement.scrollHeight - window.innerHeight - window.scrollY,
  height: () => window.innerHeight - props.over(),
  start: () => list.value!.getBoundingClientRect().top - props.over(),
  to: (y) => window.scrollTo({ top: y, behavior: "instant" }),
};

/** Asks for older lines where the start of what is held is near, above the window, or where all of it is in
 * sight. A person who went to the top of the page has the start in sight and the button above it: lines that
 * came there by themselves would move the page away from what they went for. */
function reaches(): void {
  const start = port.start();
  if (props.of.older.value === "some" && start > -port.height() && (start <= 0 || reading.follows)) emit("older");
}

/** Moves as the rows are measured, which changes the room of those that are not drawn. */
const measured = ref(0);
let observer: ResizeObserver | null = null;
let changes: MutationObserver | null = null;
/** The rows that are drawn, by their elements, as they were measured last. */
let seen = new Map<Element, number>();

function measure(root: HTMLElement): void {
  const now = new Map<Element, number>();
  for (const row of root.children) {
    const at = (row as HTMLElement).dataset.row;
    if (at !== undefined) now.set(row, Number(at));
  }
  for (const row of seen.keys()) if (!now.has(row)) observer?.unobserve(row);
  for (const [row, at] of now) {
    if (!seen.has(row)) observer?.observe(row);
    reading.heights.set(at, row.getBoundingClientRect().height);
  }
  seen = now;
  measured.value += 1;
}

/** The most turns of `settle`. */
const TURNS = 6;
let settling = false;
let again = false;

/** Measures the rows that are drawn, and puts the page where the person reads. Rows that turn out lower
 * than they were taken to be leave room for others, so it goes on until the same rows stay. It is done
 * before the browser draws the page, so no step of it is seen. */
async function settle(): Promise<void> {
  again = true;
  if (settling) return;
  settling = true;
  try {
    for (let turn = 0; again && turn < TURNS; turn += 1) {
      again = false;
      await nextTick();
      if (list.value === null) return;
      measure(list.value);
      await nextTick();
      if (list.value === null) return;
      reading.settle(port);
      const before = drawn.value;
      chosen();
      if (drawn.value !== before) again = true;
    }
  } finally {
    settling = false;
  }
  reaches();
}

/** The page was scrolled. */
function scrolled(): void {
  if (list.value === null) return;
  reading.scrolled(port, byHand());
  const before = drawn.value;
  chosen();
  if (drawn.value !== before) void settle();
  else reaches();
}

/** The size of a row, of the page or of the window changed. */
const resized = (): void => void settle();

/** Something on the page changed. What stands outside the list may have made the page lower, and may make it high
 * again before anything tells of its size, so the page is looked at now. That is for a page that follows its end
 * alone: elsewhere no end is lost by it. Changes within the list are passed over for the cost alone: its rows are
 * measured in the turn in which they are drawn. */
function touched(changes: MutationRecord[]): void {
  const root = list.value;
  if (!reading.follows || root === null || changes.every(({ target }) => root.contains(target))) return;
  if (!settling && epoch === held.epoch) reading.scrolled(port, byHand(), true);
  void settle();
}

watch(
  () => props.of.changes.value,
  () => {
    // A move of the person whose event has not come yet is theirs as well: it is taken before the rows change.
    if (list.value !== null && epoch === held.epoch) reading.scrolled(port, byHand());
    takes();
    if (list.value !== null) reading.look(port);
    chosen();
    void settle();
  },
);

/** Opens the text of an item, or folds it. One that is opened is read from where it stands, also at the
 * end of the page, and one that is folded from its start. */
function toggle(row: number): void {
  const { id } = held.at(row);
  if (opened.delete(id)) reading.toRow(row);
  else {
    opened.add(id);
    reading.stay(port);
  }
  void settle();
}

function rowOfTarget(target: EventTarget | null): number | null {
  const row = target instanceof Element ? target.closest<HTMLElement>("[data-row]") : null;
  return row === null ? null : Number(row.dataset.row);
}

let cancelHold: (() => void) | null = null;
/** When the person last used what a page is moved with. */
let used = Number.NEGATIVE_INFINITY;
const byHand = (): boolean => clock.now() - used < HOLD_MS;

/** The person moves the page by themselves, or no glide runs any more. */
function freed(): void {
  cancelHold?.();
  cancelHold = null;
  reading.freed();
}

/** Where the finger was last, from the top of the window. */
let finger = 0;

/** Whether the wheel or a finger turns the page down. */
function turnsDown(event: Event): boolean {
  if (event.type === "wheel") return !(event as WheelEvent).ctrlKey && (event as WheelEvent).deltaY > 0;
  if (!("touches" in event)) return false;
  const was = finger;
  finger = (event as TouchEvent).touches[0]?.clientY ?? 0;
  return event.type === "touchmove" && finger < was;
}

/** The person used a key, the wheel, a finger or a pointer, which may move the page. A turn down where the end is in
 * sight moves nothing, so no scroll tells of it. A key that would do so is the browser's, and is not read here. */
function uses(event: Event): void {
  used = clock.now();
  freed();
  if (list.value !== null && turnsDown(event)) reading.down(port);
}

/** Goes to the start of the page, or to its end and follows it. */
function jumps(place: "start" | "end"): void {
  freed();
  reading.jump(port, place);
  cancelHold = clock.after(HOLD_MS, freed);
  chosen();
  void settle();
}
defineExpose({ toEnd: () => jumps("end") });
/** What the person moves the page with, beside the keys. A click may come without a pointer, as from a reader of
 * the screen. Each is heard before the button that it is on, which may begin a jump of its own. */
const MOVES = ["wheel", "touchstart", "touchmove", "pointerdown", "click"] as const;

/** Goes to the start of the page or to its end, where the key says so. */
function pressed(event: KeyboardEvent): void {
  uses(event);
  const place = goesTo(event, event.target instanceof Element && event.target.closest(TAKES) !== null);
  if (place === null || list.value === null) return;
  event.preventDefault();
  jumps(place);
}

takes();
drawn.value = Array.from({ length: Math.min(FIRST, held.end - held.first) }, (_, n) => Math.max(held.first, held.end - FIRST) + n);

let restoration: ScrollRestoration = "auto";
onMounted(() => {
  // The view opens at the end, also on a reload, and not where the browser last left the page.
  restoration = window.history.scrollRestoration;
  window.history.scrollRestoration = "manual";
  observer = new ResizeObserver(resized);
  // What stands above and below the list grows as well: whose conversation it is comes after its items.
  observer.observe(document.body);
  changes = new MutationObserver(touched);
  changes.observe(document.body, { subtree: true, childList: true, characterData: true, attributes: true });
  window.addEventListener("scroll", scrolled, { passive: true });
  window.addEventListener("resize", resized);
  window.addEventListener("keydown", pressed);
  for (const move of MOVES) window.addEventListener(move, uses, { capture: true, passive: true });
  void settle();
});
onBeforeUnmount(() => {
  window.history.scrollRestoration = restoration;
  window.removeEventListener("scroll", scrolled);
  window.removeEventListener("resize", resized);
  window.removeEventListener("keydown", pressed);
  for (const move of MOVES) window.removeEventListener(move, uses, { capture: true });
  freed();
  observer?.disconnect();
  changes?.disconnect();
});
</script>

<template>
  <div ref="list" class="items" role="feed" aria-label="What was said, oldest first" :aria-busy="of.older.value === 'loading'" @focusin="focused = rowOfTarget($event.target)" @focusout="focused = rowOfTarget($event.relatedTarget)">
    <template v-for="piece in pieces" :key="piece.key">
      <div v-if="'room' in piece" class="room" :style="{ height: `${piece.room}px` }" />
      <Item
        v-else
        :data-row="piece.row"
        :item="held.at(piece.row)"
        :tool="held.toolOf(held.at(piece.row))"
        :place="piece.row - held.first + 1"
        :open="opened.has(piece.key)"
        :zone="zone"
        :today="today"
        @toggle="toggle(piece.row)"
      />
    </template>
  </div>
</template>
