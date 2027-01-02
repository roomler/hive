//! Who begins a start: the keeper that the daemon handed it to, or the next start of the daemon, which says that it never
//! began.
//!
//! A keeper needs no daemon once it has its spec. So where a daemon goes right behind the start of one, the next daemon
//! may look at the folder of the session before that keeper wrote anything there. By the folder alone such a start never
//! began: the log would say so, the session would be let go, and another process could start on it. Then the keeper comes
//! and starts its harness all the same.
//!
//! So each start has a name, the event that records it, and one side alone can take it:
//!
//! - **The keeper takes it before it writes anything of the session** ([`takes`]), and says before that which process it
//!   is. Where the start is taken already it ends, and leaves no stream, no reach and no harness.
//! - **The next start of the daemon takes it before it looks at the folder** ([`calls_off`]). Where no keeper was first, none
//!   comes any more, and what the folder says then is so for good. Where the system refuses it that, one may come still: the
//!   session is held like one whose keeper is on its way, and the start is tried again until it is called off.
//! - **The keeper gives the name back once its reach stands** ([`Way::over`]), by which it is found from then on. Until
//!   then it is on its way ([`is_on_its_way`]): it counts as one that runs and does not answer yet, so the session is
//!   held, and nothing else starts on it.
//!
//! The system decides who is first. A name is taken by making a file that is not there, which it lets one alone do, and
//! the file is empty, so it is whole as it is made. The file that names the keeper is written beside its place and moved
//! there, so it is whole or not there, also where the computer went off as it was written.
//!
//! A keeper on its way holds nothing up for good. Where the system says that the process that it named is gone, by its id,
//! its start and on Linux its boot, it is on its way no more. One that hangs is waited for as long as the daemon waits that
//! starts one ([`COMES_MOST`]), and then it is ended as that daemon would end it ([`ends`]): it has started no harness yet.
//!
//! # What is left in the folder
//!
//! Each start has one keeper, so a name is over once that one is:
//!
//! - **A keeper takes its files away itself**, as its reach stands, and where its start was called off.
//! - **Of a keeper that died on its way** the part takes them away as the last of its session goes, and as the next daemon
//!   looks ([`clears`]).
//! - **The name of a start whose keeper died before it came stays.** It is an empty file in the folder of a session, which
//!   stays as well. Nothing says of such a keeper that it comes no more, and by its name alone it begins nothing.
//!
//! # A keeper that takes no name
//!
//! Before this rule the folder alone said what became of a start, and so it is still where no name was taken: for what an
//! earlier build left, and for the keeper of a daemon of an earlier build that runs on while this program took the place
//! of its own. That one hands no name ([`super::keeper::hands`]), and has no file here that could be taken from it.
//! So the way without a name has to stay for as long as Hive can be updated straight from a build without this rule.

use std::fs::{self, OpenOptions};
use std::io;
use std::path::{Path, PathBuf};

use hive_core::event::EventId;

use super::keeper::{REACH, Record, boot, start_of};
use super::part::{Found, absent, end_keeper, looked_at};
use crate::daemon::home::{make_own_folder, write_own_file};

/// The folder in that of a session in which its starts are taken.
const STARTS: &str = "starts";

/// The ending of the file whose making takes a start.
const TAKEN: &str = "taken";

/// The ending of the file that says which process the keeper of a start is.
const KEEPER: &str = "keeper";

/// How long, in milliseconds by the daemon's clock, a keeper may be on its way until the next start of the daemon ends it:
/// as long as the daemon that starts one waits for it ([`super::spawn::ANSWER_WAIT`]).
pub(super) const COMES_MOST: u64 = 60_000;

/// The file of the start `start` in `place`, with this ending.
fn file(place: &Path, start: EventId, ending: &str) -> PathBuf {
    let name = uuid::Uuid::from_bytes(*start.as_bytes());
    place.join(format!("{name}.{ending}"))
}

/// Takes the start `start` in `place`. False where it is taken already.
fn take(place: &Path, start: EventId) -> io::Result<bool> {
    let made = OpenOptions::new()
        .write(true)
        .create_new(true)
        .open(file(place, start, TAKEN));
    match made {
        Ok(_) => Ok(true),
        Err(error) if error.kind() == io::ErrorKind::AlreadyExists => Ok(false),
        Err(error) => Err(error),
    }
}

/// A start that the keeper of this process took, until its reach stands.
#[must_use]
pub(super) struct Way {
    place: PathBuf,
    start: EventId,
}

/// Takes the start `start` of the session in `folder` for the keeper that is this process.
///
/// # Errors
///
/// Where the daemon called it off, and where the system does not say that it did not. Nothing of the session may begin then.
pub(super) fn takes(folder: &Path, start: EventId) -> io::Result<Way> {
    let place = folder.join(STARTS);
    make_own_folder(&place)?;
    let id = std::process::id();
    let own = Record {
        harness: id,
        start: start_of(id),
        keeper_start: start_of(id),
        boot: boot(),
    };
    let own = serde_json::to_vec(&own).map_err(io::Error::other)?;
    let name = file(Path::new(""), start, KEEPER);
    // First, so that a start that a keeper took names it.
    write_own_file(&place, &name.to_string_lossy(), &own)?;
    let why = match take(&place, start) {
        Ok(true) => return Ok(Way { place, start }),
        Ok(false) => io::Error::other("the daemon called this start off"),
        Err(error) => error,
    };
    // No other keeper comes for it.
    goes(&place, start);
    Err(why)
}

/// Takes away what stands in `place` of the start `start`, whose keeper is over. What names the keeper goes last, so that the
/// name is found by it where this is cut.
fn goes(place: &Path, start: EventId) {
    for ending in [TAKEN, KEEPER] {
        let _ = fs::remove_file(file(place, start, ending));
    }
}

impl Way {
    /// Gives the name back: the reach of the keeper stands.
    pub(super) fn over(self) {
        goes(&self.place, self.start);
    }
}

/// Sees to it that no keeper begins the start `start` of the session in `folder` from now on. One that was first is on its way
/// ([`is_on_its_way`]), or has its reach there, or went.
///
/// # Errors
///
/// Where the system does not let it be taken, and a keeper may come still.
pub(super) fn calls_off(folder: &Path, start: EventId) -> io::Result<()> {
    let place = folder.join(STARTS);
    make_own_folder(&place)?;
    take(&place, start)?;
    clears(folder);
    Ok(())
}

/// The start `start` of the session in `folder` is over, since its keeper ended.
pub(super) fn ended(folder: &Path, start: EventId) {
    goes(&folder.join(STARTS), start);
}

/// The path that the system does not give, and why.
pub(super) type Ungiven = (PathBuf, io::Error);

/// Each keeper that named itself in the folder of the session `folder`, with its file. One that does not read as a keeper
/// is none, since each is written whole.
///
/// # Errors
///
/// The path that the system does not give, and why.
fn named(folder: &Path) -> Result<Vec<(PathBuf, Option<Record>)>, Ungiven> {
    let place = folder.join(STARTS);
    let refused = |path: &Path| {
        let path = path.to_owned();
        move |error| (path, error)
    };
    let listed = match fs::read_dir(&place) {
        Err(error) if error.kind() == io::ErrorKind::NotFound => return Ok(Vec::new()),
        listed => listed.map_err(refused(&place))?,
    };
    let mut keepers = Vec::new();
    for entry in listed {
        let path = entry.map_err(refused(&place))?.path();
        if path.extension().is_none_or(|ending| ending != KEEPER) {
            continue;
        }
        match fs::read(&path) {
            Ok(bytes) => keepers.push((path, serde_json::from_slice(&bytes).ok())),
            // Its keeper gave the name back.
            Err(error) if error.kind() == io::ErrorKind::NotFound => {}
            Err(error) => return Err(refused(&path)(error)),
        }
    }
    Ok(keepers)
}

/// Whether the process of `keeper` may run.
fn may_run(keeper: Option<&Record>) -> bool {
    keeper.is_some_and(|keeper| looked_at(keeper) != Found::Gone)
}

/// Whether a keeper took a start of the session in `folder`, may run, and has no reach there yet.
///
/// # Errors
///
/// The path that the system does not give, and why: nobody can say it then.
pub(super) fn comes(folder: &Path) -> Result<bool, Ungiven> {
    let keepers = named(folder)?;
    let comes = keepers.iter().any(|(_, keeper)| may_run(keeper.as_ref()));
    // Behind them, since a keeper gives the name back once its reach stands.
    Ok(comes && absent(&folder.join(REACH)))
}

/// [`comes`], where what nobody can say counts as a keeper that comes.
pub(super) fn is_on_its_way(folder: &Path) -> bool {
    comes(folder).unwrap_or(true)
}

/// Ends each keeper of the session in `folder` that is on its way, by the start that it named itself with, so that no other process
/// is ended. Says which it ended.
pub(super) fn ends(folder: &Path) -> Vec<u32> {
    let keepers = named(folder).unwrap_or_default();
    let keepers = keepers.into_iter().filter_map(|(_, keeper)| keeper);
    keepers
        .filter(|keeper| end_keeper(keeper.harness, keeper))
        .map(|keeper| keeper.harness)
        .collect()
}

/// Takes away what each keeper of the session in `folder` left there that died on its way.
pub(super) fn clears(folder: &Path) {
    for (path, keeper) in named(folder).unwrap_or_default() {
        if !may_run(keeper.as_ref()) {
            let _ = fs::remove_file(path.with_extension(TAKEN));
            let _ = fs::remove_file(path);
        }
    }
}

#[cfg(test)]
mod tests {
    use std::sync::Barrier;

    use hive_core::id::RANDOM_BYTES;
    use hive_core::time::Timestamp;
    use hive_testkit::runner::home::Home;

    use super::*;

    fn start(seed: u8) -> EventId {
        let at = Timestamp::from_unix_millis(1_790_000_000_000).expect("a time");
        EventId::new(at, [seed; RANDOM_BYTES])
    }

    const NONE: [String; 0] = [];

    fn files(folder: &Path) -> Vec<String> {
        let listed = fs::read_dir(folder.join(STARTS)).into_iter().flatten();
        let names = listed.flatten().map(|entry| entry.file_name());
        names
            .map(|name| name.to_string_lossy().into_owned())
            .collect()
    }

    /// Whoever takes a start first has it. A keeper that comes second leaves nothing, and one that was first is on its way
    /// until its reach stands.
    #[test]
    fn a_start_is_taken_once() {
        let home = Home::new("claim-once").expect("a folder");
        let folder = home.folder();
        assert!(!is_on_its_way(folder), "nobody took one");

        calls_off(folder, start(1)).expect("it is called off");
        let Err(why) = takes(folder, start(1)) else {
            panic!("a start that was called off is taken");
        };
        assert!(why.to_string().contains("called this start off"), "{why}");
        assert!(!is_on_its_way(folder), "its keeper went");
        assert_eq!(files(folder), NONE, "no other keeper comes for it");

        // Another start of the session is none of it.
        calls_off(folder, start(1)).expect("the next daemon does not know that it came");
        let way = takes(folder, start(2)).expect("nobody took it");
        assert!(is_on_its_way(folder));
        calls_off(folder, start(2)).expect("a keeper was first");
        assert!(is_on_its_way(folder), "it comes all the same");
        fs::write(folder.join(REACH), "{}").expect("its reach");
        assert!(!is_on_its_way(folder), "it is there");
        way.over();
        fs::remove_file(folder.join(REACH)).expect("it ended");
        assert!(!is_on_its_way(folder), "it gave the name back");
        let first = format!("{}.{TAKEN}", uuid::Uuid::from_bytes(*start(1).as_bytes()));
        assert_eq!(files(folder), [first], "nothing of it is left");
    }

    /// Of a keeper and a daemon that come at the same time one alone has the start, each time.
    #[test]
    fn of_two_at_one_time_one_has_the_start() {
        let home = Home::new("claim-race").expect("a folder");
        for round in 0..64 {
            let both = Barrier::new(2);
            let (way, is_off) = std::thread::scope(|scope| {
                let keeper = scope.spawn(|| {
                    both.wait();
                    takes(home.folder(), start(round)).ok()
                });
                both.wait();
                let place = home.folder().join(STARTS);
                make_own_folder(&place).expect("the folder");
                let is_off = take(&place, start(round)).expect("the system says it");
                (keeper.join().expect("the keeper"), is_off)
            });
            assert_ne!(way.is_some(), is_off, "round {round}");
            assert_eq!(is_on_its_way(home.folder()), way.is_some(), "{round}");
            if let Some(way) = way {
                way.over();
            }
        }
    }

    /// A keeper that went on its way holds nothing up, whoever has its id by now, and neither does what does not read.
    #[test]
    fn a_keeper_that_went_on_its_way_is_none() {
        let home = Home::new("claim-gone").expect("a folder");
        let way = takes(home.folder(), start(1)).expect("nobody took it");
        let named = file(&way.place, start(1), KEEPER);
        let own = fs::read(&named).expect("it names itself");
        let own: Record = serde_json::from_slice(&own).expect("a record");
        assert!(is_on_its_way(home.folder()), "the premise");
        let gone = [
            Record {
                harness: u32::MAX,
                ..own
            },
            Record {
                start: own.start.map(|start| start + 1),
                ..own
            },
        ];
        for gone in gone {
            let bytes = serde_json::to_vec(&gone).expect("JSON");
            fs::write(&named, bytes).expect("another keeper");
            assert!(!is_on_its_way(home.folder()), "{gone:?}");
        }
        fs::write(&named, "{").expect("damage");
        assert!(!is_on_its_way(home.folder()), "it does not read");
        clears(home.folder());
        assert_eq!(files(home.folder()), NONE, "what it left goes");
    }

    /// What a keeper that died on its way left goes at the next look, and the name of one that did not come stays: it may come.
    #[test]
    fn a_name_stays_for_as_long_as_its_keeper_may_come() {
        let home = Home::new("claim-clears").expect("a folder");
        let folder = home.folder();
        calls_off(folder, start(1)).expect("it is called off");
        let way = takes(folder, start(2)).expect("nobody took it");
        let named = file(&way.place, start(2), KEEPER);
        clears(folder);
        assert!(is_on_its_way(folder), "it runs");
        assert_eq!(files(folder).len(), 3, "{:?}", files(folder));
        let gone = Record {
            harness: u32::MAX,
            start: Some(7),
            keeper_start: Some(7),
            boot: boot(),
        };
        let gone = serde_json::to_vec(&gone).expect("JSON");
        fs::write(&named, &gone).expect("one that is gone");
        calls_off(folder, start(2)).expect("the next daemon looks");
        assert_eq!(files(folder).len(), 1, "{:?}", files(folder));
        assert!(takes(folder, start(1)).is_err(), "it comes at last");
        assert_eq!(files(folder), NONE);
    }

    /// Where the system does not give who a keeper is, one may come.
    #[test]
    fn a_keeper_that_the_system_does_not_name_may_come() {
        let home = Home::new("claim-unread").expect("a folder");
        let way = takes(home.folder(), start(1)).expect("nobody took it");
        let named = file(&way.place, start(1), KEEPER);
        fs::remove_file(&named).expect("its file");
        fs::create_dir(&named).expect("a folder in its place");
        let Err((path, _)) = comes(home.folder()) else {
            panic!("a folder reads as a file");
        };
        assert_eq!(path, named);
        assert!(is_on_its_way(home.folder()));
    }

    /// Where the system does not let a start be taken, neither side takes it for its own.
    #[test]
    fn a_start_that_the_system_does_not_give_is_nobodys() {
        let home = Home::new("claim-refused").expect("a folder");
        fs::write(home.folder().join(STARTS), "").expect("a file in the place of the folder");
        assert!(calls_off(home.folder(), start(1)).is_err());
        assert!(takes(home.folder(), start(1)).is_err());
    }
}
