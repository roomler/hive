// What the conversation says of a prompt, in the words that the terminal UI uses as well. "Sent" is what the page
// did, and "Taken up" is what the harness said of the prompt: a hook of the person can refuse it after that. So nothing
// here says that the agent has it.

import type { SessionView } from "../../../../api/generated.ts";
import { fits } from "../words.ts";
import type { PromptStand } from "./prompts.ts";
import { inTurn, isOver } from "./takes.ts";

/** What stands with a prompt that the conversation does not hold yet. `view` is the session as Hive knows it. */
export function saidOfPrompt(stand: PromptStand, view: SessionView | null): string {
  switch (stand.at) {
    case "sending":
      return "Sending the prompt.";
    case "sent":
      if (view !== null && isOver(view)) return "Sent, and the session ended before the conversation showed it.";
      return `Sent. ${view !== null && inTurn(view) ? "The session is in a turn, and takes it up when it gets to it. " : ""}It stands here until the conversation holds it.`;
    case "taken":
      if (view !== null && isOver(view)) return "Taken up, and the session ended before the conversation showed it.";
      return "Taken up by the session. It stands here until the conversation holds it.";
    case "refused":
      return notSent(stand.why);
    case "unknown":
      return `It is not known whether the prompt was sent. ${stand.why} Look whether the conversation shows it before you send it again.`;
  }
}

/** What is said of a prompt that was not sent. */
export const notSent = (why: string): string => `Not sent. ${why}`;

export const EMPTY = "The prompt is empty.";
export const TOO_LONG = "The prompt is longer than 15 KiB, the most that is sent at once. Put it into a file of the folder of the session, and name that file in the prompt.";
export const ASKED = "The session waits for your answer above. A prompt goes to it after that.";
/** What the line under the field says of its keys, and while a turn runs also where a prompt goes: into that turn, once the
 * tool that runs gave its result, and where the agent calls none any more, into a turn after it. */
export const KEYS = {
  idle: "Enter sends. Shift and Enter begin a line. Up arrow: your earlier prompts, as far as this page holds them.",
  inTurn: "Enter sends, behind the tool or the turn that runs now. Escape interrupts. Up arrow: your earlier prompts, as far as this page holds them.",
};
/** The line while the page does not know where the session stands, and an arrow leads to more than the field holds. */
export const BEHIND = "Up arrow: your earlier prompts, with what you changed in them and did not send.";
/** The line while a prompt of before stands in the field, so many steps back from what the person typed. */
export const earlier = (back: number): string => `Your earlier prompt, ${back} back. Down arrow: forward, up to what you typed.`;
/** The same for a keyboard of the screen. */
export const BY_BUTTON = {
  idle: "Enter begins a line, and the button sends.",
  inTurn: "Enter begins a line, and the button sends, behind the tool or the turn that runs now.",
};
/** What is said beside an interrupt that was sent, where a prompt is not taken up yet. */
export const STILL_RUNS = "A prompt that you sent and that waits begins after it.";
export const BUSY = "Another command of this session is on its way.";

/** Why what the person wrote is not sent now, or `null` where it may be. `busy`: whether a command of the session is
 * on its way. */
export function waitsOf(text: string, busy: boolean): string | null {
  if (text.trim() === "") return EMPTY;
  if (!fits(text)) return TOO_LONG;
  return busy ? BUSY : null;
}
