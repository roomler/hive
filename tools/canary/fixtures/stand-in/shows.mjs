// The text of a screen of `screens.json`, as the stand-in of the harness draws it and as a test reads it.
//
// The screens of a fresh profile and the question of a permission are those of the harness as it is: Claude
// Code 2.1.354 and 2.1.358 showed them on Linux, with an invented key and an invented provider, and the two
// differ in the release alone. The setup of the terminal is the one that they show in the terminal of an
// editor. What differs from session to session stands in braces: `{release}`, `{key}`, the last twenty characters of the key, `{cwd}`, the folder of the project, and `{command}` and
// `{description}` of the call that asks, for which `described` holds the rows of the forms that are no single
// row of the call's own words. `{docs}` is the address of the harness's pages, since a fixture holds
// no address, `{welcome}` its welcome, and `{list}` the answers.
import fs from "node:fs";
import { DOCS } from "../../session.mjs";

/**
 * A screen of `screens.json`: its words, and where it is a list, its answers as rows, what stands before the
 * pointer, the answer at which the pointer stands when it shows, and the one that answers it as the canary
 * needs. A screen without answers is answered by Enter.
 * @typedef {{ name: string, shows: string, indent?: string, answers?: string[], at?: number, answer?: string }} Shown
 */

/**
 * What a call says of its command, null where it says nothing, and the rows that the harness draws for it in
 * the place of `{description}`, as the two releases drew them: one that wraps, one of several lines, and none,
 * and an empty one, which 2.1.358 drew as none.
 * @typedef {{ name: string, says: string | null, shows: string }} Described
 */

/** @type {{ releases: string[], welcome: string, fresh: Shown[], permission: Shown, described: Described[], rights: Shown, unknown: Shown }} */
export const screens = JSON.parse(fs.readFileSync(new URL("./screens.json", import.meta.url), "utf8"));

/**
 * The text of a screen with the pointer at an answer.
 * @param {Shown} screen
 * @param {number} [at] the place of the answer, that of the start where none is given
 * @returns {string}
 */
export const textOf = (screen, at = screen.at ?? 0) =>
  screen.shows
    .replace("{welcome}", () => screens.welcome)
    .replaceAll("{docs}", DOCS)
    .replace("{list}", () => (screen.answers ?? []).map((answer, index) => `${screen.indent ?? ""}${index === at ? "\u276f" : " "} ${answer}`).join("\n"));

/**
 * A text of a screen with what differs from session to session.
 * @param {string} text
 * @param {{ release: string, key: string, cwd: string, command: string, description: string }} of
 * @returns {string}
 */
export const filled = (text, of) => text.replace("{release}", () => of.release).replace("{key}", () => of.key.slice(-20)).replaceAll("{cwd}", () => of.cwd).replace("{command}", () => of.command).replace("{description}", () => of.description);
