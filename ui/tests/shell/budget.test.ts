// The check of the build (`budget.ts`), held to builds of the test's own making in a temporary
// folder: a build that keeps every rule passes, and each rule broken alone is a breach that names
// it. The policy of the page is the daemon's without what only a header says. No address of
// another origin is written in this file: each is put together as the test runs.

import assert from "node:assert/strict";
import { mkdirSync, mkdtempSync, rmSync, writeFileSync } from "node:fs";
import { tmpdir } from "node:os";
import { dirname, join } from "node:path";
import { after, test } from "node:test";

import { NAMES_IN_BUILD, PAGE_POLICY, POLICY } from "../../src/shell/door/policy.ts";
import { BUILD_BYTES, check, COCKPIT, CONVERSE_BYTES, FIRST_LOAD_GZIP } from "./budget.ts";

const ROOT = mkdtempSync(join(tmpdir(), "hive-budget-"));
after(() => rmSync(ROOT, { recursive: true, force: true }));

/** An address of another origin, put together so that no file holds it. */
const ELSEWHERE = ["https", "://", "cdn.example.test/x.js"].join("");

/** The policy as the build writes it into a page, escaped as Vite escapes it. */
const META = `<meta http-equiv="Content-Security-Policy" content="${PAGE_POLICY.replaceAll("'", "&#39;")}">`;

/** The files of a build that keeps every rule. */
function clean(): Record<string, string> {
  return {
    "index.html": [
      "<!doctype html>",
      '<html lang="en">',
      "  <head>",
      `    ${META}`,
      '    <meta charset="utf-8" />',
      "    <title>Hive</title>",
      '    <script type="module" crossorigin src="/assets/index-a1.js"></script>',
      '    <link rel="stylesheet" crossorigin href="/assets/index-a1.css">',
      "  </head>",
      '  <body><div id="app"></div></body>',
      "</html>",
    ].join("\n"),
    "assets/index-a1.js": `const svg = "${NAMES_IN_BUILD[0]}"; import("./Cockpit-b2.js");`,
    "assets/index-a1.css": "body { color: #1b1f24; }",
    "assets/Cockpit-b2.js": 'export default "the Cockpit";',
    ".vite/manifest.json": JSON.stringify({
      "index.html": { file: "assets/index-a1.js", isEntry: true, dynamicImports: [COCKPIT], css: ["assets/index-a1.css"] },
      [COCKPIT]: { file: "assets/Cockpit-b2.js", isDynamicEntry: true, imports: ["index.html"] },
    }),
  };
}

let builds = 0;
/** A build in a folder of its own: the clean one with `change` made to its files. */
function build(change: (files: Record<string, string>) => void = () => {}): string {
  const files = clean();
  change(files);
  builds += 1;
  const dist = join(ROOT, `dist-${builds}`);
  for (const [name, text] of Object.entries(files)) {
    mkdirSync(dirname(join(dist, name)), { recursive: true });
    writeFileSync(join(dist, name), text);
  }
  return dist;
}

/** Letters and digits that gzip cannot make much smaller, the same at every run (xorshift). */
function noise(bytes: number): string {
  const letters = "abcdefghijklmnopqrstuvwxyzABCDEFGHIJKLMNOPQRSTUVWXYZ0123456789";
  let seed = 17;
  let text = "";
  while (text.length < bytes) {
    seed ^= seed << 13;
    seed ^= seed >>> 17;
    seed ^= seed << 5;
    seed >>>= 0;
    text += letters[seed % letters.length];
  }
  return text;
}

test("a build that keeps every rule passes, and is counted", () => {
  const report = check(build());
  assert.deepEqual(report.breaches, []);
  assert.ok(report.firstGzip > 0);
  assert.ok(report.built > 0);
});

/** Each rule broken alone, and the breach that it gives. */
const BROKEN: [string, (files: Record<string, string>) => void, RegExp][] = [
  ["an address of another origin in a chunk", (f) => (f["assets/Cockpit-b2.js"] += `fetch("${ELSEWHERE}")`), /Cockpit-b2.js names an address outside the page/],
  ["an address of another scheme", (f) => (f["assets/index-a1.js"] += `"${["wss", "://", "x.test"].join("")}"`), /index-a1.js names an address outside the page/],
  ["a data address in a style", (f) => (f["assets/index-a1.css"] += "a { background: url(data:image/png;base64,AAAA); }"), /index-a1.css names an address/],
  ["a protocol-relative font", (f) => (f["assets/index-a1.css"] += '@font-face { src: url("//x.test/f.woff2"); }'), /index-a1.css names an address/],
  ["a protocol-relative script", (f) => (f["assets/index-a1.js"] += 'import("//x.test/a.js");'), /index-a1.js names an address/],
  ["a file outside the assets", (f) => (f["robots.txt"] = "User-agent: *"), /robots.txt is no file that the daemon serves/],
  ["a map of the sources", (f) => (f["assets/index-a1.js.map"] = "{}"), /index-a1.js.map is a map of the sources/],
  ["no policy", (f) => (f["index.html"] = f["index.html"]!.replace(META, "")), /index.html carries no policy/],
  ["another policy", (f) => (f["index.html"] = f["index.html"]!.replace("&#39;none&#39;", "&#39;self&#39;")), /the policy of index.html is not PAGE_POLICY/],
  [
    "a script before the policy",
    (f) => (f["index.html"] = f["index.html"]!.replace(`    ${META}\n`, "").replace("<title>", `${META}<title>`).replace("<head>", '<head><script src="/assets/index-a1.js"></script>')),
    /loads something before its policy/,
  ],
  ["an inline script", (f) => (f["index.html"] = f["index.html"]!.replace("</body>", "<script>start()</script></body>")), /index.html holds an inline script/],
  ["an inline style", (f) => (f["index.html"] = f["index.html"]!.replace('<div id="app">', '<div id="app" style="color: red">')), /index.html holds an inline style/],
  ["a handler in an attribute", (f) => (f["index.html"] = f["index.html"]!.replace("<body>", '<body onload="start()">')), /handler of an event/],
  ["a script from outside the assets", (f) => (f["index.html"] = f["index.html"]!.replace("/assets/index-a1.js", "/index-a1.js")), /loads \/index-a1.js, which is not under \/assets\//],
  ["a first load over its budget", (f) => (f["assets/Cockpit-b2.js"] += `"${noise(FIRST_LOAD_GZIP * 2)}"`), /the first load is \d+ bytes compressed, over/],
  ["a build over its budget", (f) => (f["assets/Cockpit-b2.js"] += `"${"a".repeat(BUILD_BYTES)}"`), /the build of the shell and the Cockpit is \d+ bytes, over/],
  [
    "a chunk of 2 MB that the Cockpit imports later",
    (f) => {
      f["assets/Big-d4.js"] = `"${noise(2_000_000)}"`;
      lazy(f, "assets/Big-d4.js");
    },
    /the build of the shell and the Cockpit is \d+ bytes, over/,
  ],
  [
    "a font of 1 MB that the style of the entry loads",
    (f) => {
      f["assets/face-e5.woff2"] = noise(1_000_000);
      const manifest = JSON.parse(f[".vite/manifest.json"]!) as Record<string, { assets?: string[] }>;
      manifest["index.html"]!.assets = ["assets/face-e5.woff2"];
      f[".vite/manifest.json"] = JSON.stringify(manifest);
    },
    /the first load is \d+ bytes compressed, over/,
  ],
  [
    "a chunk of 2 MB that the shell imports later, which is no tab",
    (f) => {
      f["assets/Dialog-g7.js"] = `"${noise(2_000_000)}"`;
      later(f, "index.html", "src/shell/Dialog.vue", "assets/Dialog-g7.js");
    },
    /the build of the shell and the Cockpit is \d+ bytes, over/,
  ],
  [
    "a chunk of 2 MB that a chunk of the first load shared by the shell and the Cockpit imports later",
    (f) => {
      f["assets/shared-h8.js"] = "export const shared = 1;";
      f["assets/Big-h8.js"] = `"${noise(2_000_000)}"`;
      const manifest = JSON.parse(f[".vite/manifest.json"]!) as Record<string, { imports?: string[] }>;
      manifest["_shared-h8.js"] = { file: "assets/shared-h8.js" } as object;
      manifest["index.html"]!.imports = ["_shared-h8.js"];
      manifest[COCKPIT]!.imports = ["index.html", "_shared-h8.js"];
      f[".vite/manifest.json"] = JSON.stringify(manifest);
      later(f, "_shared-h8.js", "src/shell/Big.vue", "assets/Big-h8.js");
    },
    /the build of the shell and the Cockpit is \d+ bytes, over/,
  ],
  [
    "a chunk of 2 MB that the shell imports later, of a file at the root of the folder of the tabs, which is of no tab",
    (f) => {
      f["assets/Picker-i9.js"] = `"${noise(2_000_000)}"`;
      later(f, "index.html", "src/tabs/Picker.vue", "assets/Picker-i9.js");
    },
    /the build of the shell and the Cockpit is \d+ bytes, over/,
  ],
  ["a file under the assets that no chunk names", (f) => (f["assets/stray-f6.js"] = "export {};"), /assets\/stray-f6.js is named by no chunk/],
  [
    "a manifest without the Cockpit",
    (f) => (f[".vite/manifest.json"] = JSON.stringify({ "index.html": { file: "assets/index-a1.js", isEntry: true } })),
    /the manifest names no src\/tabs\/cockpit\/Cockpit.vue/,
  ],
];

/** Makes `file` a chunk that the Cockpit imports when it runs. */
function lazy(files: Record<string, string>, file: string): void {
  later(files, COCKPIT, "src/tabs/cockpit/Later.vue", file);
}

/** Makes `file` the chunk of the module `key`, which the chunk `by` of the manifest imports when it
 * runs. */
function later(files: Record<string, string>, by: string, key: string, file: string): void {
  const manifest = JSON.parse(files[".vite/manifest.json"]!) as Record<string, { dynamicImports?: string[] }>;
  manifest[key] = { file, isDynamicEntry: true, imports: ["index.html"] } as object;
  manifest[by]!.dynamicImports = [...(manifest[by]!.dynamicImports ?? []), key];
  files[".vite/manifest.json"] = JSON.stringify(manifest);
}

test("a chunk that the Cockpit or the shell imports later counts in the build, and not in the first load", () => {
  const plain = check(build());
  for (const by of [COCKPIT, "index.html"]) {
    const report = check(
      build((f) => {
        f["assets/Later-d4.js"] = "a".repeat(10_000);
        later(f, by, "src/shell/Later.vue", "assets/Later-d4.js");
      }),
    );
    assert.deepEqual(report.breaches, [], by);
    assert.equal(report.built, plain.built + 10_000, by);
    assert.equal(report.firstGzip, plain.firstGzip, by);
  }
});

/** The script of the clean build, up to its end tag. */
const SCRIPT = '<script type="module" crossorigin src="/assets/index-a1.js">';

/** What a browser takes though it is written in another way than the build writes it: the breach, what of the
 * clean page is replaced, and by what. */
const WRITTEN: [RegExp, string, string[]][] = [
  [
    /holds an inline script/,
    "</body>",
    ["<script>start()</script ></body>", "<script>start()</script\n></body>", "<script>start()</script/x></body>", "<SCRIPT>start()</SCRIPT></body>", "<script>start()</body>"],
  ],
  [/holds an inline script/, `${SCRIPT}</script>`, [SCRIPT, `${SCRIPT}start()</script >`, `${SCRIPT}</scripts>`]],
  [/holds an inline style/, '<div id="app">', ["<div style = 'color: red'>", "<div id=app STYLE=color:red>", '<div id="app"style="color: red">', "<div/style=color:red>", "<STYLE></STYLE><div>"]],
  [/handler of an event/, "<body>", ["<body onload = 'start()'>", "<body ONLOAD=start()>", '<body id="b"onload="start()">', "<body/onload=start()>"]],
  [/loads \/index-a1.js, which is not under/, 'src="/assets/index-a1.js"', ["src='/index-a1.js'", "src=/index-a1.js", 'SRC = "/index-a1.js"', 'src="/index-a1.js" src="/assets/index-a1.js"']],
  [/carries no policy/, META, [`<!-- ${META} -->`]],
  [/loads something before its policy/, "<head>", ['<script src="/assets/index-a1.js"></script><head>', "<head><LINK rel=stylesheet href=/assets/index-a1.css>"]],
];

for (const [breach, clean, forms] of WRITTEN) {
  for (const form of forms) {
    test(`${JSON.stringify(form)} is a breach`, () => {
      const { breaches } = check(
        build((f) => {
          assert.ok(f["index.html"]!.includes(clean));
          f["index.html"] = f["index.html"]!.replace(clean, form);
        }),
      );
      assert.ok(breaches.some((text) => breach.test(text)), JSON.stringify(breaches));
    });
  }
}

test("a page that keeps every rule passes in whichever way a browser reads its tags", () => {
  const { breaches } = check(
    build((f) => {
      f["index.html"] = f["index.html"]!.replace(`${SCRIPT}</script>`, "<SCRIPT type=module src = '/assets/index-a1.js'>\n</SCRIPT\n>").replace("<meta http-equiv=", "<!-- the policy --><META HTTP-EQUIV = ");
    }),
  );
  assert.deepEqual(breaches, []);
});

for (const [what, change, breach] of BROKEN) {
  test(`${what} is a breach`, () => {
    const { breaches } = check(build(change));
    assert.ok(breaches.some((text) => breach.test(text)), `${what}: ${JSON.stringify(breaches)}`);
  });
}

test("the build leaves out the chunks of another tab that the shell imports later, which hold a budget of their own", () => {
  const plain = check(build());
  const report = check(
    build((f) => {
      // The tab of the graph, a chunk that it imports, and one that it imports later.
      f["assets/Graph-c3.js"] = `"${noise(BUILD_BYTES)}"`;
      f["assets/layout-c3.js"] = `"${noise(BUILD_BYTES)}"`;
      f["assets/Detail-c3.js"] = `"${noise(BUILD_BYTES)}"`;
      later(f, "index.html", "src/tabs/graph/Graph.vue", "assets/Graph-c3.js");
      const manifest = JSON.parse(f[".vite/manifest.json"]!) as Record<string, { imports?: string[] }>;
      manifest["_layout-c3.js"] = { file: "assets/layout-c3.js" } as object;
      manifest["src/tabs/graph/Graph.vue"]!.imports = ["index.html", "_layout-c3.js"];
      f[".vite/manifest.json"] = JSON.stringify(manifest);
      later(f, "src/tabs/graph/Graph.vue", "src/tabs/graph/Detail.vue", "assets/Detail-c3.js");
    }),
  );
  assert.deepEqual(report.breaches, []);
  assert.equal(report.built, plain.built);
  assert.equal(report.firstGzip, plain.firstGzip);
});

test("what the conversation loads by itself has a budget of its own, and what the start loads counts there", () => {
  const plain = check(build());
  assert.equal(plain.converse, 0);
  const [list, icons] = ["src/converse/Names.vue", "_icons-d4.js"];
  /** A build whose Cockpit loads a list of the conversation later, or at once, which imports a chunk of this size. */
  const given = (bytes: number, atOnce = false): string =>
    build((f) => {
      f["assets/Names-d4.js"] = "the list";
      f["assets/icons-d4.js"] = "i".repeat(bytes - "the list".length);
      later(f, COCKPIT, list, "assets/Names-d4.js");
      const manifest = JSON.parse(f[".vite/manifest.json"]!) as Record<string, { imports?: string[] }>;
      manifest[icons] = { file: "assets/icons-d4.js" } as object;
      manifest[list]!.imports = ["index.html", icons];
      if (atOnce) manifest[COCKPIT]!.imports!.push(list);
      f[".vite/manifest.json"] = JSON.stringify(manifest);
    });
  const full = check(given(CONVERSE_BYTES));
  assert.deepEqual([full.breaches, full.converse, full.built, full.firstGzip], [[], CONVERSE_BYTES, plain.built, plain.firstGzip]);
  assert.deepEqual(check(given(CONVERSE_BYTES + 1)).breaches, [`what the conversation loads by itself is ${CONVERSE_BYTES + 1} bytes, over ${CONVERSE_BYTES}`]);
  const start = check(given(100, true));
  assert.deepEqual([start.converse, start.built], [0, plain.built + 100]);
  assert.match(check(given(BUILD_BYTES, true)).breaches.join("; "), /the build of the shell and the Cockpit is \d+ bytes, over/);
});

test("the policy of the page is the daemon's without what only a header says, and admits nothing from elsewhere", () => {
  assert.equal(PAGE_POLICY, "default-src 'self'; connect-src 'self'; base-uri 'none'; form-action 'none'");
  assert.equal(POLICY.split("; ").filter((directive) => !directive.startsWith("frame-ancestors")).join("; "), PAGE_POLICY);
  assert.match(POLICY, /(^|; )frame-ancestors 'none'(;|$)/);
  for (const directive of POLICY.split("; ")) {
    const [, ...sources] = directive.split(" ");
    for (const source of sources) assert.ok(source === "'self'" || source === "'none'", `${directive} admits ${source}`);
  }
});
