// Which tools run now, from the events of the log: a call that began and of which no end is known.
//
// The end of a call names the harness's id of it, or its tool alone where the harness gives none, and
// then ends the oldest call of that tool that runs. The end of a turn ends every call of the turn, since a
// harness that was interrupted says no end of a call. A list that is read on after a cursor may give an
// event again, at its last change: a call whose end was read is not begun again by it.

import type { AgentId, Event, EventItem } from "../../api/generated.ts";

/** A call that runs. */
export interface Call {
  tool: string;
  /** When it began, in milliseconds since 1970. */
  at: number;
}

export class Calls {
  readonly #open = new Map<string, Call & { turn: string | null }>();
  readonly #ended = new Set<string>();

  /** Takes the events of the agent, and passes over those of any other. */
  take(items: readonly EventItem[], agent: AgentId): void {
    for (const item of items) if (item.state === "read" && item.event.agent === agent) this.#event(item.event);
  }

  /** The calls that run, the oldest first. */
  running(): Call[] {
    return [...this.#open.values()].sort((a, b) => a.at - b.at).map(({ tool, at }) => ({ tool, at }));
  }

  #event(event: Event): void {
    const { harness_id: id, tool } = event.data;
    const name = typeof tool === "string" ? tool : "";
    if (event.kind === "tool.called") {
      const key = typeof id === "string" ? id : event.id;
      if (!this.#ended.has(key)) this.#open.set(key, { tool: name, at: Date.parse(event.at), turn: event.turn ?? null });
    } else if (event.kind === "tool.finished") {
      const key = typeof id === "string" ? id : [...this.#open].filter(([, call]) => call.tool === name).sort(([, a], [, b]) => a.at - b.at)[0]?.[0];
      if (key === undefined) return;
      this.#ended.add(key);
      this.#open.delete(key);
    } else if (event.kind === "turn.ended") {
      for (const [key, call] of this.#open) {
        if (call.turn === null || call.turn !== (event.turn ?? null)) continue;
        this.#ended.add(key);
        this.#open.delete(key);
      }
    }
  }
}
