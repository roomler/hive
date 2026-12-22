// Whether the installation has more than one node, which a question asks for where the row that it is
// about names none: the question then says that it asks, and its answer waits.

import { type ShallowRef, shallowRef } from "vue";

import { type Given, inTime } from "./follow.ts";
import type { Where } from "./steer.ts";

/** What a question knows of the nodes. */
export class Nodes {
  /** Whether there is more than one, or this could not be read, or `null` until the page knows. */
  readonly more: ShallowRef<boolean | null> = shallowRef(null);
  readonly #given: Given;
  #counts = 0;

  constructor(given: Given) {
    this.#given = given;
  }

  /** Reads them for the question that opens now. */
  async count(): Promise<void> {
    const count = ++this.#counts;
    this.more.value = null;
    let more = true;
    try {
      more = (await inTime(this.#given.clock, this.#given.api.get("nodes.list"))).items.length > 1;
    } catch {
      // Where it could not be read, the question says that the node is not known.
    }
    if (count === this.#counts) this.more.value = more;
  }

  /** What is known of the node of a session whose row names it so. */
  whereOf(node: string | null | undefined): Where {
    if (node != null || this.more.value === false) return "one";
    return this.more.value === null ? "asking" : "lost";
  }
}

/** Why an answer waits while the page asks for the nodes. */
export const NODE_ASKED = "The answer waits until the page knows the node.";
