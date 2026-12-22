// The words of an agent as the page writes them: text in which every character shows.
//
// The Cockpit writes the words of an item of the inbox so, and the view of a conversation every text
// of it. It stands here since a character that hides or turns the text around it has to show on every
// page alike.

/** What a character of an agent's words may not do: act as a control character, turn the direction
 * of the text around it, or stand unseen, as the fillers that are drawn as a blank do. */
const UNSEEN = /[\p{Cc}\p{Cf}\p{Default_Ignorable_Code_Point}\p{Zl}\p{Zp}\u2800]/gu;

/** `text` with every such character but a new line and a tab written as its escape, as `\u{1b}`, as the
 * terminal writes it. */
export function visible(text: string): string {
  return text.replace(/\r\n/g, "\n").replace(UNSEEN, (one) => (one === "\n" || one === "\t" ? one : `\\u{${one.codePointAt(0)!.toString(16)}}`));
}
