// The shape of the run: how long it ran and how many workers it had, from both sides, so that "a
// real twelve-hour run with thirty-odd workers" is a count and not a guess.

/** @typedef {import("./recount.mjs").Recount} Recount */
/** @typedef {import("./hive.mjs").Side} Side */

/** The hours that a run of the acceptance lasts at least. */
export const HOURS = 12;

/** The worker sessions that a run of the acceptance has at least. */
export const WORKERS = 30;

/**
 * @typedef {object} Shape
 * @property {number} hours from the first request to the last, in the transcripts, to a tenth
 * @property {number} hiveHours from the run's start to its end or to the answer, in Hive, to a tenth
 * @property {number} workerFiles the workers' files of the transcripts
 * @property {number} workerSessions the sessions of Hive's tree that have a parent agent
 * @property {number} agents Hive's agents of the run
 * @property {boolean} ended
 * @property {boolean} twelveHours both sides make at least `HOURS`
 * @property {boolean} thirtyOdd both sides make at least `WORKERS`
 */

/**
 * The shape of a run.
 * @param {Recount} recount
 * @param {Side} side
 * @returns {Shape}
 */
export function shapeOf(recount, side) {
  void recount;
  void side;
  throw new Error("to do: shapeOf");
}
