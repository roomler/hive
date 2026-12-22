// A dialog of the page, as the question before a stop (`Ask.vue`) or an item that is answered
// (`Item.vue`). It takes the focus to its first words, on which no key does anything, so that a key which
// is held down on the button that opened it neither answers it nor closes it. It gives the focus back to
// that button, or to the heading of the panel where that went.

import { onBeforeUnmount, onMounted, ref, watch } from "vue";

import { back } from "./focus.ts";

/** The dialog and its first words, for the template. `of` is what it is open for: where another is
 * opened, the focus goes to its words again. `keep` is called where the engine closes the dialog by itself,
 * as on a second Escape. */
export function useDialog(of: () => unknown, keep: () => void) {
  const dialog = ref<HTMLDialogElement | null>(null);
  const words = ref<HTMLElement | null>(null);
  let opener: Element | null = null;
  const opens = (): void => {
    if (dialog.value?.open === false) {
      opener = document.activeElement;
      dialog.value.showModal();
    }
    words.value?.focus();
  };
  onMounted(opens);
  watch(of, opens, { flush: "post" });
  onBeforeUnmount(() => back(opener, dialog.value));
  const closed = (event: Event): void => {
    if (event.target === dialog.value) keep();
  };
  return { dialog, words, closed };
}
