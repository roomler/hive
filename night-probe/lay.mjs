import fs from 'node:fs';
const here=process.argv[2];
const at=(f)=>`crates/${f}`;
function edit(f, list){ let s=fs.readFileSync(at(f),'utf8').replaceAll('\r\n','\n');
  for(const [a,b,want] of list){ const n=s.split(a).length-1; if(want==='any'){ if(!n){console.log('skipped in '+f+': '+a.slice(0,70)); continue;} } else if(n!==(want??1)) throw new Error(`${f}: ${n} times: ${a.slice(0,90)}`); s=s.split(a).join(b);} fs.writeFileSync(at(f),s); }
fs.copyFileSync(here+'/probe.rs', at('hive-store/src/probe.rs'));
edit('hive-store/src/lib.rs',[['pub mod ingest;','pub mod ingest;\npub mod probe;']]);
edit('hive-store/src/log/writer.rs',[
 ['                match queue.recv() {','                let _idle = crate::probe::doing("w.idle", "");\n                match queue.recv() {'],
 ['    let mut failed = store.begin_group(durability).err();','    crate::probe::QUEUED.fetch_sub(jobs.len() as i64, std::sync::atomic::Ordering::Relaxed);\n    crate::probe::value("jobs", jobs.len() as u64);\n    let group = crate::probe::doing("w.group", "");\n    let mut failed = { let _b = crate::probe::doing("w.begin", ""); store.begin_group(durability).err() };'],
 ['        None => store.commit_group(),','        None => { let _c = crate::probe::doing("w.commit", if durability == Durability::Synced { "synced" } else { "written" }); store.commit_group() }'],
 ['    reached!(Answered);\n','    reached!(Answered);\n    drop(group);\n    let _after = crate::probe::doing("w.after", "");\n'],
 ['            Ok(()) => Ok(()),\n            Err(TrySendError::Full(_))','            Ok(()) => { crate::probe::value("queue", crate::probe::QUEUED.fetch_add(1, std::sync::atomic::Ordering::Relaxed).max(0) as u64 + 1); Ok(()) }\n            Err(TrySendError::Full(_))'],
]);
edit('hive-store/src/sqlite/mod.rs',[
 ['            (self.checkpoints).after_group(&self.connection, || syncer.behind(true));','            crate::probe::pages("p", &self.connection);\n            (self.checkpoints).after_group(&self.connection, || syncer.behind(true));'],
]);
edit('hive-store/src/sqlite/checkpoint.rs',[
 ['        self.last = journal.frames;\n','        self.last = journal.frames;\n        crate::probe::value("frames", u64::from(journal.frames));\n        crate::probe::value("behind", u64::from(journal.frames.saturating_sub(journal.copied)));\n'],
 ['            let _ = Journal::copied_by(connection);\n        } else','            let _k = crate::probe::doing("w.copy", "");\n            let _ = Journal::copied_by(connection);\n        } else','any'],
 ['            let _ = Journal::copied_by(open);\n        }\n        let mut state','            let _p = crate::probe::doing("c.pass", "");\n            let _ = Journal::copied_by(open);\n        }\n        let mut state','any'],
 ['        let _copied = Journal::copied_by(connection);','        let _k = crate::probe::doing("w.copy", "");\n        let _copied = Journal::copied_by(connection);','any'],
 ['            self.hold_off();\n','            { let _h = crate::probe::doing("w.capwait", ""); self.hold_off(); }\n','any'],
 ['                Err(TryLockError::WouldBlock) => return,\n            };\n            self.copy','                Err(TryLockError::WouldBlock) => { crate::probe::value("w.nocopy", 1); return }\n            };\n            self.copy','any'],
 ['    let after = Journal::copied_by(connection).ok().flatten();\n    #[cfg(test)]','    let after = { let _p = crate::probe::doing("c.pass", ""); Journal::copied_by(connection).ok().flatten() };\n    #[cfg(test)]','any'],
 ['        let awaited = self.wake().and_then(|next| self.await_pass(next, bound));','        let awaited = { let _h = crate::probe::doing("w.capwait", if bound.is_some() { "bounded" } else { "unbounded" }); self.wake().and_then(|next| self.await_pass(next, bound)) };','any'],
 ['    let apart = flushes.lock().unwrap_or_else(PoisonError::into_inner);','    let apart = { let _l = crate::probe::doing("c.lock", ""); flushes.lock().unwrap_or_else(PoisonError::into_inner) };','any'],
 ['    let synced = file::sync(connection);','    let synced = { let _y = crate::probe::doing("c.filesync", ""); file::sync(connection) };','any'],
]);
edit('hive-store/src/blobs/mod.rs',[
 ['                true => file.sync_all().map(|()| true),','                true => { let _s = crate::probe::doing("b.sync", ""); file.sync_all().map(|()| true) },'],
 ['        let bytes = body.body();\n        let digest','        let _b = crate::probe::doing("b.put", "");\n        let bytes = body.body();\n        let digest'],
]);
edit('hive-store/src/sqlite/syncer.rs',[
 ['    let held = flushes.lock().unwrap_or_else(PoisonError::into_inner);\n    #[cfg(test)]\n    {\n        let in_lock','    let held = { let _l = crate::probe::doing("s.lock", ""); flushes.lock().unwrap_or_else(PoisonError::into_inner) };\n    #[cfg(test)]\n    {\n        let in_lock','any'],
 ['    let synced = file.sync_data();','    let synced = { let _y = crate::probe::doing("s.sync", ""); file.sync_data() };','any'],
 ['    file.sync_data()?;','    { let _y = crate::probe::doing("s.sync", ""); file.sync_data()?; }','any'],
]);
edit('hive/src/daemon/hub.rs',[
 ['    fn hand_off(\n','    #[track_caller]\n    fn hand_off(\n'],
 ['    fn hand_off_settled(\n','    #[track_caller]\n    fn hand_off_settled(\n'],
 ['    fn hand_off_counted(\n','    #[track_caller]\n    fn hand_off_counted(\n'],
 ['                            let took = job(writer, view)?;\n','                            let _j = hive_store::probe::doing("job", &label);\n                            let took = job(writer, view)?;\n'],
 ['                // A `done` that the keeper drops without a call settles the job as not kept.\n                let settling','                let label = format!("{}:{}", hive_store::probe::short(core::panic::Location::caller().file()), core::panic::Location::caller().line());\n                // A `done` that the keeper drops without a call settles the job as not kept.\n                let settling'],
]);
edit('hive/src/daemon/listen.rs',[
 ['            fold_gives_way(flight, (is_long, &|| ending.ended()), most).await;','            { let _g = hive_store::probe::doing("f.gate", ""); fold_gives_way(flight, (is_long, &|| ending.ended()), most).await; }','any'],
 ['        call(&mut hub.lock().unwrap_or_else(PoisonError::into_inner))\n    })\n    .await\n    .ok()\n}','        let mut held = { let _l = hive_store::probe::doing("hub.wait", ""); hub.lock().unwrap_or_else(PoisonError::into_inner) };\n        let _h = hive_store::probe::doing("hub", &hive_store::probe::short(core::any::type_name_of_val(&call)));\n        call(&mut held)\n    })\n    .await\n    .ok()\n}'],
]);
