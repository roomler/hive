// The contrast of the colours of the page, in the light and the dark scheme, by the relative
// luminance of WCAG 2.2: text 4.5:1 on what it stands on, and a bar, a line that carries meaning
// and the ring of the focus 3:1. The browser flows hold the same for what each page draws.

import assert from "node:assert/strict";
import { readFileSync } from "node:fs";
import { join } from "node:path";
import { test } from "node:test";

import { UI } from "../kit/render.ts";

/** The pairs that the page draws: a colour, what it stands on, and the least ratio. */
const PAIRS: [string, string, number][] = [
  ["--text", "--surface", 4.5],
  ["--text", "--raised", 4.5],
  ["--muted", "--surface", 4.5],
  ["--muted", "--raised", 4.5],
  ["--warn-text", "--surface", 4.5],
  ["--warn-text", "--raised", 4.5],
  ["--alarm-text", "--surface", 4.5],
  ["--alarm-text", "--raised", 4.5],
  ["--line", "--surface", 3],
  ["--line", "--raised", 3],
  ["--focus", "--surface", 3],
  ["--focus", "--raised", 3],
];

test("the colours of the page are its own tokens alone, and each scheme names every token", () => {
  const css = readFileSync(join(UI, "src", "shell", "theme.css"), "utf8");
  const [light, dark] = schemes(css);
  const named = new Set(PAIRS.flatMap(([fore, back]) => [fore, back]));
  for (const token of named) {
    assert.ok(light!.has(token), `the light scheme names ${token}`);
    assert.ok(dark!.has(token), `the dark scheme names ${token}`);
  }
  const outside = css.replace(/:root\s*\{[^}]*\}/g, "");
  assert.deepEqual(outside.match(/#[0-9a-f]{3,8}\b|rgba?\(|hsla?\(/gi) ?? [], [], "a colour outside the tokens holds no pair to its contrast");
});

function luminance(hex: string): number {
  const [r, g, b] = [1, 3, 5].map((at) => {
    const c = parseInt(hex.slice(at, at + 2), 16) / 255;
    return c <= 0.04045 ? c / 12.92 : ((c + 0.055) / 1.055) ** 2.4;
  });
  return 0.2126 * r! + 0.7152 * g! + 0.0722 * b!;
}

export function ratio(a: string, b: string): number {
  const [hi, lo] = [luminance(a), luminance(b)].sort((x, y) => y - x);
  return (hi! + 0.05) / (lo! + 0.05);
}

function schemes(css: string): Map<string, string>[] {
  const blocks = [...css.matchAll(/:root\s*\{([^}]*)\}/g)].map((match) => match[1]!);
  return blocks.map((block) => new Map([...block.matchAll(/(--[a-z-]+):\s*(#[0-9a-f]{6})/g)].map((m) => [m[1]!, m[2]!])));
}

test("every pair of colours holds its contrast in both schemes", () => {
  const css = readFileSync(join(UI, "src", "shell", "theme.css"), "utf8");
  const [light, dark] = schemes(css);
  for (const [name, scheme] of [["light", light!], ["dark", new Map([...light!, ...dark!])]] as const) {
    for (const [fore, back, least] of PAIRS) {
      const got = ratio(scheme.get(fore)!, scheme.get(back)!);
      assert.ok(got >= least, `${fore} on ${back} in the ${name} scheme is ${got.toFixed(2)}:1, under ${least}:1`);
    }
  }
});
