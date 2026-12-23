// The keys that go to the start and to the end of the page. A browser glides there, to the place that it chose as
// the key was pressed. Rows that no window has shown yet turn out higher than they were taken to be while the
// page glides over them, so it would stop short of the end, or be stopped on its way. So these keys jump, and
// the end is the one that the button goes to. Every other key is the browser's.

/** What a press says of itself. */
export interface Press {
  readonly key: string;
  readonly altKey: boolean;
  readonly ctrlKey: boolean;
  readonly metaKey: boolean;
  readonly shiftKey: boolean;
  /** Whether another part of the page took it. */
  readonly defaultPrevented: boolean;
}

/** The keys, and where each goes. The keyboard of a Mac without Home and End goes there with Command and an arrow. */
const PLACES = new Map<string, "start" | "end">([["Home", "start"], ["End", "end"], ["Meta+ArrowUp", "start"], ["Meta+ArrowDown", "end"]]);

/** What takes these keys for itself while it holds the focus. */
export const TAKES = "input, select, textarea, dialog, [contenteditable], [role=menu], [role=listbox]";

/** Where a press goes, or `null` where it is left to the browser. `taken`: whether the focus is in one of `TAKES`.
 * A press with another modifier is the browser's: with Shift it selects text. */
export function goesTo(press: Press, taken: boolean): "start" | "end" | null {
  if (taken || press.defaultPrevented || press.altKey || press.ctrlKey || press.shiftKey) return null;
  return PLACES.get(press.metaKey ? `Meta+${press.key}` : press.key) ?? null;
}
