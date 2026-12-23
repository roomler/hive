// count.mjs <hive.db>: the events by kind and source.
import { DatabaseSync } from "node:sqlite"; const db = new DatabaseSync(process.argv[2], { readOnly: true });
if (process.argv[3] === 'tables') { for (const r of db.prepare("select name, sql from sqlite_master where type='table'").all()) console.log(r.name, (r.sql ?? "").replace(/\s+/g, " ").slice(0, 220)); }
if (process.argv[3] === 'short') { console.log(db.prepare('select max(change) c from events').get().c); process.exit(0); }
const all = db.prepare("select kind, source, count(*) n, sum(first < change) again from events group by kind, source order by n desc").all();
console.log(`EVENTS ${all.reduce((a, r) => a + Number(r.n), 0)}, came again ${all.reduce((a, r) => a + Number(r.again), 0)}`);
for (const r of all.slice(0, 40)) console.log(`${String(r.n).padStart(9)} again ${r.again} ${r.kind} source ${r.source}`);
console.log("differences", JSON.stringify(db.prepare("select count(*) n, sum(count) c from differences").get()));
