// The guard of the control that sends a command, on a clock moved by hand and a window that says what
// the test tells it to: which press it takes, and which it takes for one that was meant for another
// thing. What an engine says of a pointer and a key is the layer of the browser flow
// (`ends/send.ends.ts`).

import assert from "node:assert/strict";
import { test } from "node:test";

import { Press } from "../../src/api/press.ts";
import { type Control, FRAMES, Guard, QUIET_MS } from "../../src/shell/send/guard.ts";
import { HandClock } from "../kit/clock.ts";

/** An element of a test: what it holds, where it stands, and whether a style hides it. */
class Thing {
  readonly holds: Thing[];
  box = { left: 0, top: 0, right: 0, bottom: 0 };
  hidden = false;
  constructor(...holds: Thing[]) {
    this.holds = holds;
  }
  contains(other: unknown): boolean {
    return other === this || this.holds.some((held) => held.contains(other));
  }
  checkVisibility({ visibilityProperty }: { visibilityProperty: boolean }): boolean {
    return !(visibilityProperty && this.hidden);
  }
  getBoundingClientRect() {
    return this.box;
  }
}

/** Where a control of a test stands: 80 wide and 20 high. */
const at = (top: number, left = 10) => ({ left, top, right: left + 80, bottom: top + 20 });
/** The middle of the control that stands at 40, where the pointer rests. */
const REST = { x: 50, y: 50 };

/** A page with one control or more, one under the other, five seconds after they were drawn. The
 * pointer rests on the first one, where it came from the page, unless the page is `fresh`. It is
 * `over` the page already where it moved before a control was drawn. */
function page({ controls = 1, fresh = false, over = false, clock = new HandClock() } = {}) {
  let changed: (() => void) | null = null;
  let watching = 0;
  /** What stands above the controls, the topmost first. */
  const layers: Thing[] = [];
  const buttons = Array.from({ length: controls }, () => new Thing(new Thing()));
  const body = new Thing(...buttons);
  body.box = { left: 0, top: 0, right: 1_000, bottom: 1_000 };
  buttons.forEach((button, n) => (button.box = at(40 + 30 * n)));
  const under = (x: number, y: number): Thing | null => [...layers, ...buttons, body].find(({ box }) => x >= box.left && x < box.right && y >= box.top && y < box.bottom) ?? null;
  const root = Object.assign(new EventTarget(), { matches: (what: string): boolean => what === ":hover" && over });
  const window = Object.assign(new EventTarget(), {
    document: Object.assign(new EventTarget(), { documentElement: root, elementFromPoint: under }),
    MutationObserver: class {
      readonly #run: () => void;
      constructor(run: () => void) {
        this.#run = run;
      }
      observe(): void {
        watching += 1;
        changed = this.#run;
      }
      disconnect(): void {
        watching -= 1;
        changed = null;
      }
    },
  });
  const guards = buttons.map(() => new Guard(clock));
  const stops = guards.map((guard, n) => guard.watch(window as unknown as Parameters<Guard["watch"]>[0], buttons[n] as unknown as Control));

  const say = (type: string, more: object = {}): boolean => window.dispatchEvent(Object.assign(new Event(type), more));
  let place = REST;
  const point = (type: string, pointerType = "mouse"): void => {
    const event = Object.assign(new Event(type), { pointerType, clientX: place.x, clientY: place.y });
    window.dispatchEvent(event);
    // The browser draws a frame before the pointer moves again.
    if (type === "pointermove" || type === "pointerover") clock.move(0);
  };
  const came = (taken: Press | string): string => (taken instanceof Press ? "sent" : taken);
  /** A click on an element that is no control. */
  const elsewhere = (detail = 0): boolean => say("click", { detail });
  const take = (detail: number, of = 0): string => {
    elsewhere(detail);
    return came(guards[of]!.take({ detail, clientX: place.x, clientY: place.y }, "an item"));
  };
  /** A control more, which the page draws at `box`, and what `watch` says of its place. */
  const mount = (box: Thing["box"]): Thing["box"][] => {
    const button = new Thing(new Thing());
    button.box = box;
    buttons.push(button);
    body.holds.push(button);
    guards.push(new Guard(clock));
    const stands: Thing["box"][] = [];
    stops.push(guards.at(-1)!.watch(window as unknown as Parameters<Guard["watch"]>[0], button as unknown as Control, (at) => stands.push(at)));
    return stands;
  };
  const it = {
    clock,
    buttons,
    layers,
    guards,
    stops,
    say,
    take,
    elsewhere,
    mount,
    watching: () => watching,
    /** The document changed, and the browser has yet to draw it. */
    change: (): void => changed?.(),
    /** The document changed, and the browser drew it. */
    draw: (): void => {
      changed?.();
      clock.move(0);
    },
    /** The pointer moves in the window, or a mouse comes into it. */
    move: (x: number, y = REST.y): void => {
      place = { x, y };
      point("pointermove");
    },
    point,
    leave: (pointerType = "mouse"): boolean => root.dispatchEvent(Object.assign(new Event("pointerleave"), { pointerType })),
    show: (): boolean => window.document.dispatchEvent(new Event("visibilitychange")),
    /** A press of the pointer where it stands, held for `held`, with the click after `after`. */
    click: ({ held = 0, after = 0, by = "mouse", of = 0 } = {}): string => {
      point("pointerdown", by);
      clock.move(held);
      point("pointerup", by);
      clock.move(after);
      return take(1, of);
    },
    /** A press of a key that presses the button. */
    key: (key = "Enter", of = 0): string => {
      say("keydown", { key, repeat: false });
      const enter = key === "Enter" ? take(0, of) : null;
      say("keyup", { key });
      return enter ?? take(0, of);
    },
    /** What a key that is held makes: a repeat, and its click. */
    repeat: (of = 0): string => {
      say("keydown", { key: "Enter", repeat: true });
      return take(0, of);
    },
  };
  if (!fresh) {
    it.move(500, 500);
    it.move(REST.x);
    clock.move(5_000);
  }
  return it;
}

test("a control takes no press in the first half second after it was drawn, and takes one from then on", () => {
  assert.equal(QUIET_MS, 500);
  for (const [when, wanted] of [[0, "early"], [499, "early"], [500, "sent"], [10_000, "sent"]] as const) {
    for (const by of ["click", "key"] as const) {
      const { clock, move, ...it } = page({ fresh: true });
      move(500, 500);
      move(REST.x);
      clock.move(when);
      assert.equal(it[by](), wanted, `a ${by} at ${when} ms`);
    }
  }
});

test("each thing that puts the control under a press starts the half second again", () => {
  for (const up of ["focus", "pageshow", "visibilitychange", "what it is about changed"]) {
    const it = page();
    const comes = (): unknown => (up === "visibilitychange" ? it.show() : up.includes(" ") ? it.guards[0]!.renew() : it.say(up));
    comes();
    it.clock.move(499);
    assert.equal(it.click(), "early", up);
    assert.equal(it.key(), "early", up);
    it.clock.move(1);
    assert.equal(it.click(), "sent", up);
    if (up.includes(" ")) continue;
    it.clock.move(5_000);
    it.stops[0]!();
    comes();
    assert.equal(it.key(), "sent", `${up} says nothing once the guard is told to stop`);
  }
});

test("a press counts from its start: one that began too early sends nothing, however long it is held", () => {
  const it = page({ fresh: true });
  it.move(500, 500);
  it.move(REST.x);
  it.clock.move(499);
  assert.equal(it.click({ held: 3_000 }), "early");
  it.clock.move(1_000);
  it.point("pointerdown");
  it.clock.move(200);
  it.guards[0]!.renew();
  it.clock.move(600);
  it.point("pointerup");
  assert.equal(it.take(1), "early", "the item changed while the pointer was down");
  assert.equal(it.click(), "sent", "the next press is judged by itself");
});

test("a control that comes under the pointer takes no press for the half second, wherever the pointer went meanwhile", () => {
  const next = (it: ReturnType<typeof page>): void => {
    it.buttons[0]!.box = at(600);
    it.buttons[1]!.box = at(40);
    it.draw();
  };
  for (const drifts of [false, true]) {
    const it = page({ controls: 2 });
    next(it);
    for (let step = 1; step <= 4; step += 1) {
      if (drifts) it.move(REST.x + step);
      it.clock.move(step === 4 ? 124 : 125);
    }
    assert.equal(it.click({ of: 1 }), "early", drifts ? "the pointer drifts" : "the pointer rests");
    it.clock.move(1);
    assert.equal(it.click({ of: 1 }), "sent");
  }
  const third = page({ controls: 3 });
  third.buttons[2]!.box = at(70);
  third.move(REST.x, 80);
  assert.equal(third.click({ of: 2 }), "early", "another one that moved, onto which the pointer moved");
});

test("a move of the control is seen as the page was drawn after what moved it, and as the pointer goes down", () => {
  for (const by of ["a change of the document", "scroll", "resize", "pointermove", "pointerover"]) {
    const it = page();
    it.buttons[0]!.box = at(100);
    if (by.startsWith("pointer")) it.point(by);
    else if (by.includes(" ")) it.draw();
    else {
      it.say(by);
      it.clock.move(0);
    }
    it.clock.move(499);
    it.move(REST.x, 110);
    assert.equal(it.click(), "early", by);
    it.clock.move(1);
    assert.equal(it.click(), "sent", `${by}: the time starts as the control moves`);
  }
  const it = page();
  it.move(REST.x, 110);
  it.clock.move(5_000);
  it.buttons[0]!.box = at(100);
  assert.equal(it.click(), "early", "a move that nothing said is seen as the pointer goes down");
  it.clock.move(500);
  assert.equal(it.click(), "sent");
});

test("a page that changes all the time takes a press where the place of it stays inside the control", () => {
  const it = page();
  const moves = (lefts: number[]): void => {
    for (let n = 0; n < 40; n += 1) {
      it.buttons[0]!.box = at(40, lefts[n % lefts.length]);
      it.draw();
      it.clock.move(100);
    }
  };
  moves([10, 20, 34]);
  assert.equal(it.click(), "sent", "the words before the control are longer and shorter");
  it.buttons[0]!.box = at(40, 15.5);
  it.draw();
  assert.equal(it.click(), "again", "a press right after a move of a few pixels is one like any other");
  it.clock.move(500);
  it.buttons[0]!.box = at(40, 21);
  it.draw();
  assert.equal(it.click(), "sent", "it takes a press right after a move of a few pixels");
  moves([10, 20, 60]);
  assert.equal(it.click(), "early", "they move the control from under the pointer");
  // A list that the page keeps at its end: the control is moved away and back before the frame.
  const list = page();
  for (let n = 0; n < 40; n += 1) {
    for (const top of [100, 40]) {
      list.buttons[0]!.box = at(top);
      list.say("scroll");
      list.change();
    }
    list.draw();
    list.clock.move(100);
  }
  assert.equal(list.click(), "sent");
  // The same while the pointer moves, which an engine says before it draws the frame.
  for (let n = 0; n < 40; n += 1) {
    list.clock.move(100);
    list.buttons[0]!.box = at(100);
    list.say("pointermove", { pointerType: "mouse", clientX: REST.x + (n % 3), clientY: REST.y });
    list.buttons[0]!.box = at(40);
    list.draw();
  }
  assert.equal(list.click(), "sent");
});

test("a control that the page draws has it look at that one alone, since the others are not where they are seen", () => {
  const it = page();
  for (let n = 0; n < 10; n += 1) {
    // The list grew and the page has yet to keep it at its end, as another control is drawn.
    it.buttons[0]!.box = at(100);
    const stands = it.mount(at(300 + 30 * n));
    assert.deepEqual(stands, [at(300 + 30 * n)]);
    it.buttons[0]!.box = at(40);
    it.draw();
    it.clock.move(100);
  }
  assert.equal(it.click(), "sent", "it never moved for the person");
});

test("a page that changes in each frame is looked at after a few of them, and takes a press", () => {
  // The clock draws a frame when the test says so.
  let frames: { run: () => void; live: boolean }[] = [];
  const frame = (run: () => void): (() => void) => {
    const waits = { run, live: true };
    frames.push(waits);
    return () => void (waits.live = false);
  };
  const it = page({ clock: Object.assign(new HandClock(), { frame }) });
  // What the page changes as the frame comes puts off the look of that frame.
  const draw = (times: number, comes = it.change): void => {
    for (let n = 0; n < times; n += 1) {
      const now = frames;
      frames = [];
      comes();
      for (const waits of now) if (waits.live) waits.run();
      it.clock.move(16);
    }
  };
  draw(20);
  it.buttons[0]!.box = at(600);
  draw(FRAMES + 1);
  it.buttons[0]!.box = at(40);
  assert.equal(it.click(), "early", "another thing stood at the pointer for some frames");
  draw(FRAMES + 1);
  it.clock.move(500);
  assert.equal(it.click(), "sent");
  // A pointer that moves changes nothing that the browser has yet to draw.
  it.clock.move(5_000);
  draw(1);
  it.buttons[0]!.box = at(600);
  draw(1, () => void it.say("pointermove", { pointerType: "mouse", clientX: REST.x, clientY: REST.y }));
  it.buttons[0]!.box = at(40);
  assert.equal(it.click(), "early", "a move puts the look off no more");
  // A look before the frame was drawn would see what nobody does, however long the machine takes.
  frames = [];
  const slow = page({ clock: Object.assign(new HandClock(), { frame }) });
  slow.change();
  slow.buttons[0]!.box = at(600);
  for (let n = 1; n < FRAMES; n += 1) {
    const now = frames;
    frames = [];
    slow.clock.move(400);
    slow.change();
    for (const waits of now) if (waits.live) waits.run();
  }
  slow.buttons[0]!.box = at(40);
  assert.equal(slow.click(), "sent");
});

test("a control that a style hid takes no press for the half second after it is visible", () => {
  for (const by of ["click", "key", "reader"] as const) {
    const it = page();
    const press = (): string => (by === "reader" ? it.take(0) : it[by]());
    it.buttons[0]!.hidden = true;
    it.draw();
    it.clock.move(5_000);
    it.buttons[0]!.hidden = false;
    it.draw();
    it.clock.move(499);
    assert.equal(press(), "early", by);
    it.clock.move(by === "reader" ? 500 : 1);
    assert.equal(press(), "sent", by);
  }
});

test("the guard says where the control stands, as it is drawn and each time that it moved", () => {
  const it = page();
  const stands = it.mount(at(300));
  it.draw();
  it.buttons[1]!.box = at(400);
  it.draw();
  it.draw();
  assert.deepEqual(stands, [at(300), at(400)]);
});

test("a control that moved takes a key, which means what has the focus and not what stands there", () => {
  const it = page();
  it.buttons[0]!.box = at(600);
  it.draw();
  assert.equal(it.key(), "sent");
});

test("a control on which the pointer comes into the window takes no press for the half second", () => {
  const first = page({ fresh: true });
  first.clock.move(5_000);
  assert.equal(first.click(), "early", "the pointer was never seen before");
  const late = page({ fresh: true, over: true });
  late.clock.move(499);
  late.move(REST.x);
  assert.equal(late.click(), "early", "it counts from when the control was drawn");
  late.clock.move(1);
  assert.equal(late.click(), "sent", "the pointer was in the window before the control, and lands on it in one move");
  const it = page();
  it.leave("touch");
  assert.equal(it.click(), "sent", "a finger went up, and the mouse is where it was");
  it.clock.move(5_000);
  it.leave();
  it.point("pointerover");
  it.clock.move(499);
  assert.equal(it.click(), "early", "the pointer was in another window meanwhile");
  it.clock.move(1);
  assert.equal(it.click(), "sent");
  it.clock.move(5_000);
  it.leave();
  it.move(500, 500);
  it.move(REST.x);
  assert.equal(it.click(), "sent", "the pointer came into the page, and then onto the control");
});

test("a control takes no press for the half second after what covered it at the pointer went away", () => {
  const over = (): { it: ReturnType<typeof page>; close: () => void } => {
    const it = page();
    const layer = new Thing();
    layer.box = { left: 0, top: 0, right: 900, bottom: 900 };
    it.layers.push(layer);
    it.draw();
    it.clock.move(5_000);
    return { it, close: () => void it.layers.pop() };
  };
  for (const by of ["mouse", "touch"]) {
    const { it, close } = over();
    it.point("pointerdown", by);
    it.point("pointerup", by);
    close();
    it.draw();
    it.clock.move(499);
    assert.equal(it.click({ by }), "early", `a dialog closed at the first click of a ${by}`);
    it.clock.move(1);
    assert.equal(it.click({ by }), "sent");
  }
  const itself = over();
  itself.close();
  itself.it.draw();
  itself.it.clock.move(499);
  assert.equal(itself.it.click(), "early", "it closed by itself, and the pointer rests");
  const unsaid = over();
  unsaid.close();
  assert.equal(unsaid.it.click(), "early", "nothing said that it closed");
  // The pointer moves out from under what covers a part of the control, and past its round corner.
  const { it } = over();
  it.layers[0]!.box = { left: 0, top: 0, right: 40, bottom: 900 };
  it.move(30);
  it.clock.move(5_000);
  it.move(REST.x);
  assert.equal(it.click(), "sent", "what covers the control is still there");
  const elsewhere = page();
  const far = new Thing();
  far.box = at(500, 500);
  elsewhere.layers.push(far);
  elsewhere.move(510, 510);
  elsewhere.clock.move(5_000);
  elsewhere.layers.pop();
  elsewhere.draw();
  elsewhere.move(REST.x);
  assert.equal(elsewhere.click(), "sent", "what went away stood elsewhere");
  const corner = page();
  corner.layers.push(new Thing(corner.buttons[0]!));
  corner.layers[0]!.box = { left: 10, top: 40, right: 14, bottom: 44 };
  corner.move(11, 41);
  corner.layers.pop();
  corner.move(REST.x);
  assert.equal(corner.click(), "sent", "at a round corner shows what the control stands in");
  const sign = page();
  const picture = sign.buttons[0]!.holds[0]!;
  picture.box = sign.buttons[0]!.box;
  sign.layers.push(picture);
  sign.draw();
  sign.layers.pop();
  sign.draw();
  assert.equal(sign.click(), "sent", "what the control holds covers nothing of it");
});

test("a key counts for the half second after the page moved the focus, but not after the person led it there", () => {
  for (const key of ["Enter", " "]) {
    const it = page();
    it.say("focusin");
    it.clock.move(499);
    assert.equal(it.key(key), "early", "the item before it had the focus, and the key is pressed a second time");
    it.clock.move(1);
    assert.equal(it.key(key), "sent");
    it.clock.move(5_000);
    it.say("focusin");
    it.say("keydown", { key: "Tab" });
    it.say("focusin");
    it.say("keyup", { key: "Tab" });
    assert.equal(it.key(key), "sent", "Tab, and the key at once, whatever moved the focus before");
    it.clock.move(5_000);
    it.say("keydown", { key: "Tab" });
    it.say("keyup", { key: "Tab" });
    it.say("focusin");
    assert.equal(it.key(key), "early", "the page moved the focus after Tab went up");
    it.clock.move(5_000);
    it.point("pointerdown");
    it.say("focusin");
    it.point("pointerup");
    assert.equal(it.key(key), "sent", "the pointer led the focus");
    it.clock.move(5_000);
    it.say("focusin");
    assert.equal(it.click(), "sent", "the focus says nothing of the pointer");
  }
});

test("a reader of the screen moves the focus and presses the control for the person in one moment", () => {
  const it = page();
  it.say("focusin");
  assert.equal(it.take(0), "sent");
  it.clock.move(5_000);
  // The keys of the reader itself, which the page may hear, press no button.
  for (const key of ["Control", "Alt", "x"]) it.say("keydown", { key });
  it.say("focusin");
  assert.equal(it.take(0), "sent");
  assert.equal(it.take(0), "again");
  it.clock.move(5_000);
  it.buttons[0]!.box = at(600);
  it.draw();
  assert.equal(it.take(0), "sent", "the reader means the control, wherever it stands");
  it.clock.move(5_000);
  it.guards[0]!.renew();
  it.clock.move(499);
  assert.equal(it.take(0), "early", "what it is about changed");
});

test("a click with no press right after another one is the same key of a reader, held, and sends nothing", () => {
  const it = page({ controls: 3 });
  const held = (of: number, wanted: string): void => {
    for (let n = 0; n < 40; n += 1) {
      it.clock.move(90);
      assert.equal(it.take(0, of), wanted, `the click ${n + 1} on ${of}`);
    }
  };
  assert.equal(it.take(0), "sent");
  held(0, "again");
  held(1, "early");
  held(0, "again");
  it.clock.move(499);
  assert.equal(it.take(0, 1), "early");
  it.clock.move(500);
  assert.equal(it.take(0, 1), "sent", "the next press");
  // The key went down on an element that sends nothing.
  it.clock.move(5_000);
  it.elsewhere();
  held(2, "early");
  // A press that sent its command long ago says nothing of this one.
  it.clock.move(5_000);
  it.guards[1]!.renew();
  assert.equal(it.take(0, 1), "early");
  held(1, "early");
  // The keys and the pointer of the person have presses of their own.
  it.elsewhere();
  assert.equal(it.key(), "sent");
  it.clock.move(5_000);
  it.elsewhere();
  assert.equal(it.click(), "sent");
  // And a click of theirs is not repeated by one of a reader.
  it.clock.move(5_000);
  it.say("keydown", { key: "Enter" });
  it.elsewhere();
  it.clock.move(5_000);
  it.elsewhere();
  it.say("keyup");
  it.clock.move(QUIET_MS);
  assert.equal(it.take(0), "sent");
});

test("a key that went up in another window is forgotten as the window loses or gets the focus", () => {
  for (const by of ["blur", "focus"]) {
    const it = page();
    it.say("keydown", { key: "Enter" });
    it.say(by);
    it.say("focusin");
    it.clock.move(5_000);
    assert.equal(it.take(0), "sent", by);
  }
  const it = page();
  it.say("keydown", { key: "Tab" });
  it.say("blur");
  it.say("focusin");
  assert.equal(it.key(), "early", "Tab leads no focus any more");
  it.say("keydown", { key: "Enter" });
  it.say("blur");
  it.clock.move(5_000);
  assert.equal(it.repeat(), "held", "a key that is still down says that it repeats");
});

test("a key that is held sends one command where it went down on the control, and none where it did not", () => {
  const it = page({ controls: 2 });
  it.say("keydown", { key: "Enter" });
  assert.equal(it.take(0), "sent", "the key goes down on the control");
  for (let n = 0; n < 40; n += 1) {
    it.clock.move(50);
    assert.equal(it.repeat(), "kept", `the repeat ${n + 1} of the key`);
  }
  it.say("focusin");
  it.clock.move(5_000);
  assert.equal(it.repeat(1), "held", "the page moved the focus to another control, which sent nothing");
  it.say("keyup");
  assert.equal(it.key(), "sent", "the key goes down once more");
  it.clock.move(5_000);
  assert.equal(it.repeat(), "held", "a key that went down before the page heard of it");
  it.say("keyup");
  it.clock.move(5_000);
  it.say("keydown", { key: "Enter" });
  it.say("keydown", { key: "Tab" });
  it.say("focusin");
  assert.equal(it.repeat(), "held", "a key that went down on another element, from which the focus came");
  it.say("keyup");
  it.clock.move(5_000);
  it.say("focusin");
  it.say("keydown", { key: "Enter" });
  assert.equal(it.take(0), "early");
  it.clock.move(5_000);
  assert.equal(it.repeat(), "held", "the repeats of a press that came too soon");
});

test("the second click of a double click sends nothing, whatever stands there by then", () => {
  const it = page();
  assert.equal(it.click(), "sent");
  it.clock.move(200);
  assert.equal(it.click(), "again");
  it.guards[0]!.renew();
  it.clock.move(100);
  assert.equal(it.click(), "again", "the item gave way to the next one between the clicks");
  it.clock.move(500);
  assert.equal(it.click(), "sent");
});

test("a press on another control sends nothing in the half second after one that was taken, and that is said", () => {
  const it = page({ controls: 2 });
  assert.equal(it.key(), "sent");
  it.clock.move(499);
  assert.equal(it.key("Enter", 1), "early", "the next item");
  assert.equal(it.key(), "again", "the same control");
  it.clock.move(1);
  assert.equal(it.key("Enter", 1), "sent");
  assert.equal(it.key(), "early");
  assert.equal(page().key(), "sent", "a page of its own knows nothing of it");
});

test("a press names what the control was about", () => {
  const it = page();
  const taken = it.guards[0]!.take({ detail: 0, clientX: 0, clientY: 0 }, "Stop one");
  assert.ok(taken instanceof Press);
  assert.equal(taken.about, "Stop one");
});

test("a click that comes a moment after the finger went up counts from its touch, and one long after it is judged by itself", () => {
  const it = page({ fresh: true });
  it.clock.move(411);
  assert.equal(it.click({ held: 60, after: 77, by: "touch" }), "early", "the finger touched at 411 ms, and the click came at 548 ms");
  assert.equal(it.click({ held: 60, after: 77, by: "touch" }), "sent");
  it.clock.move(5_000);
  it.point("pointerdown");
  it.point("pointerup");
  it.guards[0]!.renew();
  it.clock.move(500);
  assert.equal(it.take(1), "sent", "a click of its own, on the control");
  it.clock.move(5_000);
  assert.equal(it.guards[0]!.take({ detail: 1, clientX: 500, clientY: 500 }, "an item"), "early", "one that is not on the control");
});

test("a key that is held beside the pointer says nothing of the press of the pointer", () => {
  const it = page({ fresh: true });
  it.move(500, 500);
  it.move(REST.x);
  it.say("keydown", { key: "Enter", repeat: true });
  it.clock.move(400);
  it.point("pointerdown");
  it.clock.move(200);
  it.say("keydown", { key: "Enter" });
  it.say("keyup");
  it.point("pointerup");
  assert.equal(it.take(1), "early", "the pointer went down at 400 ms");
  it.clock.move(1_000);
  it.say("keydown", { key: "Enter", repeat: true });
  assert.equal(it.click(), "sent");
});

test("one observer watches the page, however many controls it has, until the last one is gone", () => {
  const it = page({ controls: 3 });
  assert.equal(it.watching(), 1);
  it.change();
  it.change();
  assert.equal(it.clock.waiting, 2, "the second change puts the look off, and one count of the frames goes on");
  it.clock.move(0);
  assert.equal(it.clock.waiting, 0);
  it.stops[0]!();
  it.stops[1]!();
  assert.equal(it.watching(), 1);
  it.buttons[2]!.box = at(40);
  it.draw();
  assert.equal(it.click({ of: 2 }), "early", "the page is still watched");
  it.change();
  it.stops[2]!();
  assert.deepEqual([it.watching(), it.clock.waiting], [0, 0]);
});
