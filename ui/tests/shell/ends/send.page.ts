// The page of the flow of the control that sends a command (`./send.ends.ts`): a list of items, each
// with one control, a button that sends nothing, a field with a control as the button of its form, a
// control after words that change, one at the right end of its line, one at the end of a list that
// grows and is kept at its end, a layer over all of it, and a client whose sender records what it was
// asked. The clock is moved by the flow, so no flow waits for the half second. The frames are those of
// the engine, and a flow counts them.

import { createApp, defineComponent, h, nextTick, onMounted, provide, reactive, ref } from "vue";

import { Api } from "../../../src/api/client.ts";
import type { Press } from "../../../src/api/press.ts";
import { browserClock } from "../../../src/shell/clock.ts";
import { SHELL, type Shell } from "../../../src/shell/context.ts";
import Send from "../../../src/shell/send/Send.vue";
import "../../../src/shell/theme.css";
import { HandClock } from "../../kit/clock.ts";

const clock = Object.assign(new HandClock(), { frame: browserClock.frame });
/** The browser drew the page, and the timers after that ran. The page of the control waits in its own
 * way, so that it does not hide how the clock does. */
const drawn = (): Promise<void> => new Promise((resolve) => void requestAnimationFrame(() => setTimeout(() => setTimeout(resolve))));
const frames = async (times: number): Promise<void> => {
  for (let n = 0; n < times; n += 1) await new Promise((resolve) => void requestAnimationFrame(resolve));
};
/** The last action of a session, which stands before a control. */
const ACTIONS = ["Read a file", "Bash", "Edit one", "Search"];
/** The targets that the client was asked for, each command once. */
const sent = ref<string[]>([]);
const page = reactive({ items: ["one", "two", "three"], question: "", waits: false, late: false, refused: "", lines: 40, more: 0, layer: false, ran: "59m", only: "", goes: false, above: false, hidden: false, turns: 0 });

const api = new Api(
  async (target) => {
    sent.value.push(target);
    return new Response(JSON.stringify({ command: "c", event: "e", cursor: "m1.ab.1" }), { status: 202 });
  },
  { token: () => "t1" },
);

/** Stops a session, or, where the flow says so, waits for something before it does. */
async function stop(press: Press, session: string): Promise<void> {
  if (page.late) await Promise.resolve();
  await api.command(press, "sessions.stop", { session }).catch((error: unknown) => (page.refused = (error as Error).message));
}

/** What the flow does with the page, by its scripts. */
Object.assign(window, {
  flow: {
    /** Moves the clock on, once the page is drawn as the flow left it. */
    move: async (ms: number) => {
      await drawn();
      clock.move(ms);
    },
    /** Changes the page ten times a second, `times` times, and draws a control more in the list with
     * every change whose number `every` divides. */
    async run(times: number, every = Number.POSITIVE_INFINITY) {
      for (let n = 1; n <= times; n += 1) {
        page.lines += 1;
        if (n % every === 0) page.more += 1;
        await nextTick();
        await drawn();
        clock.move(100);
      }
    },
    /** Changes a part of the page in each frame, from now on. */
    turn: function turn(): void {
      page.turns += 1;
      requestAnimationFrame(turn);
    },
    /** Draws something above the list for some frames, and takes it away again. */
    async above(times: number) {
      page.above = true;
      await frames(times);
      page.above = false;
      await nextTick();
    },
    /** Draws it, and leaves it there. */
    push: () => void (page.above = true),
    frames,
    /** A key of a reader of the screen that is held: `times` clicks with no key of the page, each on
     * the first element that `selector` matches by then. */
    async reads(selector: string, times: number, ms: number) {
      for (let n = 0; n < times; n += 1) {
        document.querySelector<HTMLElement>(selector)?.click();
        await nextTick();
        clock.move(ms);
      }
    },
    /** Each item goes as its command is sent. */
    goes: () => void (page.goes = true),
    hide: (hidden: boolean) => void (page.hidden = hidden),
    /** Where every button stands, and how far the page and its list scroll. */
    places: () => {
      const list = document.querySelector("#log")!;
      const root = document.documentElement;
      const buttons = [...document.querySelectorAll("button")].map((button) => {
        const { left, top, width, height } = button.getBoundingClientRect();
        return [button.dataset.item, left, top, width, height].join(" ");
      });
      return [...buttons, ...[root, list].map((scrolls) => `${scrolls.scrollWidth} by ${scrolls.scrollHeight} at ${scrolls.scrollTop}`)];
    },
    layer: () => void (page.layer = true),
    /** What the state of a session says of its time, which stands before a control. */
    ran: (ran: string) => void (page.ran = ran),
    /** Draws the control of `item` and no other, or none. */
    only: (item: string) => void (page.only = item),
    /** Takes the first item away, and the next one stands in its place. */
    first: () => void page.items.shift(),
    ask: (question: string) => void (page.question = question),
    wait: (waits: boolean) => void (page.waits = waits),
    late: (late: boolean) => void (page.late = late),
  },
});

const Page = defineComponent({
  setup() {
    provide(SHELL, { api, clock } as unknown as Shell);
    const words = ref("");
    const log = ref<HTMLElement | null>(null);
    const lines = ref<HTMLElement | null>(null);
    // The browser says that the list grew after it laid the page out, and before it draws it.
    onMounted(() => new ResizeObserver(() => log.value?.scrollTo(0, log.value.scrollHeight)).observe(lines.value!));
    const item = (name: string) => h(Send, { about: name, "data-item": name, onSend: (press: Press) => stop(press, name) }, () => `Stop ${name}`);
    const nothing = () => h("button", { type: "button", "data-item": "none" }, "Nothing");
    const answered = (press: Press, name: string): Promise<void> => {
      if (page.goes) page.items = page.items.filter((other) => other !== name);
      return stop(press, name);
    };
    return () => page.only !== "" ? [nothing(), page.only === "none" ? null : h("div", [item(page.only)]), h("ol", sent.value.map((target) => h("li", target)))] : [
      page.above ? h("div", { style: { height: "160px" } }, "what came in above") : null,
      nothing(),
      h("ul", page.items.map((item) =>
        h("li", { key: item, style: { visibility: page.hidden ? "hidden" : "visible" } }, h(Send, { about: `${item}${page.question}`, waits: page.waits, "data-item": item, onSend: (press: Press) => answered(press, item) }, () => `Stop ${item}`)))),
      h("form", [
        h("input", { "aria-label": "words", value: words.value, onInput: (event: Event) => (words.value = (event.target as HTMLInputElement).value) }),
        h(Send, { about: `the form${page.question}`, submit: true, "data-item": "form", onSend: (press: Press) => stop(press, words.value) }, () => "Send"),
      ]),
      h("ol", sent.value.map((target) => h("li", target))),
      page.refused === "" ? null : h("p", page.refused),
      h("div", [ACTIONS[page.lines % ACTIONS.length], " ", item("words")]),
      h("div", [`running ${page.ran} `, item("state")]),
      h("div", { style: { display: "flex", justifyContent: "flex-end" } }, [h("span", `turn ${page.turns}`), item("right")]),
      h("div", { ref: log, id: "log", style: { height: "8em", overflow: "auto" } }, [h("div", { ref: lines }, Array.from({ length: page.lines }, (_, n) => h("div", { key: n }, `line ${n}`)).concat(Array.from({ length: page.more }, (_, n) => h("div", { key: `more ${n}` }, [item(`more${n}`)])))), item("log")]),
      page.layer ? h("div", { id: "layer", style: { position: "fixed", inset: "0", background: "Canvas" }, onClick: () => (page.layer = false) }, "a dialog") : null,
    ];
  },
});

createApp(Page).mount("#page");
