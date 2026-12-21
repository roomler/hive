// The text of the HTML that the server renders of a card, as the tests of the parts and the pictures
// of the sample runs read it.

/** The text of a page, read in one walk: a tag is a space, a comment, as Vue's marks of a fragment,
 * is nothing, the three marks of HTML that the renderer writes are read, and the spaces are joined. */
export function text(html: string): string {
  let said = "";
  let start = -1;
  for (let at = 0; at < html.length; at += 1) {
    const char = html[at]!;
    if (start < 0 && char === "<") start = at;
    else if (start < 0) said += char;
    else if (char === ">") {
      if (!html.startsWith("<!--", start)) said += " ";
      start = -1;
    }
  }
  return said.replaceAll("&lt;", "<").replaceAll("&gt;", ">").replaceAll("&amp;", "&").replace(/\s+/g, " ").trim();
}

/** The lines of a card, the text of each of its paragraphs in the order of the card. */
export function linesOf(html: string): string[] {
  return html.split("</p>").slice(0, -1).map(text);
}
