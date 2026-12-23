// sum.mjs <probe log>: what came again, what was rebuilt, how long the lock was held.
import fs from "node:fs"; const L = fs.readFileSync(process.argv[2], "utf8").split("\n"); const came = {}, takes = {}, reb = {}; let first = null, longest = {}, sums = {}; const spans = []; let open = null;
for (const l of L) {
  let m; if ((m = /^AT ([\d.]+) AGAIN CAME takes no (\S+) from (\S+) id (\S+)/.exec(l))) { const k = `${m[2]} from ${m[3]}`; came[k] = (came[k] ?? 0) + 1; continue; }
  if ((m = /AGAIN (.+?) takes no (\S+)/.exec(l))) { const k = `${m[2]}: ${m[1]}`; takes[k] = (takes[k] ?? 0) + 1; continue; }
  if ((m = /^AT ([\d.]+) REBUILD (\S+) (.+) (\d+) ms/.exec(l))) { const k = `${m[2]} ${m[3]}`; const r = (reb[k] ??= { n: 0, ms: 0, most: 0 }); r.n++; r.ms += +m[4]; r.most = Math.max(r.most, +m[4]); continue; }
  if (l.startsWith("STAT ")) { const s = JSON.parse(l.slice(5)); for (const [k, v] of Object.entries(s)) if (k.startsWith("hub:") || k === "hub.wait") { longest[k] = Math.max(longest[k] ?? 0, v[2]); sums[k] = (sums[k] ?? 0) + v[1]; } }
}
console.log("CAME AGAIN", JSON.stringify(came)); console.log("NOT TAKEN IN PLACE", JSON.stringify(takes)); for (const [k, r] of Object.entries(reb)) console.log(`REBUILD ${k}: ${r.n} times, ${(r.ms / 1000).toFixed(1)} s in all, longest ${(r.most / 1000).toFixed(1)} s`);
for (const k of Object.keys(longest).sort((a, b) => longest[b] - longest[a]).slice(0, 8)) console.log(`LOCK ${k}: longest ${(longest[k] / 1e6).toFixed(2)} s, ${(sums[k] / 1e6).toFixed(1)} s in all`);
const held = L.filter((l) => l.startsWith("HELD")); console.log(`HELD lines ${held.length}`); let at = null; for (const h of held.filter((h) => /hub/.test(h)).slice(-3)) console.log(h.slice(0, 300));
