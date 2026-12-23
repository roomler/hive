// play.mjs <hive> <home> <profile> <log> k=v...: live sessions beside the importer, as the harness plays them.
// minutes, sessions, think (ms between turns), tool (ms a tool runs), calls (a turn), turns (a session), shim (ms more before
// a hook starts), late (each n-th PostToolUse comes `lateby` ms later), down (minute at which the daemon stops), downfor (s).
import fs from "node:fs"; import path from "node:path"; import { spawn } from "node:child_process"; import http from "node:http"; import os from "node:os"; import { Session, folder, text } from "./lines.mjs";
const agent = new http.Agent({ keepAlive: true, maxSockets: 6 });
const get = (route, ms = 60e3) => new Promise((ok, no) => { const a = api(); const r = http.get({ host: "127.0.0.1", port: a.port, path: route, agent, headers: { authorization: `Bearer ${a.token}` } }, (m) => { let b = ""; m.on("data", (d) => (b += d)); m.on("end", () => ok({ status: m.statusCode, body: b })); m.on("error", no); }); r.setTimeout(ms, () => r.destroy(new Error("no answer"))); r.on("error", no); });
const [hive, home, profile, log] = process.argv.slice(2, 6);
const o = { minutes: 5, sessions: 4, think: 20000, tool: 4000, calls: 12, turns: 6, shim: 0, late: 0, lateby: 20000, down: 0, downfor: 90, pages: 5000, model: 3000, import: 1, cost: 1 };
for (const w of process.argv.slice(6)) { const [k, v] = w.split("="); if (!(k in o)) throw new Error(k); o[k] = Number(v); }
const settings = JSON.parse(fs.readFileSync(path.join(profile, "settings.json"), "utf8"));
const env = { ...process.env, HIVE_HOME: home, CLAUDE_PID: String(process.pid) }; delete env.HIVE_PROBE_LOG;
const began = Date.now(), over = () => Date.now() - began > o.minutes * 60e3; const sleep = (ms) => new Promise((r) => setTimeout(r, ms)); const jit = (ms) => ms * (0.5 + Math.random());
const waits = { stop: [], end: [], async: [], line: [], cli: [], page: {} }; let calls = 0, turnsDone = 0, lates = 0, ended = 0, failed = {}; const minute = {};
const at = () => ((Date.now() - began) / 1000).toFixed(1); const say = (s) => console.log(`AT ${at()} ${s}`);
let daemon = null;
const up = () => { daemon = spawn(hive, ["daemon", "--home", home], { env: { ...process.env, HIVE_HOME: home, HIVE_PROBE_LOG: log }, stdio: ["ignore", fs.openSync(log + ".daemon", "a"), fs.openSync(log + ".daemon", "a")], windowsHide: true }); const d = daemon; d.on("exit", (c, s) => { d.gone = true; say(`the daemon ended ${c} ${s}`); }); };
const run = (cmd, args, input, ms, shell) => new Promise((r) => { const t = Date.now(); const c = spawn(cmd, args, { env, stdio: ["pipe", "pipe", "ignore"], shell, windowsHide: true }); let out = ""; let cut = false; const k = setTimeout(() => { cut = true; c.kill(); }, ms); c.stdout.on("data", (b) => { if (out.length < 400) out += b; }); c.stdin.on("error", () => {}); c.on("error", () => {}); c.on("close", (code) => { clearTimeout(k); r({ ms: Date.now() - t, code, cut, out }); }); c.stdin.end(input); });
async function hook(point, s, more, extra = 0) {
  for (const g of settings.hooks[point] ?? []) for (const h of g.hooks) {
    const input = JSON.stringify({ session_id: s.id, transcript_path: s.file, cwd: s.cwd, ...(s.prompt ? { prompt_id: s.prompt, permission_mode: "default" } : {}), hook_event_name: point, ...more });
    const go = async () => { if (o.shim + extra) await sleep(o.shim + extra); return run(h.command, h.args ?? [], input, (h.timeout ?? 1.5) * 1000, !h.args); };
    if (h.async) go().then((r) => waits.async.push(r.ms)); else { const r = await go(); (point === "Stop" ? waits.stop : waits.end).push([Math.floor((Date.now() - began) / 60e3), r.ms, r.cut]); if (r.ms > 900) say(`WAITED ${point} ${r.ms} ms${r.cut ? " cut" : ""}`); }
  }
}
const line = (s, usd) => run(settings.statusLine.command, [], JSON.stringify({ session_id: s.id, transcript_path: s.file, cwd: s.cwd, effort: { level: "medium" }, model: { id: "claude-opus-5-5", display_name: "alder" }, workspace: { current_dir: s.cwd, project_dir: s.cwd, added_dirs: [] }, version: "2.1.332", output_style: { name: "alder" }, cost: { total_cost_usd: usd, total_duration_ms: 7300, total_api_duration_ms: 0, total_lines_added: 0, total_lines_removed: 0 }, context_window: { total_input_tokens: 9, total_output_tokens: 9, context_window_size: 1000000, current_usage: null, used_percentage: 5, remaining_percentage: 95 }, exceeds_200k_tokens: false }), 5000, true).then((r) => waits.line.push(r.ms));
async function live(n) {
  await sleep(n * 3000);
  while (!over()) {
    const s = new Session(`/home/dev/alder/project-${n}`); const dir = path.join(profile, "projects", folder(s.cwd)); fs.mkdirSync(dir, { recursive: true }); s.file = path.join(dir, `${s.id}.jsonl`);
    s.requests = 0; s.watcher = null; const put = (...l) => { fs.appendFileSync(s.file, text(l)); s.requests += l.filter((x) => x.type === 'assistant').length; if (l.at(-1).message?.content?.[0]?.type === 'tool_use' && s.watcher) { const go = s.watcher; s.watcher = null; go({ t0: Date.now(), want: s.requests, word: s.input.file_path }); } }; lives[n] = s; const now = () => new Date().toISOString(); let usd = 0;
    await hook("SessionStart", s, { source: "startup" }); await sleep(2000); let head = s.first();
    for (let t = 0; t < o.turns && !over(); t++) {
      put(...head, s.said(now(), "alder birch cedar dune")); head = []; const from = Date.now(); hook("UserPromptSubmit", s, { prompt: "alder birch cedar dune" });
      const about = () => ({ effort: { level: "medium" }, model: "claude-opus-5-5", tool_name: "Read", tool_input: s.input, tool_use_id: s.use });
      for (let c = 0; c < o.calls && !over(); c++) {
        await sleep(jit(o.model)); put(s.call(now(), `${s.cwd}/oak-${s.id.slice(0, 8)}-${t}-${c}.md`)); calls++; hook("PreToolUse", s, about()); await sleep(jit(o.tool));
        const body = "fern grove heath"; put(s.result(now(), body)); const late = o.late && calls % o.late === 0; if (late) lates++;
        hook("PostToolUse", s, { ...about(), tool_response: { type: "text", file: { filePath: s.input.file_path, content: body, numLines: 1, startLine: 1, totalLines: 1 } }, duration_ms: 40 }, late ? o.lateby : 0); line(s, (usd += 0.02));
      }
      await sleep(jit(o.model)); put(s.end(now())); await hook("Stop", s, { effort: { level: "medium" }, model: "claude-opus-5-5", stop_hook_active: false, last_assistant_message: "alder birch", background_tasks: [], session_crons: [] }); put(s.took(now(), Date.now() - from)); turnsDone++; await sleep(jit(o.think));
    }
    await hook("SessionEnd", s, { reason: "other" }); ended++;
  }
}
const api = () => JSON.parse(fs.readFileSync(path.join(home, "api.json"), "utf8"));
async function pages() {
  const run1 = async () => { try { const b = JSON.parse((await get("/v1/runs")).body); return (b.items ?? b.entries ?? [])[0]?.id; } catch { return null; } };
  const first = await run1();
  const routes = ["/v1/sessions", "/v1/runs", "/v1/inbox", "/v1/cost", "/v1/agents", "/v1/accounts", ...(first ? [`/v1/runs/${first}/tree`] : [])];
  while (!over()) {
    await Promise.all(routes.map(async (route) => { const t = Date.now(); let ok; try { ok = (await get(route)).status; } catch (e) { ok = e.code ?? e.message; } const ms = Date.now() - t; const k = route.replace(/[0-9a-f-]{36}/, "{run}"); if (ok === 200) (waits.page[k] ??= []).push(ms); else failed[`${k} ${ok}`] = (failed[`${k} ${ok}`] ?? 0) + 1; if (ms > 5000) { const m = Math.floor((t - began) / 60e3); (minute[m] ??= []).push(`${k} ${ms}`); } }));
    await sleep(o.pages);
  }
}
const lives = [], seen = { talk: [], first: [], cost: [] };
async function watch() { while (!over()) { const s = lives[Math.floor(Math.random() * lives.length)]; if (!s || s.watcher || s.watched === s.requests) { await sleep(500); continue; } const first = s.requests === 0;
  const w = await Promise.race([new Promise((r) => (s.watcher = r)), sleep(60e3)]); if (!w) { s.watcher = null; continue; } let talk = null, cost = null, hive = null;
  while (Date.now() - w.t0 < 90e3 && !(talk && cost)) { try { const l = JSON.parse((await get("/v1/sessions")).body).items.find((i) => i.session.harness_id === s.id); hive = l?.session.id ?? hive; if (!cost && l?.requests >= w.want) cost = Date.now() - w.t0; if (hive && !talk && (await get("/v1/transcripts/" + hive)).body.includes(w.word)) talk = Date.now() - w.t0; } catch {} await sleep(400); }
  (first ? seen.first : seen.talk).push(talk ?? 90e3); seen.cost.push(cost ?? 90e3); await sleep(8e3); } }
async function cli() { while (!over()) { const r = await run(hive, ["sessions"], "", 60e3); waits.cli.push(r.ms); if (r.ms > 5000) (minute[Math.floor((Date.now() - r.ms - began) / 60e3)] ??= []).push(`hive sessions ${r.ms}`); await sleep(10e3); } }
const load = []; const machine = async () => { let last = null; while (!over()) { try { const s = fs.readFileSync(`/proc/${daemon.pid}/stat`, "utf8").split(") ")[1].split(" "); const cpu = (Number(s[11]) + Number(s[12])) / 100; const rss = Number(/VmRSS:\s+(\d+)/.exec(fs.readFileSync(`/proc/${daemon.pid}/status`, "utf8"))[1]) / 1024; const t = Date.now(); if (last && last.pid === daemon.pid) load.push([(cpu - last.cpu) / ((t - last.t) / 1000), rss]); last = { pid: daemon.pid, cpu, t }; } catch {} await sleep(10e3); } };
const busy = []; const whole = async () => { const sum = () => os.cpus().reduce((a, c) => { const n = Object.values(c.times).reduce((x, y) => x + y, 0); return [a[0] + n, a[1] + c.times.idle]; }, [0, 0]); let last = sum(); while (!over()) { await sleep(10e3); const now = sum(); busy.push(100 * (1 - (now[1] - last[1]) / (now[0] - last[0]))); last = now; } };
async function downs() { if (!o.down) return; await sleep(o.down * 60e3); say("the daemon is stopped"); const r = await run(hive, ["daemon", "stop"], "", 120e3); say(`stop took ${r.ms} ms`); while (!daemon.gone) await sleep(200); await sleep(o.downfor * 1000); up(); say("the daemon starts again"); }
const q = (a, p) => { if (!a.length) return "-"; const s = [...a].sort((x, y) => x - y); return s[Math.min(s.length - 1, Math.floor(p * s.length))]; }; const said = (a) => `n ${a.length} median ${q(a, 0.5)} p99 ${q(a, 0.99)} longest ${q(a, 1)} ms`;
up(); let ready = false; for (let i = 0; i < 3600 && !ready; i++) { await sleep(500); try { ready = (await get("/v1/sessions")).status === 200; } catch {} } say(`ready ${ready}`);
fs.mkdirSync(path.join(profile, "projects"), { recursive: true }); if (o.import) { const r = await run(hive, ["import", "transcripts", path.join(profile, "projects"), "--no-wait"], "", 60e3); say(`import listed ${r.code} ${r.out.slice(0, 200)}`); }
const tick = setInterval(() => say(`calls ${calls} turns ${turnsDone} stop ${said(waits.stop.map((x) => x[1]))}`), 120e3);
await Promise.all([...Array(o.sessions).keys()].map(live).concat([pages(), cli(), watch(), machine(), whole(), downs()])); clearInterval(tick);
say(`PLAYED ${JSON.stringify(o)}`); say(`calls ${calls}, turns ${turnsDone}, sessions ended ${ended}, late on purpose ${lates}`);
say(`Stop ${said(waits.stop.map((x) => x[1]))}, cut ${waits.stop.filter((x) => x[2]).length}`); say(`SessionEnd ${said(waits.end.map((x) => x[1]))}, cut ${waits.end.filter((x) => x[2]).length}`); say(`async shims ${said(waits.async)}`); say(`status line ${said(waits.line)}`); say(`hive sessions ${said(waits.cli)}`); say(`a line seen in the conversation ${said(seen.talk)}; the first call of a session ${said(seen.first)}`); say(`the request of a line in the figures ${said(seen.cost)}`);
for (const [k, v] of Object.entries(waits.page)) say(`page ${k} ${said(v)}`); say(`pages failed ${JSON.stringify(failed)}`); say(`minutes with a page over 5 s: ${Object.keys(minute).length} ${JSON.stringify(minute).slice(0, 1500)}`);
say(`the machine: busy median ${q(busy, 0.5).toFixed?.(0)} % longest ${q(busy, 1).toFixed?.(0)} % of ${os.cpus().length} cores, load ${os.loadavg().map((x) => x.toFixed(1)).join(' ')}`); say(`async shims over 30 ms ${waits.async.filter((x) => x > 30).length} of ${waits.async.length}`); say(`cpu cores median ${q(load.map((x) => x[0]), 0.5)?.toFixed?.(2)} max ${q(load.map((x) => x[0]), 1)?.toFixed?.(2)}, resident median ${q(load.map((x) => x[1]), 0.5)?.toFixed?.(0)} max ${q(load.map((x) => x[1]), 1)?.toFixed?.(0)} MiB`);
await sleep(15e3); await run(hive, ["daemon", "stop"], "", 120e3); for (let i = 0; i < 300 && !daemon.gone; i++) await sleep(200); if (!daemon.gone) { say("the daemon did not stop, killed"); daemon.kill("SIGKILL"); } process.exit(0);
