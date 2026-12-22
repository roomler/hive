// The words of a card that hold a figure, so that a line too wide for its card cuts its words and
// never a figure: `$1234.56 +120 unpriced` is the figure `$1234.56 +120` and the word `unpriced`.
// `../parts/Figure.vue` draws them.
//
// A line of few characters fits every card in every font, and each thing that it says is drawn as
// one text. Only a longer line is drawn in parts, of which the words may shrink: a text drawn in
// parts sets its letters by less than a pixel otherwise than the same text drawn whole.

/** A part of what a card says: words, which a card cuts for room, or a figure, which it never does. */
export interface Part {
  /** Its text, with the space before it where it is not the first, so that the parts one after the
   * other are the whole. */
  text: string;
  figure: boolean;
}

/** The most characters of a line of an agent card, a space between two things that it says among
 * them, that fit the least width of a card in DejaVu Sans, the widest font that a system gives the
 * page, whose figures take 8.3 pixels each there. The words of the strip fit beside its bar at the
 * same number. */
export const AGENT_LINE_HOLDS = 24;
/** The same of the run card, whose text is larger, and which is wider than an agent card. */
export const RUN_LINE_HOLDS = 28;
/** The most characters of the number and the name of an agent that the first line of its card holds
 * beside the button to fold. */
export const NAME_HOLDS = 12;

/** Whether a line that says `said` is drawn in parts, since it may not fit the least width of a card
 * whose lines hold `holds` characters. A word that has given way takes the room of a space still. */
export function tight(said: readonly string[], holds: number): boolean {
  return said.join(" ").length > holds;
}

/** The parts of `said`: a word with a digit is a figure, any other is a word, and neighbours of one
 * kind are one part. */
export function partsOf(said: string): Part[] {
  const parts: Part[] = [];
  for (const [at, word] of said.split(" ").entries()) {
    const text = at === 0 ? word : ` ${word}`;
    const figure = /\d/.test(word);
    const last = parts.at(-1);
    if (last?.figure === figure) last.text += text;
    else parts.push({ text, figure });
  }
  return parts;
}
