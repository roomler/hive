// What of a comparison, a shape or a measurement may leave the person's node, and the gate that
// holds a text before it does.
//
// The repository and its tickets are public, and the transcripts never leave the node. So a table
// that is posted holds numbers, the words of its template, the models that the price table names,
// the versions of Hive and of the harness, and ordinals. An agent is `agent 1` for the root and
// `agent 2` on in the order of its money, with the word `coordinator` or `worker`; no name, role or
// id of it. A model that the table does not name is `an unlisted model` with an ordinal.
//
// The gate holds the text once more before it is written to the folder that leaves: it fails on
// every name, id and path that the run read (the segments of the paths of its files and of its
// working folders, its branches, the ids of its sessions, workers, requests, agents, runs and
// nodes, the names of its agents and its run, the user's name and the computer's name), on a text
// shaped as an id of 36 characters, and on a text shaped as a path. A failing gate writes nothing.

/** @typedef {import("./compare.mjs").Comparison} Comparison */
/** @typedef {import("./shape.mjs").Shape} Shape */

/**
 * @typedef {object} Finding
 * @property {number} line from 1
 * @property {"name" | "id" | "path"} what
 */

/** The words of a name shorter than this are not searched for, but the user's and the computer's. */
export const SHORTEST = 5;

/**
 * Every name, id and path segment that a run read, to search a text for.
 * @param {{ paths: string[], folders: string[], branches: string[], ids: string[], names: string[], user: string, computer: string }} read
 * @returns {Set<string>}
 */
export function namesOf(read) {
  void read;
  throw new Error("to do: namesOf");
}

/**
 * What of the names, ids and paths a text holds. Nothing where it may leave.
 * @param {string} text
 * @param {Set<string>} names
 * @param {Set<string>} models the spellings that the price table names, which may stand
 * @returns {Finding[]}
 */
export function hold(text, names, models) {
  void text;
  void names;
  void models;
  throw new Error("to do: hold");
}

/**
 * The table of a comparison and the shape of its run, in Markdown, to post on the ticket.
 * @param {Comparison} comparison
 * @param {Shape} shape
 * @param {{ hive: string, harness: string[], asOf: string }} versions
 * @param {Set<string>} models
 * @returns {string}
 */
export function table(comparison, shape, versions, models) {
  void comparison;
  void shape;
  void versions;
  void models;
  throw new Error("to do: table");
}
