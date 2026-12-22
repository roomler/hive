// A text of the conversation as the page writes it: every character that is not seen stands as its escape
// (`../../shell/visible.ts`), but for the one that an emoji is written with.
//
// U+FE0F after a pictograph asks for its picture in colours, as in a heart or a warning sign, and after a
// digit for the key with that digit. There it is seen, by how the character before it is drawn, and one
// stands there at the most. Written as its escape it would stand in every second line of what an agent
// says. Anywhere else, and a second one after the first, it is an escape as any other. What the person is
// asked to answer is no text of the conversation, and there the escape stands always.

import { visible } from "../../shell/visible.ts";

/** U+FE0F where it chooses the picture of the character before it. */
const PICTURE = /(?<=\p{Extended_Pictographic})\u{fe0f}|(?<=[0-9#*])\u{fe0f}(?=\u{20e3})/u;

export function readable(text: string): string {
  return text.split(PICTURE).map(visible).join("\u{fe0f}");
}
