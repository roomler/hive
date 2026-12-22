// The question before a stop or a pause of a session. The page has one, for whichever row asked, and draws
// it outside the lists (`Ask.vue`), so that no move, change or leaving of a row touches it.
//
// Until the page knows whether the installation has more than one node, a question about a session whose
// node its row did not name says that it asks for it, and its answer waits. While the question is open
// its session is asked for as the live stream marks something stale. Where it ended meanwhile, or the
// daemon no longer knows it, the question says so and takes no answer. A look that fails changes nothing.

import { computed, type ComputedRef, type ShallowRef, shallowRef } from "vue";

import type { Api } from "../../../api/client.ts";
import type { Press } from "../../../api/press.ts";
import type { Shell } from "../../../shell/context.ts";
import type { PanelName } from "../parts.ts";
import { type Commands, commandsOf, FOLLOW_MINUTES } from "./commands.ts";
import { Follow, type Given, sessionOf } from "./follow.ts";
import { NODE_ASKED, Nodes } from "./nodes.ts";
import { type Action, type Row, type Where, whoSaid } from "./steer.ts";

/** What the person is asked. */
export interface Asked {
  action: Action;
  /** The session, as its row named it when it asked. */
  row: Row;
  panel: PanelName;
}

/** The question of the page. */
export class Question {
  readonly asked: ShallowRef<Asked | null> = shallowRef(null);
  /** Why the session of the question can no longer be acted on, or `null` while it can. */
  readonly over: ShallowRef<string | null> = shallowRef(null);
  /** What the page knows of the node of the session of the question. */
  readonly where: ComputedRef<Where>;
  readonly #commands: Commands;
  readonly #given: Given;
  readonly #follow: Follow;
  readonly #nodes: Nodes;
  #until = 0;

  constructor(given: Given, commands: Commands) {
    this.#given = given;
    this.#commands = commands;
    this.#follow = new Follow(given, () => this.#look());
    this.#nodes = new Nodes(given);
    this.where = computed(() => this.#nodes.whereOf(this.asked.value?.row.node));
  }

  /** The person asks for an action on the session of a row, unless a command on it is on its way. */
  ask(action: Action, row: Row, panel: PanelName): void {
    if (this.#commands.held.value.get(row.id)?.stand.at === "sending") return;
    this.asked.value = { action, row, panel };
    this.over.value = null;
    this.#until = this.#given.clock.now() + FOLLOW_MINUTES * 60_000;
    this.#follow.renews();
    this.#follow.begins();
    if (row.node == null) void this.#nodes.count();
  }

  /** The person leaves the session as it is, or the page. */
  keep(): void {
    this.asked.value = null;
    this.#follow.ends();
  }

  /** Why the answer waits, or `null` where the question takes one. */
  waits(): string | null {
    if (this.over.value !== null) return this.over.value;
    return this.where.value === "asking" ? NODE_ASKED : null;
  }

  /** The person answers. The press sends in the turn of its handler alone. */
  confirm(press: Press): void {
    const asked = this.asked.value;
    if (asked === null || this.waits() !== null) return;
    void this.#commands.send(press, { action: asked.action, on: asked.row.id }, { who: whoSaid(asked.row, this.where.value), panel: asked.panel });
    this.keep();
  }

  async #look(): Promise<number | null> {
    const asked = this.asked.value;
    if (asked === null) return null;
    const view = await sessionOf(this.#given, asked.row.id);
    if (this.asked.value !== asked) return null;
    if (view === null) return this.#given.clock.now() < this.#until ? this.#until : null;
    if (view !== "gone" && view.state !== "ended") return null;
    this.over.value = view === "gone" ? "The daemon no longer knows the session." : `The session ended, so there is nothing to ${asked.action}.`;
    this.#follow.ends();
    return null;
  }
}

/** The question of each shell. */
const OF = new WeakMap<Api, Question>();

/** The question of the page under `shell`. */
export function questionOf(shell: Shell): Question {
  let question = OF.get(shell.api);
  if (question === undefined) OF.set(shell.api, (question = new Question(shell, commandsOf(shell))));
  return question;
}
