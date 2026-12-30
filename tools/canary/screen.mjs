// The screen of the pseudo-terminal as a person sees it: what the harness wrote, laid out in rows and
// columns (block B24, step 1).
//
// The harness draws a screen over the one before it, and writes only the cells that differ: where a
// letter of the new screen is the one that stood there, it moves the cursor past it. So the text that
// it writes for a question lacks letters of the question, others each time, and a question is known by
// its words only on the screen that a terminal makes of it. This module makes that screen, of the
// sequences that a terminal understands: the moves of the cursor, the clears, the inserts and deletes
// of cells and of lines, the region that scrolls and the second screen. Colours, titles and modes
// change no letter, and are passed over.
//
// It holds one screen in memory and keeps nothing of what left it. It writes nothing anywhere.

/** The most of a sequence that did not end which is kept for the text that ends it, in characters. */
const TAIL_MOST = 8_192;

/**
 * The start of a string: of the operating system (OSC), of the device (DCS), SOS, PM and APC. What stands
 * in it up to its end is no text of the screen. BEL ends it, or the ESC of the next sequence, which is
 * the short one `ESC \` where the string ends as it should, and that one does nothing.
 */
const STRING = /^\x1b[\]PX^_]/;

/** One sequence of a terminal, from its first character: of control (CSI), or a short one. That it starts no string is asked before. */
const SEQUENCE = /^\x1b(?:\[([0-?]*)([ -/]*)([@-~])|[ -/]+[0-~]|([0-Z\\^-~]))/;

/** The start of a sequence whose end has not come yet. */
const OPEN = /^\x1b(?:\[[0-?]*[ -/]*|[ -/]*)$/;

/** Marks that take no cell of their own. */
const NO_CELL = /^[\p{Mn}\p{Me}\u200b-\u200d\ufe00-\ufe0f]$/u;

/** Characters that take two cells. */
const TWO_CELLS = /^[\u1100-\u115f\u2e80-\u303e\u3041-\ua4cf\uac00-\ud7a3\uf900-\ufaff\ufe30-\ufe6f\uff00-\uff60\uffe0-\uffe6\u{1f300}-\u{1f64f}\u{1f900}-\u{1f9ff}\u{20000}-\u{3fffd}]$/u;

/**
 * The screen of a terminal.
 * @typedef {{ write: (text: string) => void, text: () => string }} Screen
 */

/**
 * An empty screen of a size. `write` takes what a program wrote, in parts cut anywhere, and `text`
 * gives the rows as they stand, each without the spaces at its end, with `\n` between them.
 * @param {{ columns: number, rows: number }} size
 * @returns {Screen}
 */
export function screenOfSize({ columns, rows }) {
  const blank = () => /** @type {string[]} */ (new Array(columns).fill(" "));
  let cells = Array.from({ length: rows }, blank);
  /**
   * The first screen while the second is shown, and the place of the cursor when it was left.
   * @type {{ cells: string[][], row: number, column: number } | null}
   */
  let first = null;
  let [row, column, top, bottom] = [0, 0, 0, rows - 1];
  let saved = { row: 0, column: 0 };
  // A letter in the last column leaves the cursor there, and the next one starts a row.
  let full = false;
  let tail = "";
  // Whether what comes next stands in a string that has not ended.
  let inString = false;

  const clamp = (/** @type {number} */ value, /** @type {number} */ most) => Math.max(0, Math.min(most, value));
  const to = (/** @type {number} */ r, /** @type {number} */ c) => {
    [row, column, full] = [clamp(r, rows - 1), clamp(c, columns - 1), false];
  };
  /** Moves the rows from `from` to the end of the region up, or down where `count` is below 0. */
  const scroll = (/** @type {number} */ from, /** @type {number} */ count) => {
    for (let n = Math.min(Math.abs(count), rows); n > 0; n--) {
      if (count > 0) {
        cells.splice(from, 1);
        cells.splice(bottom, 0, blank());
      } else {
        cells.splice(bottom, 1);
        cells.splice(from, 0, blank());
      }
    }
  };
  const down = () => {
    if (row === bottom) scroll(top, 1);
    else row = Math.min(rows - 1, row + 1);
    full = false;
  };
  const up = () => {
    if (row === top) scroll(top, -1);
    else row = Math.max(0, row - 1);
    full = false;
  };
  /** Clears a letter of two cells whose second cell is `c`: one that is cut in two shows neither half. */
  const cut = (/** @type {number} */ r, /** @type {number} */ c) => {
    if (cells[r][c] === "") cells[r].fill(" ", c - 1, c + 1);
  };
  const clear = (/** @type {number} */ r, /** @type {number} */ from, /** @type {number} */ until) => {
    cut(r, from);
    cut(r, until);
    cells[r].fill(" ", from, until);
  };
  const put = (/** @type {string} */ letter) => {
    if (NO_CELL.test(letter)) return;
    const wide = TWO_CELLS.test(letter) && columns > 1;
    if (full || (wide && column === columns - 1)) {
      column = 0;
      down();
    }
    const next = column + (wide ? 2 : 1);
    clear(row, column, next);
    cells[row][column] = letter;
    if (wide) cells[row][column + 1] = "";
    full = next >= columns;
    column = Math.min(next, columns - 1);
  };

  /**
   * The second screen, which starts empty and leaves the first as it was. The mode 1049 gives the first
   * screen its cursor back as well.
   */
  const second = (/** @type {string} */ mode, /** @type {boolean} */ on) => {
    if (on && first === null) [first, cells] = [{ cells, row, column }, Array.from({ length: rows }, blank)];
    if (!on && first !== null) {
      cells = first.cells;
      if (mode === "1049") to(first.row, first.column);
      first = null;
    }
    [top, bottom] = [0, rows - 1];
  };

  /** What a sequence of control does. */
  const control = (/** @type {string} */ words, /** @type {string} */ end) => {
    if (/^[<=>?]/.test(words)) {
      // One sequence may set several modes. Those of the second screen alone change what is shown.
      if (words[0] === "?" && (end === "h" || end === "l")) for (const mode of words.slice(1).split(";")) if (["47", "1047", "1049"].includes(mode)) second(mode, end === "h");
      return;
    }
    const numbers = words.split(";").map((word) => Number.parseInt(word, 10));
    const n = Math.max(1, numbers[0] || 1);
    switch (end) {
      case "A": return to(row - n, column);
      case "B": case "e": return to(row + n, column);
      case "C": case "a": return to(row, column + n);
      case "D": return to(row, column - n);
      case "E": return to(row + n, 0);
      case "F": return to(row - n, 0);
      case "G": case "`": return to(row, n - 1);
      case "d": return to(n - 1, column);
      case "H": case "f": return to(n - 1, Math.max(1, numbers[1] || 1) - 1);
      case "J": {
        const what = numbers[0] || 0;
        if (what === 0) clear(row, column, columns);
        if (what === 1) clear(row, 0, column + 1);
        cells.forEach((_, r) => (what >= 2 || (what === 0 ? r > row : r < row)) && clear(r, 0, columns));
        return;
      }
      case "K": {
        const what = numbers[0] || 0;
        return void clear(row, what === 0 ? column : 0, what === 1 ? column + 1 : columns);
      }
      case "X": return void clear(row, column, Math.min(columns, column + n));
      case "P": {
        cut(row, column);
        cut(row, column + n);
        cells[row].splice(column, Math.min(n, columns - column));
        while (cells[row].length < columns) cells[row].push(" ");
        return;
      }
      case "@": {
        cut(row, column);
        cut(row, columns - n);
        cells[row].splice(column, 0, ...blank().slice(0, Math.min(n, columns - column)));
        cells[row].length = columns;
        return;
      }
      case "L": return row >= top && row <= bottom ? scroll(row, -n) : undefined;
      case "M": return row >= top && row <= bottom ? scroll(row, n) : undefined;
      case "S": return scroll(top, n);
      case "T": return scroll(top, -n);
      case "r": {
        const [from, until] = [(numbers[0] || 1) - 1, (numbers[1] || rows) - 1];
        if (from < until && until < rows) [top, bottom] = [from, until];
        return to(0, 0);
      }
      case "s": saved = { row, column }; return;
      case "u": return to(saved.row, saved.column);
    }
  };

  /** What a short sequence does. */
  const short = (/** @type {string} */ end) => {
    if (end === "7") saved = { row, column };
    if (end === "8") to(saved.row, saved.column);
    if (end === "D") down();
    if (end === "M") up();
    if (end === "E") {
      column = 0;
      down();
    }
    if (end === "c") {
      [cells, first, top, bottom] = [Array.from({ length: rows }, blank), null, 0, rows - 1];
      to(0, 0);
    }
  };

  return {
    write(text) {
      let rest = tail + text;
      tail = "";
      while (rest !== "") {
        if (inString) {
          const at = rest.search(/[\x07\x1b]/);
          if (at < 0) return;
          inString = false;
          rest = rest.slice(rest[at] === "\x07" ? at + 1 : at);
          continue;
        }
        if (rest[0] === "\x1b") {
          if (STRING.test(rest)) {
            inString = true;
            rest = rest.slice(2);
            continue;
          }
          const found = SEQUENCE.exec(rest);
          if (found) {
            if (found[3] !== undefined) {
              if (found[2] === "") control(found[1], found[3]);
            } else if (found[4] !== undefined) short(found[4]);
            rest = rest.slice(found[0].length);
            continue;
          }
          if (OPEN.test(rest) && rest.length < TAIL_MOST) {
            tail = rest;
            return;
          }
          rest = rest.slice(1);
          continue;
        }
        const letter = String.fromCodePoint(/** @type {number} */ (rest.codePointAt(0)));
        rest = rest.slice(letter.length);
        if (letter === "\r") [column, full] = [0, false];
        else if (letter === "\n") down();
        else if (letter === "\b") to(row, column - 1);
        else if (letter === "\t") to(row, (Math.floor(column / 8) + 1) * 8);
        else if (letter >= " " && letter !== "\x7f") put(letter);
      }
    },
    text: () => cells.map((line) => line.join("").trimEnd()).join("\n"),
  };
}
