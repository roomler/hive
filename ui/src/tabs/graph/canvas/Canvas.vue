<script setup lang="ts">
// The canvas: the one module that knows how the drawing reaches the screen, and so the one that the
// library which the person picks replaces (D1). It takes a drawing whose boxes are laid out already
// (`../layout/layout.ts`) and the component of each card, and gives the view, the scroll and the
// focus; the rest of the tab is the same for every library.
//
// As built without a library: one element that scrolls down and never sideways, the cards placed
// in it at their boxes, the lines in one SVG behind them, and the zoom by a CSS scale of the layer,
// with the drawing laid out at the width of the canvas divided by the zoom (`./view.ts`). The cards
// form a tree for a reader (`role="tree"`, each card a `treeitem` with its level, its place among
// its siblings and whether it is folded), with one card in the order of the Tab key at a time, and
// the keys of `./keys.ts`. After each new drawing the canvas scrolls so that the anchor stands
// where it stood on the screen. It reads no clock: the width comes from a `ResizeObserver`, and the
// anchor is kept in a watch after the render.
import { computed, nextTick, onMounted, onUnmounted, ref, watch } from "vue";

import type { Drawing } from "../layout/layout.ts";
import { type Act, act, type CardEntry, type TreeKey } from "./keys.ts";
import { anchorOf, keep, scrolled, step, wheelZoom, type Zoom } from "./view.ts";

const props = defineProps<{
  drawing: Drawing;
  /** Each card drawn, by its id. */
  cards: ReadonlyMap<string, CardEntry>;
  zoom: Zoom;
  /** The zooms offered at this width, and the one that fits the whole drawing. */
  zooms: readonly Zoom[];
  fitted: Zoom;
  /** The card in focus in the tree, and the open card. */
  focus: string | null;
  open: string | null;
  /** The cards that a find matched. */
  matched: ReadonlySet<string>;
}>();

const emit = defineEmits<{
  /** The person moved to a card, by a key or the pointer. */
  focus: [card: string];
  /** The person opened a card, or closed the open one. */
  open: [card: string | null];
  /** The person folded or unfolded the subtree of a card. */
  fold: [card: string];
  /** The canvas changed its size: the width to lay out in follows it. */
  size: [width: number, height: number];
  zoom: [zoom: Zoom];
}>();

const element = ref<HTMLElement | null>(null);
/** The scroll, as asked where the canvas rounded it (`scrolled`), and the height of the canvas as
 * last seen, for the anchor. */
let top = 0;
let height = 0;

/** The cards drawn, in the order of the tree, with their place among their siblings. */
const drawn = computed(() => {
  const items = props.drawing.boxes.flatMap((box) => {
    const card = props.cards.get(box.id);
    return card === undefined ? [] : [{ box, card }];
  });
  const siblings = new Map<string | null, string[]>();
  for (const { card } of items) siblings.set(card.parent, [...(siblings.get(card.parent) ?? []), card.id]);
  return items.map(({ box, card }) => {
    const set = siblings.get(card.parent)!;
    return { box, card, size: set.length, position: set.indexOf(card.id) + 1 };
  });
});
/** The card in the order of the Tab key: the one in focus where it is drawn, else the first. */
const tabbed = computed(() => drawn.value.find((one) => one.card.id === props.focus)?.card.id ?? drawn.value[0]?.card.id ?? null);

function onKey(key: TreeKey): void {
  const done: Act | null = act(
    key,
    tabbed.value,
    drawn.value.map(({ card }) => card),
  );
  if (done === null) return;
  if ("focus" in done) emit("focus", done.focus);
  else if ("fold" in done) emit("fold", done.fold);
  else emit("open", done.open);
}

function onWheel(event: WheelEvent): void {
  const next = wheelZoom(event.ctrlKey, event.deltaY, props.zoom, props.zooms);
  if (next === null) return;
  event.preventDefault();
  if (next !== props.zoom) emit("zoom", next);
}

function onScroll(): void {
  top = scrolled(top, element.value?.scrollTop ?? 0);
}

/** Moves the focus of the page to the card in focus, where the focus is within the tree; else, as
 * when find goes to a card, brings that card into view and leaves the focus where it is. */
watch(
  () => props.focus,
  async (focus) => {
    await nextTick();
    const root = element.value;
    if (root === null || focus === null) return;
    const card = root.querySelector<HTMLElement>(`[data-card="${CSS.escape(focus)}"]`);
    if (root.contains(document.activeElement)) card?.focus();
    else card?.scrollIntoView({ block: "nearest" });
  },
);

/** Keeps the anchor where it stood on the screen across a new drawing or a zoom. */
watch(
  () => [props.drawing, props.zoom] as const,
  ([drawing, zoom], [before, was]) => {
    const root = element.value;
    if (root === null) return;
    const anchor = anchorOf(before, { zoom: was, top }, height, props.open);
    const view = keep({ zoom: was, top }, before, drawing, anchor, zoom);
    root.scrollTop = view.top;
    top = scrolled(view.top, root.scrollTop);
  },
  { flush: "post" },
);

let observer: ResizeObserver | null = null;
onMounted(() => {
  const root = element.value!;
  observer = new ResizeObserver(() => {
    height = root.clientHeight;
    emit("size", root.clientWidth, root.clientHeight);
  });
  observer.observe(root);
});
onUnmounted(() => observer?.disconnect());

const scaled = computed(() => ({ width: `${props.drawing.width * props.zoom}px`, height: `${props.drawing.height * props.zoom}px` }));
const layer = computed(() => ({ width: `${props.drawing.width}px`, height: `${props.drawing.height}px`, transform: `scale(${props.zoom})` }));
const percent = computed(() => `${Math.round(props.zoom * 100)} %`);
</script>

<template>
  <div class="zooms" role="group" aria-label="Zoom">
    <button type="button" :disabled="step(zoom, false, zooms) === zoom" @click="emit('zoom', step(zoom, false, zooms))">Zoom out</button>
    <span class="zoom" aria-live="polite">{{ percent }}</span>
    <button type="button" :disabled="step(zoom, true, zooms) === zoom" @click="emit('zoom', step(zoom, true, zooms))">Zoom in</button>
    <button type="button" :disabled="fitted === zoom" @click="emit('zoom', fitted)">Fit</button>
  </div>
  <div
    ref="element"
    class="canvas"
    role="tree"
    aria-label="Agents of the run"
    @scroll.passive="onScroll"
    @wheel="onWheel"
    @keydown.up.prevent="onKey('up')"
    @keydown.down.prevent="onKey('down')"
    @keydown.left.prevent="onKey('left')"
    @keydown.right.prevent="onKey('right')"
    @keydown.home.prevent="onKey('home')"
    @keydown.end.prevent="onKey('end')"
    @keydown.esc="onKey('escape')"
  >
    <div class="scaled" :style="scaled">
      <div class="layer" :style="layer">
        <svg class="lines" :width="drawing.width" :height="drawing.height" aria-hidden="true">
          <polyline v-for="line in drawing.lines" :key="line.from" :points="line.points.map((point) => point.join(',')).join(' ')" />
        </svg>
        <div
          v-for="{ box, card, size, position } in drawn"
          :key="box.id"
          class="card"
          :class="{ open: card.id === open, matched: matched.has(card.id), foldable: card.folded !== null }"
          role="treeitem"
          :data-card="card.id"
          :aria-label="card.label"
          :aria-level="box.depth + 1"
          :aria-setsize="size"
          :aria-posinset="position"
          :aria-expanded="card.folded === null && !card.children ? undefined : card.folded !== true"
          :aria-selected="card.id === open"
          :tabindex="card.id === tabbed ? 0 : -1"
          :style="{ left: `${box.x}px`, top: `${box.y}px`, width: `${box.width}px`, height: `${box.height}px` }"
          @focus="emit('focus', card.id)"
          @keydown.enter.self.prevent="onKey('enter')"
        >
          <component :is="card.component" v-bind="card.props" />
          <button v-if="card.folded !== null" type="button" class="fold" tabindex="-1" @click="emit('fold', card.id)">{{ card.folded ? "Unfold" : "Fold" }}</button>
        </div>
      </div>
    </div>
  </div>
</template>

<style scoped>
.zooms {
  display: flex;
  gap: 0.5rem;
  align-items: center;
  margin-block: 0.5rem;
}
.canvas {
  position: relative;
  block-size: 75vh;
  min-block-size: 16rem;
  overflow-x: hidden;
  overflow-y: auto;
  border: 1px solid var(--line);
  background: var(--raised);
}
.scaled {
  position: relative;
  overflow: hidden;
}
.layer {
  position: absolute;
  inset-block-start: 0;
  inset-inline-start: 0;
  transform-origin: 0 0;
}
.lines {
  position: absolute;
  inset: 0;
  fill: none;
  stroke: var(--line);
  stroke-width: 1;
}
.card {
  position: absolute;
  box-sizing: border-box;
  overflow: hidden;
  border: 1px solid var(--line);
  border-radius: 4px;
  background: var(--surface);
}
.card:focus-visible {
  outline: 3px solid var(--focus);
  outline-offset: 2px;
}
.card.open {
  border-width: 3px;
}
.card.matched {
  box-shadow: 0 0 0 3px var(--warn-text);
}
/* The button to fold stands at the end of the first line of its card, within that line, and the
first line of each kind of card leaves it the room that --fold-room names, so that no word lies
under it: the first line holds only words, which are cut for room, and never a figure. */
.card.foldable {
  --fold-room: 3.75rem;
}
.fold {
  position: absolute;
  inset-block-start: 0.25rem;
  inset-inline-end: 0.25rem;
  inline-size: 3.5rem;
  padding: 0;
  font-size: 0.75rem;
  line-height: 1.25;
}
</style>
