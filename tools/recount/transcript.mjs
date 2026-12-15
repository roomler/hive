// One transcript of Claude Code, read for its requests and for nothing else.
//
// The recount reads the format as the harness writes it, from the recorded fixtures of the adapter
// and from the person's own files, and shares no code with the importer of `hive-claude`. Its rules:
//
// - A file is JSON lines. A line ending in CR LF reads as one ending in LF. A last line without its
//   end is a line still being written, and waits: it is counted as `partial` and not read.
// - A line of `type` `assistant` with `message.usage` and `message.model` is a line of a request. Its
//   request is its `requestId`, or `message.id` where a line has no `requestId`. One request is
//   written over several lines, one for each block of its content, and is one request.
// - The usage of a request is that of its last line. A request whose lines state different usage is
//   counted as `linesDiffer`, so that a comparison can say why it differs where it does.
// - The model `<synthetic>`, or any model in angle brackets, is a line that the harness made and no
//   model answered: set aside and counted. So is a line with `isApiErrorMessage`.
// - A line whose `requestSessionId` is there and differs from its `sessionId` is a copy of the
//   history of another session, as a fork writes it: set aside and counted, by its request.
// - Tokens: `input_tokens`, `output_tokens`, `cache_read_input_tokens`, and the cache writes of
//   `cache_creation` by lifetime, `ephemeral_5m_input_tokens` and `ephemeral_1h_input_tokens`. Where
//   `cache_creation` is missing, `cache_creation_input_tokens` are writes of five minutes. Where both
//   are there and do not agree, the split by lifetime is taken and `splitDiffers` is set.
// - Uses: each count of `server_tool_use`, by its name, such as `web_search_requests`.
// - Conditions: each field of the usage whose name the price table knows, with its text.
// - `iterations`, where a line has them, are summed by class and held against the usage. A request
//   where the two differ is counted as `iterationsDiffer`, and the usage is taken.
// - Every other `type`, and an assistant line without usage, is counted by its type and not read.
//   Nothing is dropped without a count.
// - The time of a request is the `timestamp` of its first line.
//
// Nothing of the text of a prompt, an answer or a tool is read or kept.

/** @typedef {import("./prices.mjs").Tokens} Tokens */

/**
 * @typedef {object} Request
 * @property {string} id the harness's id of the request
 * @property {string} model
 * @property {number} at milliseconds since 1970, of its first line
 * @property {Tokens} tokens
 * @property {Record<string, string>} conditions
 * @property {Record<string, number>} uses
 * @property {string} file the file it was first read in
 * @property {string} session the `sessionId` of its lines
 * @property {string | null} worker the `agentId` of its lines, in a worker's file
 * @property {number} lines
 * @property {boolean} linesDiffer
 * @property {boolean} iterationsDiffer
 * @property {boolean} splitDiffers
 */

/**
 * @typedef {object} Counts
 * @property {number} lines
 * @property {Record<string, number>} byType every `type`, read or not
 * @property {number} notJson
 * @property {number} withoutUsage assistant lines with no usage
 * @property {number} synthetic
 * @property {number} errors
 * @property {number} partial
 */

/**
 * @typedef {object} Read
 * @property {Request[]} requests in the order of their first line
 * @property {string[]} copied the requests of lines that copy another session's history
 * @property {Counts} counts
 * @property {{ session: string | null, worker: string | null, first: number | null, last: number | null }} of
 */

/**
 * The requests of one file.
 * @param {string} text the whole file as it stands
 * @param {string} file its path, kept only to name it on the node
 * @param {Set<string>} conditionNames the names that the price table knows as conditions
 * @returns {Read}
 */
export function readFile(text, file, conditionNames) {
  void text;
  void file;
  void conditionNames;
  throw new Error("to do: readFile");
}
