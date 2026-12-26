// The folder of a launch, as the person types it. The daemon takes it as the id of its workspace, which is made of
// the node and of the path byte for byte (`hive-core`, `id/derive.rs`), so the path stands as the project file names
// it. No route lists the folders of a project.

import type { NodeId, WorkspaceId } from "../../../../api/generated.ts";

/** Whether a text is a path from the root of a file system on, of Windows or of another system. */
export const isWhole = (path: string): boolean => /^([/\\]|[a-z]:[/\\])/i.test(path) && !path.includes("\0");

const digest = async (bytes: Uint8Array<ArrayBuffer>): Promise<Uint8Array> => new Uint8Array(await crypto.subtle.digest("SHA-256", bytes));
const hex = (bytes: Uint8Array): string => [...bytes].map((byte) => byte.toString(16).padStart(2, "0")).join("");

/** The id of the workspace of a folder on a node. */
export async function workspaceOf(node: NodeId, folder: string): Promise<WorkspaceId> {
  const text = new TextEncoder();
  const owner = node.replaceAll("-", "").match(/../g)!.map((pair) => Number.parseInt(pair, 16));
  const id = (await digest(new Uint8Array([...text.encode("hive-id/\u0001workspace\0"), ...owner, ...text.encode(hex(await digest(text.encode(folder))))]))).slice(0, 16);
  id[6] = (id[6]! & 0x0f) | 0x80;
  id[8] = (id[8]! & 0x3f) | 0x80;
  return hex(id).replace(/^(.{8})(.{4})(.{4})(.{4})/, "$1-$2-$3-$4-");
}
