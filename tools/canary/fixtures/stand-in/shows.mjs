// The text of a screen of `screens.json`, as the stand-in of the harness draws it and as a test reads
// it: its words, and in the place of `{list}` its answers, one a row, with the pointer at one.

/**
 * A screen of `screens.json`: its words, and where it is a list, its answers, the one at which the
 * pointer stands when it shows, the one that answers it as the canary needs, and whether its answers
 * carry numbers. A screen without answers is answered by Enter.
 * @typedef {{ name: string, shows: string, answers?: string[], at?: number, answer?: string, numbered?: boolean }} Shown
 */

/**
 * The text of a screen with the pointer at an answer.
 * @param {Shown} screen
 * @param {number} [at] the place of the answer, that of the start where none is given
 * @returns {string}
 */
export const textOf = (screen, at = screen.at ?? 0) => screen.shows.replace("{list}", () => (screen.answers ?? []).map((answer, index) => `${index === at ? "\u276f" : " "} ${screen.numbered ? `${index + 1}. ` : ""}${answer}`).join("\n"));
