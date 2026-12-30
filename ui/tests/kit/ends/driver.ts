// What a browser flow needs of a browser, as an interface of the kit's own, so that the flows of
// every tab are written against it and not against the library that drives the engines. The one
// implementation drives Chromium, Firefox and WebKit through `playwright-core` (`./playwright.ts`),
// the one file that names a type or a function of it. The recipe `ui-browsers` installs the
// engines into the folder that `PLAYWRIGHT_BROWSERS_PATH` names, and no flow downloads one.
//
// A wait of a flow waits for a state of the page, within the bound of a wait of the kit
// (`BOUND_MS`), and never for a span of time: the engine looks again as the page changes, and the
// flow goes on at the first look that finds the state. A wait that runs out names what it waited
// for and what the page showed.

/** An engine of a browser. */
export type Engine = "chromium" | "firefox" | "webkit";

/** The engines, in the order that the nightly lane runs them. */
export const ENGINES: readonly Engine[] = ["chromium", "firefox", "webkit"];

/** The bound of one wait of a flow for a state of the page, in milliseconds. A page of the mock
 * answers within a second; the bound leaves room for a machine under load. */
export const BOUND_MS = 30_000;

/** `V` where it is plain data, which JSON carries as it is, and else a type that no value of `V` has: a
 * function, a class, `undefined` or an object with methods, such as a `Date`, is refused at any depth. */
export type Plain<V> = V extends string | number | boolean | null ? V : V extends ((...args: never[]) => unknown) | (abstract new (...args: never[]) => unknown) | undefined | symbol | bigint ? never : V extends object ? { [K in keyof V]: Plain<V[K]> } : never;

/** The engine that the flows run on: `HIVE_ENGINE`, which the recipe `ui-ends` sets. A run that
 * names none, or an engine that is not one of the three, is refused, so that no run passes on an
 * engine that it did not name. */
export function engineOf(name: string | undefined): Engine {
  const engine = ENGINES.find((one) => one === name);
  if (engine === undefined) throw new Error(`HIVE_ENGINE is ${JSON.stringify(name ?? null)}: name chromium, firefox or webkit`);
  return engine;
}

/** What the element that holds the focus is. */
export interface Focused {
  /** Its role and its accessible name, as `button` and `projects: all`, or `none` and nothing
   * where the focus is on no element of the page. */
  role: string;
  name: string;
  /** Whether its ring of the focus is drawn: an outline of 3 px at least, or a shadow. */
  ringed: boolean;
}

/** A text whose contrast with what it stands on is under its least. */
export interface LowContrast {
  text: string;
  ratio: number;
  least: number;
}

/** One request that the page made: its address in full, its method, and the address of the page
 * when the request left it, which a flow reads to hold where the code of an opening was. */
export interface Sent {
  target: string;
  method: string;
  /** The address of the page, in full, when the kit held the request, or nothing for the request
   * of a document. */
  page: string;
}

/** What a flow reads of a part of the page: each element that `rows` matches, with the value of
 * its attribute `id` where one is named, and the text of each element within it that `cells`
 * matches, in the order of the page, or of the row itself where `cells` is empty. A text is read
 * as the page holds it, without the white space at its ends. */
export interface Table {
  /** A name for the messages of a failure: `runs`, `limits`. */
  name: string;
  rows: string;
  cells: string;
  /** The attribute that names a row, as `data-id`. */
  id?: string;
}

/** One row as the page shows it, or as the oracle says it has to. */
export interface Row {
  id: string | null;
  cells: string[];
}

/** One part of the page and the rows that it has to show. */
export interface Shown {
  table: Table;
  rows: Row[];
}

/** One page of a browser. */
export interface Tab {
  /** Opens an address of the origin of the tab, or one in full, and waits for its load. */
  goto(address: string): Promise<void>;
  reload(): Promise<void>;
  back(): Promise<void>;
  forward(): Promise<void>;
  /** The address now: path, query and fragment. */
  address(): Promise<string>;
  /** Waits until an element matches, within the bound. */
  wait(selector: string): Promise<void>;
  /** Waits until the address of the page is `address`: path, query and fragment. */
  waitAddress(address: string): Promise<void>;
  /** Waits until `test`, run in the page with `value`, gives `true`, within the bound, and else
   * fails naming it. A function, and not a text, since the policy of the page runs no text as a
   * script. */
  waitFor<T>(test: (value: T) => boolean, value: T): Promise<void>;
  /** The text of each element that matches, in the order of the page. */
  texts(selector: string): Promise<string[]>;
  attribute(selector: string, name: string): Promise<string | null>;
  /** Clicks the element with the pointer. */
  click(selector: string): Promise<void>;
  /** Moves the pointer onto the middle of the element, or `across` pixels to the right of it, and
   * presses nothing. */
  point(selector: string, across?: number): Promise<void>;
  /** Moves the pointer out of the window. */
  away(): Promise<void>;
  /** Presses or lets go the first button of the pointer, where the pointer stands. */
  pointer(way: "down" | "up"): Promise<void>;
  /** Presses a key on the element that holds the focus: `Tab`, `Shift+Tab`, `Enter`, `Escape`. */
  press(key: string): Promise<void>;
  /** Holds a key down, or lets it go. A key that is held already repeats, as a key of a keyboard
   * does. */
  key(way: "down" | "up", key: string): Promise<void>;
  /** Gives the element the focus, as a script does. */
  focus(selector: string): Promise<void>;
  focused(): Promise<Focused>;
  /** The tree of roles and names under an element, as text, which a snapshot holds, without the
   * elements that `without` matches. */
  aria(selector: string, without?: string): Promise<string>;
  /** Every text of the page whose contrast is under its least, in the colour scheme set. */
  contrast(): Promise<LowContrast[]>;
  scheme(scheme: "light" | "dark"): Promise<void>;
  /** Sets the size of the window of the tab, in pixels. */
  size(width: number, height: number): Promise<void>;
  /** What leaves its place, read in the page: the page where it is wider than its window, an
   * element that leaves the box of the container that `containers` matches around it, where that
   * container does not scroll sideways, and an element that `unbroken` matches whose text takes
   * more than one line. */
  overflow(containers: string, unbroken: string): Promise<string[]>;
  /** The rows that the page shows now. */
  read(table: Table): Promise<Row[]>;
  /** Waits until every part shows its rows, within the bound, and else fails with the first part
   * that differs, what it had to show and what it showed. Where `or` names other states, the page
   * may show any one of them, as the page of the same answers after its time moved on. */
  until(shown: Shown[], ...or: Shown[][]): Promise<void>;
  /** Runs a script in the page and gives its value, which is JSON. The script runs as a part of
   * the page, under its policy. */
  run<T>(script: string): Promise<T>;
  /** Calls `act` in the page with `value` and gives what it gives, which is JSON. The value goes to
   * the page as data, so no text in it is read as code. The page gets the text of the function alone:
   * what the function needs of the flow stands in the value. */
  run<T, const V>(act: (value: V) => T | Promise<T>, value: V & Plain<V>): Promise<T>;
  /** Every request that the page made since the tab opened, the refused among them. */
  requests(): Sent[];
  /** The requests to an origin other than the tab's, which the kit refused. */
  refused(): string[];
  /** The errors of the page's scripts that were not caught. */
  errors(): string[];
  /** Every breach of its policy that the engine refused in a document of the tab since the last
   * call, as the rule and what it refused, `connect-src http://127.0.0.2:9/`. A request that the
   * policy refuses never reaches the kit as a request, so this is where it shows. */
  violations(): string[];
  /** The headers of the answer to the last document that the tab opened, by name in small
   * letters. */
  headers(): Record<string, string>;
  /** Writes a picture of the whole page, for the person's comparison, into a file outside the
   * checkout. */
  picture(file: string): Promise<void>;
  close(): Promise<void>;
}

/** A browser of one engine, without a window, in a profile of its own in a temporary folder that
 * it removes when it closes. Every tab of it shares the storage of its origin, as the tabs of one
 * browser do. */
export interface Browser {
  engine: Engine;
  /** Whether the key Tab walks the links of a page, as it does in Chromium, in Firefox and in WebKit
   * on Linux. WebKit on another system may walk the buttons and the boxes alone, as Safari does
   * where the person did not ask for every item, so the engine is asked on a page of its own. */
  walksLinks: boolean;
  /** A new tab whose requests to any origin but `origin` are refused and kept, but for `from`: the
   * address in full of a page elsewhere from which the flow comes to that origin, such as the file
   * of `hive open`. */
  tab(origin: string, from?: string): Promise<Tab>;
  /** What reached the network of the browser past the loopback: the first line of each
   * connection that the cut took. The browser reaches no other address. */
  leaks(): string[];
  /** Closes every tab and the engine, ends the cut, and removes the profile. */
  close(): Promise<void>;
}

/** Starts a browser of an engine. */
export type Launch = (engine: Engine) => Promise<Browser>;
