// draw.mjs <projects> <sessions> <turns> <calls a turn> <days>: transcripts of invented past sessions.
import fs from "node:fs"; import path from "node:path"; import { Session, folder, text } from "./lines.mjs";
const [root, sessions, turns, calls, days] = [process.argv[2], ...process.argv.slice(3).map(Number)];
const now = Date.now(); let bytes = 0;
for (let s = 0; s < sessions; s++) {
  const cwd = `/home/dev/alder/project-${s % 12}`; const one = new Session(cwd);
  let at = now - days * 86400e3 + (s / sessions) * (days - 1.2) * 86400e3; const t = (ms) => new Date(at += ms).toISOString();
  const lines = one.first();
  for (let n = 0; n < turns; n++) {
    lines.push(one.said(t(20000), "alder birch cedar dune ember fern"));
    for (let c = 0; c < calls; c++) { lines.push(one.call(t(3000), `${cwd}/oak-${c}.md`)); lines.push(one.result(t(700), "fern grove heath inlet juniper")); }
    lines.push(one.end(t(2500))); lines.push(one.took(t(20), calls * 3700));
  }
  const dir = path.join(root, folder(cwd)); fs.mkdirSync(dir, { recursive: true }); const body = text(lines); bytes += body.length;
  fs.writeFileSync(path.join(dir, `${one.id}.jsonl`), body);
}
console.log(`drew ${sessions} sessions, ${(bytes / 1e6).toFixed(0)} MB`);
