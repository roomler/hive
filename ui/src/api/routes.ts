// The routes that the page asks, by their id: the method and the path of each, held by the type
// check to what the document says of that id. A route that the document gains needs no line here
// until a tab of the page asks it. `agents.uses`, `events.list` and `findings.list` stand here for the
// graph of B18 before it asks them, and `sessions.get`, `inbox.get` and the four commands for the actions
// of the Cockpit, B38, before it sends them, as do the two of `inbox.rules`, and `sessions.launch`,
// `sessions.prompt` and `events.get`, which says what a launch became. The two of `transcripts`
// are for the view of a conversation, and `titles.list` is for its head. `caps.list`, `budgets.set` and `runs.get`,
// which names the run of a budget, are for the budgets of the Cockpit, B38.

import type { Accepted, Operations } from "./generated.ts";

/** The id of a route of the document. */
export type OperationId = keyof Operations;

/** The method and the path of one route, as the document has them. */
export interface Route<K extends OperationId> {
  method: Operations[K]["method"];
  path: Operations[K]["path"];
}

/** The routes that the page asks. */
export const ROUTES = {
  "installation.get": { method: "GET", path: "/v1/installation" },
  "projects.list": { method: "GET", path: "/v1/projects" },
  "nodes.list": { method: "GET", path: "/v1/nodes" },
  "runs.list": { method: "GET", path: "/v1/runs" },
  "runs.get": { method: "GET", path: "/v1/runs/{run}" },
  "runs.tree": { method: "GET", path: "/v1/runs/{run}/tree" },
  "agents.uses": { method: "GET", path: "/v1/agents/{agent}/uses" },
  "events.list": { method: "GET", path: "/v1/events" },
  "events.get": { method: "GET", path: "/v1/events/{event}" },
  "findings.list": { method: "GET", path: "/v1/findings" },
  "sessions.list": { method: "GET", path: "/v1/sessions" },
  "sessions.get": { method: "GET", path: "/v1/sessions/{session}" },
  "inbox.list": { method: "GET", path: "/v1/inbox" },
  "inbox.get": { method: "GET", path: "/v1/inbox/{item}" },
  "inbox.rules.declared": { method: "GET", path: "/v1/inbox/rules/declared" },
  "accounts.list": { method: "GET", path: "/v1/accounts" },
  "cost.get": { method: "GET", path: "/v1/cost" },
  "caps.list": { method: "GET", path: "/v1/caps" },
  "events.live": { method: "GET", path: "/v1/events/live" },
  "transcripts.get": { method: "GET", path: "/v1/transcripts/{session}" },
  "transcripts.live": { method: "GET", path: "/v1/transcripts/{session}/live" },
  "titles.list": { method: "GET", path: "/v1/titles" },
  "open.redeem": { method: "POST", path: "/v1/open" },
  "sessions.launch": { method: "POST", path: "/v1/sessions" },
  "sessions.prompt": { method: "POST", path: "/v1/sessions/{session}/prompt" },
  "sessions.continue": { method: "POST", path: "/v1/sessions/{session}/continue" },
  "sessions.stop": { method: "POST", path: "/v1/sessions/{session}/stop" },
  "sessions.interrupt": { method: "POST", path: "/v1/sessions/{session}/interrupt" },
  "inbox.answer": { method: "POST", path: "/v1/inbox/{item}/answer" },
  "inbox.defer": { method: "POST", path: "/v1/inbox/{item}/defer" },
  "budgets.set": { method: "POST", path: "/v1/budgets" },
  "inbox.rules.confirm": { method: "POST", path: "/v1/inbox/rules/confirm" },
} as const satisfies { [K in OperationId]?: Route<K> };

/** The id of a route that the page asks. */
export type Asked = keyof typeof ROUTES;

/** The id of a route that the page asks with `GET` and that answers one JSON body. */
export type Read = {
  [K in Asked]: Operations[K]["method"] extends "GET" ? (Operations[K]["stream"] extends false ? K : never) : never;
}[Asked];

/** The id of a route that the page asks with `GET` and that answers a stream. */
export type Streamed = {
  [K in Asked]: Operations[K]["stream"] extends true ? K : never;
}[Asked];

/** The id of a route that is a command of the person: a `POST` that answers `202` with `Accepted`. */
export type Command = {
  [K in Asked]: Operations[K]["method"] extends "POST" ? (Operations[K]["answer"] extends Accepted ? K : never) : never;
}[Asked];
