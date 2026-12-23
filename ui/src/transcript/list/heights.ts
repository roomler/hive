// The heights of the rows of a list that is drawn in part: where a row starts, and which row stands at a
// place, each by a few steps however many rows there are.
//
// A row is as high as an estimate until it was drawn once and measured. The sums stand in a tree of
// partial sums (a Fenwick tree): a row more at the end, a new height and a question each take as many
// steps as the number of rows has binary digits. Rows more at the start make the tree anew, which
// happens once for a page of older lines, and so does a row between two others, which is rare.

/** How high a row is taken to be until it was measured, in pixels. */
export const ESTIMATE = 80;

export class Heights {
  /** The height of each row. */
  readonly #rows: number[];
  /** The partial sums: the entry `i`, from 1, sums the rows after `i` less its lowest bit, up to `i`. */
  readonly #sums: number[];
  /** The number of the first row. */
  #first = 0;

  /** `rows` and `sums` are the arrays that it keeps: a test gives arrays that count their use. */
  constructor(rows: number[] = [], sums: number[] = [0]) {
    this.#rows = rows;
    this.#sums = sums;
  }

  get first(): number {
    return this.#first;
  }

  /** The number after that of the last row. */
  get end(): number {
    return this.#first + this.#rows.length;
  }

  /** Begins anew, with `count` rows from the number `first`. */
  begin(first: number, count: number): void {
    this.#first = first;
    this.#rows.length = 0;
    this.#sums.length = 1;
    this.append(count);
  }

  /** Adds `count` rows at the end. */
  append(count: number): void {
    for (let n = 0; n < count; n += 1) this.#add(ESTIMATE);
  }

  /** Adds `count` rows at the start. */
  prepend(count: number): void {
    if (count === 0) return;
    const rows = [...this.#rows];
    this.begin(this.#first - count, count);
    for (const height of rows) this.#add(height);
  }

  /** Drops the rows before the number `first`. */
  drop(first: number): void {
    const rows = this.#rows.slice(first - this.#first);
    this.begin(first, 0);
    for (const height of rows) this.#add(height);
  }

  /** Adds a row that gets the number `row`, between two others. Those after it get the next numbers. */
  insert(row: number): void {
    const rows = [...this.#rows];
    rows.splice(row - this.#first, 0, ESTIMATE);
    this.begin(this.#first, 0);
    for (const height of rows) this.#add(height);
  }

  /** Sets the height of a row. */
  set(row: number, height: number): void {
    const at = row - this.#first;
    const more = height - this.#rows[at]!;
    if (more === 0) return;
    this.#rows[at] = height;
    for (let i = at + 1; i < this.#sums.length; i += i & -i) this.#sums[i]! += more;
  }

  height(row: number): number {
    return this.#rows[row - this.#first]!;
  }

  /** Where a row starts, from the start of the first one: for `end`, how high they are together. */
  top(row: number): number {
    let sum = 0;
    for (let i = row - this.#first; i > 0; i -= i & -i) sum += this.#sums[i]!;
    return sum;
  }

  /** The row that stands at `y` from the start of the first one: the first for a place before them, and
   * the last for one after them. */
  rowAt(y: number): number {
    let at = 0;
    let left = y;
    let step = 1;
    while (step * 2 < this.#sums.length) step *= 2;
    for (; step >= 1; step /= 2) {
      const next = at + step;
      if (next < this.#sums.length && this.#sums[next]! <= left) {
        at = next;
        left -= this.#sums[next]!;
      }
    }
    return this.#first + Math.max(0, Math.min(at, this.#rows.length - 1));
  }

  #add(height: number): void {
    this.#rows.push(height);
    const i = this.#rows.length;
    let sum = height;
    // The entry sums the entries below it that its span covers.
    for (let below = i - 1, to = i - (i & -i); below > to; below -= below & -below) sum += this.#sums[below]!;
    this.#sums.push(sum);
  }
}
