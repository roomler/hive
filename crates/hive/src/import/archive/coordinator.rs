//! The state of a coordinator: one folder for each coordinated piece of work, with `state.json`,
//! the log `events.log`, the handoffs of the coordinator, and a folder `workers/<worker>` with the
//! brief, the progress, the notes, the handoffs and the mailbox of each worker.
//!
//! Of `state.json` the sessions alone are read: that of the coordinator, and those of the
//! generations of each worker, which follow one another. Members come and go between its versions,
//! so each is looked for by itself, and one that is not there or has another form is unknown. The
//! views that the tool writes again at each tick, `status.json` and the board, say nothing that the
//! other files do not, and are passed over.
//!
//! A handoff of a worker names its generation in the name of its file, and is of the session of
//! that one. Another document of a worker is of its session where it had one generation. Where it had
//! more, or where the state does not name it, its session is unknown.

use std::collections::BTreeMap;
use std::io;
use std::path::{Path, PathBuf};

use hive_rules::sanitizer::Finder;
use serde_json::Value;

use super::super::handle::{Handle, Hint, Kind};
use super::{Archive, How, Lineage, Reading, SessionName, Ties, What, Why, Written};

/// The views that the tool derives from its state.
const DERIVED: [&str; 3] = ["status.json", "board.md", "board.txt"];

/// The sessions that a `state.json` names.
#[derive(Default)]
struct Sessions {
    /// The session of the coordinator.
    hub: Option<SessionName>,
    /// The sessions of the generations of each worker, by the number of the generation.
    workers: BTreeMap<String, BTreeMap<u64, Option<SessionName>>>,
}

impl Sessions {
    fn of(state: &Value) -> Self {
        let session = |of: &Value| {
            of.get("sessionId")
                .and_then(Value::as_str)
                .and_then(SessionName::of)
        };
        let workers = list(state, "workers").filter_map(|worker| {
            let id = worker.get("id")?.as_str()?.to_owned();
            let generations = list(worker, "generations")
                .filter_map(|one| Some((one.get("n")?.as_u64()?, session(one))))
                .collect();
            Some((id, generations))
        });
        Self {
            hub: state.get("hub").and_then(session),
            workers: workers.collect(),
        }
    }

    /// The session of generation `n` of a worker.
    fn generation(&self, worker: &str, n: u64) -> Option<SessionName> {
        *self.workers.get(worker)?.get(&n)?
    }

    /// The session of a document of a worker that names no generation.
    fn worker(&self, worker: &str) -> Option<SessionName> {
        match self.workers.get(worker) {
            Some(generations) if generations.len() == 1 => {
                generations.values().next().copied().flatten()
            }
            _ => None,
        }
    }

    /// Each generation whose session follows that of the generation right before it.
    fn lineage(&self) -> impl Iterator<Item = Lineage> {
        self.workers.values().flat_map(|generations| {
            generations.iter().filter_map(|(n, session)| {
                let from = (*generations.get(&n.checked_sub(1)?)?)?;
                let session = (*session)?;
                (session != from).then_some(Lineage {
                    session,
                    from,
                    how: How::Generation,
                })
            })
        })
    }
}

/// The items of a member that is a list; none where it is not there or is none.
fn list<'a>(of: &'a Value, key: &str) -> impl Iterator<Item = &'a Value> + use<'a> {
    of.get(key).and_then(Value::as_array).into_iter().flatten()
}

/// Reads the state of every coordinator in the folder `root`. None of `homes` is one ([`super::homes`]).
pub fn read(root: &Path, homes: &[PathBuf], finder: &dyn Finder) -> io::Result<Archive> {
    let mut reading = Reading::new(homes, finder);
    let root = reading.root(root)?;
    for (hub, hint) in reading.names(&root, &[]) {
        if let Some(folder) = reading.opens(&root, &[&hub], hint, Kind::Folder) {
            of_hub(&mut reading, &folder, &hub);
        }
    }
    Ok(reading.done())
}

/// The file of the state in the folder of a coordinator.
const STATE: &str = "state.json";

fn of_hub(reading: &mut Reading<'_>, folder: &Handle, hub: &str) {
    let names = reading.names(folder, &[hub]);
    let state = names.iter().find(|(name, _)| name == STATE);
    let sessions = state.map_or_else(Sessions::default, |(_, hint)| {
        sessions(reading, folder, &[hub, STATE], *hint)
    });
    reading.archive.lineage.extend(sessions.lineage());
    for (name, hint) in names.iter().filter(|(name, _)| name != STATE) {
        let place = [hub, name];
        let what = match name.as_str() {
            "workers" => {
                if let Some(workers) = reading.opens(folder, &place, *hint, Kind::Folder) {
                    of_workers(reading, &workers, &place, &sessions);
                }
                continue;
            }
            "hub-handoff.md" | "hub-handoff.archive.md" => What::Handoff,
            "events.log" => What::Log,
            name if DERIVED.contains(&name) => continue,
            _ => {
                reading.leaves(&place);
                continue;
            }
        };
        if let Some(file) = reading.opens(folder, &place, *hint, Kind::File) {
            reading.document(&file, &place, what, Written::Unknown, |_| {
                Ties::to(sessions.hub)
            });
        }
    }
}

/// The sessions that the state at `place` names; none where it does not read, which is then said.
fn sessions(reading: &mut Reading<'_>, folder: &Handle, place: &[&str; 2], hint: Hint) -> Sessions {
    let Some(file) = reading.opens(folder, place, hint, Kind::File) else {
        return Sessions::default();
    };
    let state = reading.text(&file).and_then(|text| {
        serde_json::from_str::<Value>(text.as_str())
            .ok()
            .filter(Value::is_object)
            .ok_or(Why::Form)
    });
    match state {
        Ok(state) => {
            reading.archive.entries += 1;
            Sessions::of(&state)
        }
        Err(why) => {
            reading.keep_out(place, why);
            Sessions::default()
        }
    }
}

fn of_workers(reading: &mut Reading<'_>, folder: &Handle, at: &[&str; 2], sessions: &Sessions) {
    let [hub, workers] = *at;
    for (worker, hint) in reading.names(folder, at) {
        let place = [hub, workers, &worker];
        if !is_a_worker(&worker) {
            reading.leaves(&place);
        } else if let Some(entry) = reading.opens(folder, &place, hint, Kind::Folder) {
            of_worker(reading, &entry, &place, sessions);
        }
    }
}

/// Whether a name is that of a worker, `W-<n>`.
fn is_a_worker(name: &str) -> bool {
    name.strip_prefix("W-").is_some_and(|number| {
        !number.is_empty() && number.bytes().all(|byte| byte.is_ascii_digit())
    })
}

fn of_worker(reading: &mut Reading<'_>, folder: &Handle, at: &[&str; 3], sessions: &Sessions) {
    let [hub, workers, worker] = *at;
    let own = sessions.worker(worker);
    for (name, hint) in reading.names(folder, at) {
        let place = [hub, workers, worker, &name];
        let (what, session) = match name.as_str() {
            "mailbox" => {
                if let Some(mailbox) = reading.opens(folder, &place, hint, Kind::Folder) {
                    of_mailbox(reading, &mailbox, &place, own);
                }
                continue;
            }
            "brief.md" => (What::Brief, own),
            "progress.md" => (What::Progress, own),
            "NOTES.md" => (What::Notes, own),
            name if DERIVED.contains(&name) => continue,
            name if generation(name).is_some() => (
                What::Handoff,
                generation(name).and_then(|n| sessions.generation(worker, n)),
            ),
            _ => {
                reading.leaves(&place);
                continue;
            }
        };
        if let Some(file) = reading.opens(folder, &place, hint, Kind::File) {
            reading.document(&file, &place, what, Written::Unknown, |_| Ties::to(session));
        }
    }
}

fn of_mailbox(
    reading: &mut Reading<'_>,
    folder: &Handle,
    at: &[&str; 4],
    session: Option<SessionName>,
) {
    let [hub, workers, worker, mailbox] = *at;
    for (message, hint) in reading.names(folder, at) {
        let place = [hub, workers, worker, mailbox, &message];
        if message.starts_with('.') || !message.ends_with(".md") {
            reading.leaves(&place);
        } else if let Some(file) = reading.opens(folder, &place, hint, Kind::File) {
            reading.document(&file, &place, What::Message, Written::Unknown, |_| {
                Ties::to(session)
            });
        }
    }
}

/// The generation that the name of a handoff of a worker states, `handoff-g<n>.md`.
fn generation(name: &str) -> Option<u64> {
    let digits = name.strip_prefix("handoff-g")?.strip_suffix(".md")?;
    digits
        .bytes()
        .all(|byte| byte.is_ascii_digit())
        .then(|| digits.parse().ok())
        .flatten()
}
