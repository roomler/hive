// The session of a conversation, as the questions of the page name one: its agent, the run with the path of its
// project, and the end of its id. The conversation knows no name of a node, so the question asks for it.

import type { Known } from "../../../../transcript/now/follow.ts";
import type { Row } from "../steer.ts";

export function rowOf(known: Known): Row {
  const { tree, session, agent } = known;
  return { id: session.session.id, ...(agent === null ? {} : { name: agent.agent.name }), run: `${tree.run.project_path}/${tree.run.run.name}`, node: null };
}
