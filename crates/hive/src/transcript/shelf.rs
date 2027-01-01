//! The transcripts as the importer of the daemon has bound them: the one authority on which file
//! is a session's (`crate::import::find`).
//!
//! No path comes from a request, a hook or an event. A worker is found by its id in Hive: the
//! importer names the harness's ids of the workers of a session that have a transcript, and the id
//! of Hive derives from each.

use std::path::{Path, PathBuf};

use hive_api::contract::transcripts::UnreadWhy;
use hive_claude::transcript::file::Of;
use hive_core::id::AgentId;

use super::file::{Bytes, Glance, Key, Look, Shelf};
use crate::import::find::{self, Finding, Place, Reading, Unopened};
use crate::import::folders::Looks;

/// The transcripts that the importer of Claude Code of one home has bound.
pub struct Imported {
    home: PathBuf,
}

impl Imported {
    /// The transcripts of `home`.
    pub fn new(home: &Path) -> Self {
        Self {
            home: home.to_owned(),
        }
    }
}

impl Imported {
    /// The place of the transcript of `key`, as the last tick of the importer left it, or before its
    /// first one as its memory in the home names it, or why it has none.
    pub(super) fn place(&self, key: &Key) -> Result<Place, UnreadWhy> {
        // The key of a worker is that of its session with its own after a dot, so an id with a dot is
        // no session's: the report of a hook may name any.
        if key.harness_id.as_str().contains('.') {
            return Err(UnreadWhy::NoneListed);
        }
        let places =
            find::of(&self.home, hive_claude::adapter::HARNESS).ok_or(UnreadWhy::NotLooked)?;
        let session = key.harness_id.clone();
        let of = match key.worker {
            None => Of::Session { session },
            Some(worker) => {
                let named = places
                    .workers(session.as_str())
                    .into_iter()
                    .find(|named| AgentId::worker(key.session, named) == worker);
                match named {
                    Some(worker) => Of::Worker { session, worker },
                    // The session's own file says why the worker has none: one that was not looked
                    // for, that another account may write, or that is gone. Else no file bears the
                    // name of the worker, as none bears the name of no worker, and a folder that was
                    // not read may hold one.
                    None => {
                        found(places.find(session.as_str()))?;
                        let unnamed = format!("{}.", session.as_str());
                        let why = found(places.find(&unnamed)).err();
                        return Err(why.unwrap_or(UnreadWhy::NoneListed));
                    }
                }
            }
        };
        found(places.find(&of.key()))
    }
}

/// The place of a finding, or why there is none.
fn found(finding: Finding) -> Result<Place, UnreadWhy> {
    match finding {
        Finding::At(place) => Ok(place),
        // A folder that was not read may hold it, so nobody says that no file bears its name.
        Finding::NotLooked | Finding::NotSure => Err(UnreadWhy::NotLooked),
        Finding::NoneListed => Err(UnreadWhy::NoneListed),
        Finding::Gone => Err(UnreadWhy::Gone),
        Finding::Refused => Err(UnreadWhy::Refused),
    }
}

impl Shelf for Imported {
    fn open<'a>(&self, key: &Key, looks: &'a Looks) -> Result<Look<'a>, UnreadWhy> {
        let place = self.place(key)?;
        let reading = place.open(looks).map_err(why)?;
        Ok(Look {
            from: place.from(),
            file: Box::new(Imports(reading)),
        })
    }

    fn glance(&self, key: &Key) -> Option<Glance> {
        let place = self.place(key).ok()?;
        let of = place.glance()?;
        Some(Glance {
            from: place.from(),
            length: of.length,
            modified: of.modified,
        })
    }
}

/// One open transcript, judged by the importer's rule before and after each read.
struct Imports<'a>(Reading<'a>);

impl Bytes for Imports<'_> {
    fn length(&self) -> Result<u64, UnreadWhy> {
        self.0.length().map_err(why)
    }

    fn read_at(&self, at: u64, most: usize) -> Result<Vec<u8>, UnreadWhy> {
        self.0.read_at(at, most).map_err(why)
    }
}

/// Why a file did not open, as it is said. A place where another file stands now is one that the
/// importer has not taken in yet: its next tick does.
pub(super) fn why(unopened: Unopened) -> UnreadWhy {
    match unopened {
        Unopened::Gone => UnreadWhy::Gone,
        Unopened::Another => UnreadWhy::NotLooked,
        Unopened::Refused => UnreadWhy::Refused,
        // Neither says anything of the file, and the next look tries again.
        Unopened::Locked | Unopened::Wanting => UnreadWhy::Locked,
        Unopened::Failed(_) => UnreadWhy::Other,
    }
}

#[cfg(test)]
mod tests {
    use hive_core::id::ExternalId;

    use super::*;

    #[test]
    fn a_session_whose_id_has_the_form_of_the_key_of_a_worker_has_no_transcript() {
        let shelf = Imported::new(Path::new("a-home-of-no-importer"));
        let looks = Looks::default();
        let why = |id: &str| {
            let key = Key {
                session: "01a24a96-b340-7008-8001-000000000000"
                    .parse()
                    .expect("the id of a session"),
                harness_id: ExternalId::from_reported(id).expect("an id of a harness"),
                worker: None,
            };
            shelf.open(&key, &looks).err()
        };
        assert_eq!(why("a-session"), Some(UnreadWhy::NotLooked));
        assert_eq!(why("a-session.a-worker"), Some(UnreadWhy::NoneListed));
    }

    #[test]
    fn what_the_importer_is_not_sure_of_is_never_said_to_be_listed_nowhere() {
        for (finding, want) in [
            (Finding::NotLooked, UnreadWhy::NotLooked),
            (Finding::NotSure, UnreadWhy::NotLooked),
            (Finding::NoneListed, UnreadWhy::NoneListed),
            (Finding::Gone, UnreadWhy::Gone),
            (Finding::Refused, UnreadWhy::Refused),
        ] {
            let named = format!("{finding:?}");
            assert_eq!(found(finding).err(), Some(want), "{named}");
        }
    }

    #[test]
    fn why_a_file_does_not_open_is_said_as_it_is() {
        for (unopened, want) in [
            (Unopened::Gone, UnreadWhy::Gone),
            // The next tick of the importer takes the other file in, or says that this one is gone.
            (Unopened::Another, UnreadWhy::NotLooked),
            (Unopened::Refused, UnreadWhy::Refused),
            (Unopened::Locked, UnreadWhy::Locked),
            (Unopened::Wanting, UnreadWhy::Locked),
            (
                Unopened::Failed(std::io::ErrorKind::Other),
                UnreadWhy::Other,
            ),
        ] {
            assert_eq!(why(unopened), want, "{unopened:?}");
        }
    }
}
