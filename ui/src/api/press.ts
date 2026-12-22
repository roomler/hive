// What a command of the API is sent for: one press of the person on the control that sends it.
//
// The client asks for one with each command (`Api.command` of [`./client.ts`]), and the guard of the
// control alone makes one ([`../shell/send/guard.ts`]), for a press that was meant for what the
// control says. So no other element of the page sends a command: the type check asks for a press,
// and a test of the sources holds who imports the class (`tests/shell/rules.test.ts`).

/** One press of the person. It sends one command, in the turn of the page in which the person
 * pressed: a second command, and one that waited for something first, ask for a press of their own,
 * since what the person saw may be gone by then. */
export class Press {
  /** What the control was about as the person pressed it, in its words. */
  readonly about: string;
  #over = false;
  #givenUp = false;

  constructor(about: string) {
    this.about = about;
  }

  /** Uses the press for a command, or throws where it sent one before or its turn is over. */
  use(): void {
    if (this.#over) throw new Error(`the press on ${JSON.stringify(this.about)} sent a command before, or its turn is over: each command takes a press of its own, at once`);
    this.#over = true;
  }

  /** The turn of the press is over: it sends nothing any more. */
  end(): void {
    this.#over = true;
  }

  /** The page waits for the command of this press no more, and has said what became of it: that it is not
   * known. The client then sends it no second time. The first send is not broken off, since an answer that
   * comes late is still said. */
  giveUp(): void {
    this.#givenUp = true;
  }

  /** Whether the page gave the command up. */
  get givenUp(): boolean {
    return this.#givenUp;
  }
}
