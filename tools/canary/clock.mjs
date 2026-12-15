// The real clock of the canary: the time, and a wait on a timer. The steps take it from `main.mjs`,
// and the program of the recorder (`record.mjs`), which the harness starts at each hook, at the
// status line and at the helper of the headers, takes it here on the one line that starts it, and
// gives it to the recorder as a value. No other module reads the real clock or waits on a timer but
// on the bound of its one call of `gh` (`main.test.mjs`).

/**
 * The real clock.
 * @type {import("./session.mjs").Clock}
 */
export const CLOCK = { now: () => Date.now(), after: (ms) => new Promise((done) => setTimeout(done, ms)) };
