// A component of the page mounted in the test's own process, for what the HTML of one drawing does
// not show: what a component keeps when its props change. Vite compiles the component as it does for
// a browser, and Vue draws it into a tree of plain objects in place of a document: the elements,
// their texts and the handlers of their events. No browser and no layout: a focus, a style and a key
// are the layer of the browser flows (`ends/`).

import { createRunnableDevEnvironment, createServer, isRunnableDevEnvironment, type Plugin } from "vite";
import * as Vue from "vue";
import { createRenderer, h, nextTick, shallowReactive, type App, type Component } from "vue";

import type { Shell } from "../../src/shell/context.ts";
import { UI } from "./render.ts";

/** A node of the tree: an element by its tag, or a text or a comment, whose tag is empty. */
interface Drawn {
  tag: string;
  text: string;
  props: Record<string, unknown>;
  parent: Drawn | null;
  children: Drawn[];
}

const node = (tag: string, text = ""): Drawn => ({ tag, text, props: {}, parent: null, children: [] });

function remove(child: Drawn): void {
  child.parent?.children.splice(child.parent.children.indexOf(child), 1);
  child.parent = null;
}

const renderer = createRenderer<Drawn, Drawn>({
  createElement: (tag) => node(tag),
  createText: (text) => node("", text),
  createComment: () => node(""),
  setText: (of, text) => void (of.text = text),
  setElementText(of, text) {
    of.children.forEach((child) => (child.parent = null));
    of.children = text === "" ? [] : [{ ...node("", text), parent: of }];
  },
  insert(child, parent, anchor) {
    remove(child);
    child.parent = parent;
    parent.children.splice(anchor == null ? parent.children.length : parent.children.indexOf(anchor), 0, child);
  },
  remove,
  parentNode: (of) => of.parent,
  nextSibling: (of) => of.parent?.children[of.parent.children.indexOf(of) + 1] ?? null,
  patchProp: (of, key, _last, next) => void (of.props[key] = next),
});

const textOf = (of: Drawn): string => of.text + of.children.map(textOf).join("");
const elements = (of: Drawn, tag: string): Drawn[] => [...(of.tag === tag ? [of] : []), ...of.children.flatMap((child) => elements(child, tag))];

/** Leaves the styles of a component out: the module of a style writes into the document. */
const unstyled: Plugin = {
  name: "hive-unstyled",
  enforce: "pre",
  resolveId: (id) => (id.includes("type=style") ? "\0unstyled" : undefined),
  load: (id) => (id === "\0unstyled" ? "" : undefined),
};

/** Gives a component under a shell the Vue of this process, by its own exports: Vite compiles a copy
 * for the others, with which a ref that the component makes draws nothing again and what it does once
 * it is mounted, such as to measure itself, does not run. */
const shared: Plugin = {
  name: "hive-shared-vue",
  enforce: "pre",
  resolveId: (id) => (id === "vue" ? "\0vue" : undefined),
  load(id) {
    if (id !== "\0vue") return undefined;
    (globalThis as { hiveVue?: typeof Vue }).hiveVue = Vue;
    return `export const { ${Object.keys(Vue).filter((name) => name !== "default" && name !== "module.exports").join(", ")} } = globalThis.hiveVue;`;
  },
};

/** A mounted component. */
export interface Mounted {
  /** The texts of its buttons, in their order. */
  buttons(): string[];
  /** Presses the one button of this text, and waits until the component is drawn again. */
  click(text: string): Promise<void>;
  /** Gives the component these props beside the ones it has, and waits until it is drawn again. */
  update(props: Record<string, unknown>): Promise<void>;
  /** Takes it down. Called at the end of the test. */
  close(): Promise<void>;
}

/** Mounts the component at `path`, from `ui/`, with `props`, under `shell` where it takes one. */
export async function mount(path: string, props: Record<string, unknown>, shell?: Shell): Promise<Mounted> {
  const server = await createServer({
    root: UI,
    configFile: `${UI}/vite.config.ts`,
    logLevel: "error",
    plugins: shell === undefined ? [unstyled] : [unstyled, shared],
    appType: "custom",
    server: { middlewareMode: true, hmr: false, ws: false },
    environments: {
      // Compiled for a client, run in this process, and with the Vue of this process.
      mounted: {
        consumer: "client",
        resolve: { external: ["vue"] },
        optimizeDeps: { noDiscovery: true },
        dev: { moduleRunnerTransform: true, createEnvironment: (name, config) => createRunnableDevEnvironment(name, config) },
      },
    },
  });
  const given = shallowReactive({ ...props });
  const root = node("root");
  let app: App<Drawn>;
  try {
    const environment = server.environments.mounted!;
    if (!isRunnableDevEnvironment(environment)) throw new Error("the environment of a mounted component runs no module");
    const { default: component } = (await environment.runner.import(path)) as { default: Component };
    app = renderer.createApp({ render: () => h(component, { ...given }) });
    if (shell !== undefined) {
      // The key is the symbol of the module that the component imports.
      const { SHELL } = (await environment.runner.import("/src/shell/context.ts")) as typeof import("../../src/shell/context.ts");
      app.provide(SHELL, shell);
    }
    app.mount(root);
  } catch (error) {
    await server.close();
    throw error;
  }
  return {
    buttons: () => elements(root, "button").map(textOf),
    async click(text) {
      const found = elements(root, "button").filter((button) => textOf(button) === text);
      if (found.length !== 1) throw new Error(`${found.length} buttons say ${JSON.stringify(text)}`);
      (found[0]!.props.onClick as () => void)();
      await nextTick();
    },
    async update(more) {
      Object.assign(given, more);
      await nextTick();
    },
    async close() {
      app.unmount();
      await server.close();
    },
  };
}
