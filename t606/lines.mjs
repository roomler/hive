import { randomBytes, randomUUID } from "node:crypto";
export const id = (p) => p + randomBytes(12).toString("hex");
export const uuid = randomUUID;
const MODEL = "claude-opus-5-5", VERSION = "2.1.332";
// The lines of one invented session, in the shapes of the recorded interactive session.
export class Session {
  constructor(cwd) { this.id = uuid(); this.cwd = cwd; this.last = null; this.prompt = null; }
  tail() { return { userType: "external", entrypoint: "cli", cwd: this.cwd, sessionId: this.id, version: VERSION, gitBranch: "alder" }; }
  first() { return [{ type: "mode", mode: "normal", sessionId: this.id }, { type: "permission-mode", permissionMode: "default", sessionId: this.id }]; }
  next(o) { const u = uuid(); const r = { parentUuid: this.last, isSidechain: false, ...o, uuid: u, ...this.tail() }; this.last = u; return r; }
  said(at, text) { this.prompt = uuid(); return this.next({ promptId: this.prompt, turnPromptId: this.prompt, type: "user", message: { role: "user", content: text }, timestamp: at, permissionMode: "default", origin: { kind: "human" } }); }
  answer(at, content, stop) {
    const n = 50000 + Math.floor(Math.random() * 9000);
    return this.next({ message: { model: MODEL, id: id("msg_"), type: "message", role: "assistant", content: [content], stop_reason: stop, stop_sequence: null, usage: { input_tokens: 2, cache_creation_input_tokens: 456, cache_read_input_tokens: n, output_tokens: 239, output_tokens_details: { thinking_tokens: 30 }, server_tool_use: { web_search_requests: 0, web_fetch_requests: 0 }, service_tier: "standard", cache_creation: { ephemeral_1h_input_tokens: 456, ephemeral_5m_input_tokens: 0 }, speed: "standard" } }, requestId: id("req_"), requestedModel: MODEL, type: "assistant", timestamp: at, effort: "medium", session_id: this.id });
  }
  call(at, file) { this.use = id("toolu_"); this.input = { file_path: file }; const l = this.answer(at, { type: "tool_use", id: this.use, name: "Read", input: this.input }, "tool_use"); return l; }
  result(at, text) { return this.next({ promptId: this.prompt, type: "user", message: { role: "user", content: [{ tool_use_id: this.use, type: "tool_result", content: text }] }, timestamp: at, toolUseResult: { type: "text", file: { filePath: this.input.file_path, content: text, numLines: 1, startLine: 1, totalLines: 1 } }, permissionDecision: { decision: "accept", source: "config", reasonType: "mode" }, session_id: this.id }); }
  end(at) { return this.answer(at, { type: "text", text: "alder birch cedar dune ember" }, "end_turn"); }
  took(at, ms) { return this.next({ type: "system", subtype: "turn_duration", durationMs: ms, messageCount: 9, timestamp: at, isMeta: false }); }
}
export const folder = (cwd) => cwd.replace(/[^A-Za-z0-9]/g, "-");
export const text = (lines) => lines.map((l) => JSON.stringify(l) + "\n").join("");
