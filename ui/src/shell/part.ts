// The one way for a part of the page that loads later: a tab, a view, a dialog. No other file makes one
// (`tests/shell/part.test.ts`).
//
// The names of the files of the page carry a digest of what they hold, and the daemon holds the files of its own build
// alone. So a page that stays open while Hive is updated has parts that nobody can give it any more, and while the daemon
// is away no part comes at all. A part that does not come says so where it would stand, with the one thing that helps:
//
// - **Nobody answers**, or the part did not come whole: a press asks for it again.
// - **The daemon has another build** (`../api/page.ts`): a press loads the page again.
//
// A part that did not come is asked for again as the person opens it anew, and never by itself, since a dialog that opens
// long after its press comes under another one. Nor is the page loaded again by itself: what stands on it is what the
// person reads or writes, and after a start of the daemon only `hive open` opens it again. The button takes no press in
// the first moment after it came, since that press was meant for what stood there.
//
// A dialog is a part that takes `close`. Its words stand over the page as it would, wherever its opener stands, and close
// as it does.

import { type Component, defineComponent, h, onServerPrefetch, shallowRef } from "vue";

import { documentNow } from "../api/page.ts";
import { browserClock } from "./clock.ts";

/** Why a part did not come. */
export type Lack =
  /** Nobody answers. */
  | "away"
  /** The daemon has another build, which has no such file. */
  | "other"
  /** The daemon has this build, so the part comes where it is asked for again. */
  | "broken";

/** What stands in the place of the part, and the words of its button. */
const SAYS: Record<Lack, readonly [words: string, button: string]> = {
  away: ["The daemon of Hive does not answer, so this part of the page did not load.", "Try again"],
  other: ["Hive was updated while this page was open, so this part of the page is gone. Copy what you wrote here and did not send before you load the page again.", "Load the page again"],
  broken: ["This part of the page did not load.", "Try again"],
};

/** How long the button takes no press after it came: as long as a control that sends a command (`./send/guard.ts`). */
const QUIET_MS = 500;
/** How long the daemon has to hand out its document. */
const ANSWER_MS = 5_000;

/** Why a part did not come to the page whose entry file is `entry`, where the daemon hands out `document` now. */
export const lackOf = (entry: string, document: string | null): Lack => (document === null ? "away" : document.includes(entry) ? "broken" : "other");

/** Asks why a part did not come. */
async function asked(): Promise<Lack> {
  const late = new Promise<null>((done) => browserClock.after(ANSWER_MS, () => done(null)));
  return lackOf(document.querySelector('script[type="module"]')?.getAttribute("src") ?? "", await Promise.race([documentNow(), late]));
}

/** The part that `load` gives, loaded as it is first drawn. */
export function later<C extends Component>(load: () => Promise<{ default: C }>): C {
  let loaded: C | null = null;
  return defineComponent((_, { attrs }) => {
    const part = shallowRef(loaded);
    const lack = shallowRef<Lack | null>(null);
    const loads = shallowRef(false);
    let since = 0;
    /** What held the focus before the words came: the title of a view, or what opened a dialog. */
    let held: Element | null = null;
    /** The words go, and where the focus was in them, or nowhere, it goes back. */
    const back = (): void => {
      const now = document.activeElement;
      if (now === document.body || now?.closest(".lacks")) (held as HTMLElement | null)?.focus();
    };
    const ask = async (): Promise<void> => {
      loads.value = true;
      try {
        const { default: came } = await load();
        // The button goes, and a dialog remembers what has the focus as it opens.
        if (lack.value !== null) back();
        part.value = loaded = came;
      } catch {
        const why = await asked();
        if (lack.value === null) held = document.activeElement;
        lack.value = why;
        since = browserClock.now();
      }
      loads.value = false;
    };
    const press = (): void => {
      if (loads.value || browserClock.now() - since < QUIET_MS) return;
      if (lack.value === "other") window.location.reload();
      else void ask();
    };
    const asks = loaded === null ? ask() : null;
    // A drawing with no page, as in a test, is done once the part is there.
    onServerPrefetch(() => asks);
    const close = (): void => {
      (attrs.onClose as () => void)();
      back();
    };
    return () => {
      if (part.value !== null) return h(part.value, attrs);
      if (lack.value === null) return null;
      const [words, button] = SAYS[lack.value];
      const closes = attrs.onClose !== undefined;
      return h("div", { class: ["lacks", { over: closes }], role: "alert" }, [
        h("p", words),
        h("button", { type: "button", "aria-disabled": loads.value, onClick: press }, button),
        closes ? h("button", { type: "button", onClick: close }, "Close") : null,
      ]);
    };
  // What a part is given is no attribute of the words that stand in its place.
  }, { inheritAttrs: false }) as Component as C;
}
