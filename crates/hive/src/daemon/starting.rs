//! What a daemon says of itself between the lock of its home and its `api.json`: that it starts,
//! and how far its start is, in the file [`STARTING_FILE`] of the home, for the command lines that
//! wait for it.
//!
//! # Why a file
//!
//! A start reads the whole log into the projections before a client can find the daemon
//! (`listen.rs`, The start), and on a home of many events that takes minutes. A command that waits
//! for the daemon cannot tell such a start from a daemon that hangs, or from one that never came
//! that far: the daemon opens its store before it answers anyone, and to ask for the
//! lock of the home would take it from a daemon that starts in that instant (`lock.rs`). So the
//! daemon writes that it starts, and a command waits for as long as that word stands
//! (`command.rs`).
//!
//! # The word
//!
//! The daemon writes the word once it holds the lock of its home, again at each step, and while it
//! reads its events each time that another hundredth of them is read, so a start writes it about a
//! hundred times at most. It removes the word once it is ready to serve, and where its start fails.
//! A start that takes longer than a moment writes its `api.json` while the word still stands, since
//! it answers its clients that it starts (`listen/front.rs`). So a command that waits for the daemon
//! reads the word first.
//!
//! A daemon that was killed in its start leaves its word behind. So the word names the process, by
//! its id and by the time at which the system made it (`sources.rs`, A process), and a reader takes
//! it only while that very process runs: the word of a daemon that is gone says nothing, also where
//! the system gave its id to another program.
//!
//! # A store of an older schema
//!
//! The opening moves such a store to the schema of this build, and copies its file before. That takes
//! minutes for a large store on a slow disk, and nothing of the opening says how far it is. So the
//! daemon says before it that it moves the store ([`moves`]), and that word stands until it reads its
//! events. A command waits for a word that stands still as for one that moves.
//!
//! # A damaged store
//!
//! The opening makes a new file of a store that SQLite calls damaged (`hive_store::sqlite::anew`), which takes as long. It
//! says so as it begins, and that word stands until the events are read.
//!
//! The word is a help to a person who waits, and no start fails for it: one that cannot be written
//! or removed is passed over. It is not synced to the disk, as nobody reads it after a crash of the
//! system.

use std::cell::Cell;
use std::fmt;
use std::fs;
use std::io::{self, Read as _, Write as _};
use std::num::NonZeroUsize;
use std::path::{Path, PathBuf};
use std::sync::{Arc, Mutex, PoisonError};

use hive_core::id::{ProjectId, RunId, SessionId};
use hive_core::name::RunName;
use hive_store::contract::{
    Counts, Difference, Earlier, Page, Position, ReadError, Reader, Scope, StoreError, StoreId,
    Stored,
};
use hive_store::sqlite::{FILE, schema};
use serde_json::{Value, json};
use uuid::Uuid;

use super::home::{create_own, read_own};
use super::sources::{Process, Seen, process, seen};
use crate::doctor::checks::store::{HEADER, header};

/// The name of the file in the home that says that its daemon starts, there while it does.
pub const STARTING_FILE: &str = "starting.json";

/// The most bytes of [`STARTING_FILE`] that a reader reads.
const STARTING_MOST: usize = 4 * 1024;

/// How far a start is.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Step {
    /// It opens the store of the home, which a check after a crash holds longer.
    Opens,
    /// It opens a store of an older schema, and moves it to the schema of this build.
    Migrates,
    /// It found the file of its store damaged, and makes a new one of what still reads.
    Renews,
    /// It reads the events of the store into its projections.
    Reads {
        /// The events that it has read.
        read: u64,
        /// The events that the store held as the reading began.
        of: u64,
    },
    /// It has read the events, and makes an index of them anew that is damaged.
    MakesAnew,
    /// It holds the whole file of its store before it keeps such an index.
    HoldsWhole,
    /// It has read the events, and does the rest of its start.
    Readies,
    /// A step that this build does not know, said by a daemon of another build.
    Other,
}

impl fmt::Display for Step {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::Opens => f.write_str("it opens its store"),
            Self::Migrates => f.write_str(
                "it moves its store to a newer schema, which can take minutes where the store is large",
            ),
            Self::Renews => f.write_str(
                "its store is damaged, and it makes a new one of everything that still reads, which can take minutes where the store is large",
            ),
            Self::Reads { read, of } => write!(f, "it has read {read} of its {of} events"),
            Self::MakesAnew => f.write_str(
                "it makes a damaged index of its store anew, which can take a minute where the store is large",
            ),
            Self::HoldsWhole => f.write_str(
                "it holds the whole file of its store before it keeps an index that it made anew, which can take minutes where the store is large",
            ),
            Self::Readies => f.write_str("it has read its events, and is almost ready"),
            Self::Other => f.write_str("it is in its start"),
        }
    }
}

/// What a daemon that starts says of itself.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub struct Word {
    /// The process of the daemon.
    pub process: Process,
    /// How far its start is.
    pub step: Step,
}

/// The word of the daemon of `home` that starts now: `None` where none starts, where the word that
/// is there is of a process that is gone, and where it does not read.
pub fn word(home: &Path) -> Option<Word> {
    word_of(home, seen)
}

/// Whether the process of a word still runs.
pub fn runs(word: &Word) -> bool {
    seen(word.process.id) == Seen::Runs(word.process)
}

/// Whether the process of a word has ended. A question to the system that failed says nothing of it.
pub fn gone(word: &Word) -> bool {
    !matches!(seen(word.process.id), Seen::Unanswered) && !runs(word)
}

/// [`word`], with `seen` as the system's answer on a process.
fn word_of(home: &Path, seen: impl FnOnce(u32) -> Seen) -> Option<Word> {
    let bytes = read_own(&home.join(STARTING_FILE), STARTING_MOST).ok()?;
    let value: Value = serde_json::from_slice(&bytes).ok()?;
    let number = |name: &str| value.get(name).and_then(Value::as_u64);
    let process = Process {
        id: number("process").and_then(|id| u32::try_from(id).ok())?,
        made: number("made")?,
    };
    if seen(process.id) != Seen::Runs(process) {
        return None;
    }
    let step = match value.get("step").and_then(Value::as_str) {
        Some("opens") => Step::Opens,
        Some("migrates") => Step::Migrates,
        Some("renews") => Step::Renews,
        Some("reads") => match (number("read"), number("of")) {
            (Some(read), Some(of)) => Step::Reads { read, of },
            _ => Step::Other,
        },
        Some("makes_anew") => Step::MakesAnew,
        Some("holds_whole") => Step::HoldsWhole,
        Some("readies") => Step::Readies,
        _ => Step::Other,
    };
    Some(Word { process, step })
}

/// Writes the word of a home: beside its place and moved onto it, readable by its owner alone, so
/// that a reader finds a whole word or none.
pub fn write_word(home: &Path, word: &Word) -> io::Result<()> {
    let mut text = json!({
        "process": word.process.id,
        "made": word.process.made,
    });
    text["step"] = match word.step {
        Step::Opens => "opens",
        Step::Migrates => "migrates",
        Step::Renews => "renews",
        Step::Reads { read, of } => {
            text["read"] = read.into();
            text["of"] = of.into();
            "reads"
        }
        Step::MakesAnew => "makes_anew",
        Step::HoldsWhole => "holds_whole",
        Step::Readies => "readies",
        Step::Other => "other",
    }
    .into();
    let beside = home.join(format!("{STARTING_FILE}.new"));
    match fs::remove_file(&beside) {
        Err(error) if error.kind() != io::ErrorKind::NotFound => return Err(error),
        _ => {}
    }
    create_own(&beside)?.write_all(&serde_json::to_vec(&text).map_err(io::Error::other)?)?;
    fs::rename(&beside, home.join(STARTING_FILE))
}

/// Whether the opening of the store of `home` moves it to a newer schema, by the header of its file.
/// The header holds the version of the last checkpoint: after a stop that was not clean the journal
/// beside the file may hold a newer one, and then the word is wrong for the length of one opening. A
/// file that does not read, or that is none of Hive, moves nowhere, and the opening says why.
pub fn moves(home: &Path) -> bool {
    let mut bytes = [0_u8; HEADER];
    fs::File::open(home.join(FILE))
        .and_then(|mut file| file.read_exact(&mut bytes))
        .is_ok()
        && header(&bytes).is_ok_and(|header| {
            header.application == schema::APPLICATION_ID && header.schema < schema::known()
        })
}

/// Where the words of a start go.
type Says = Box<dyn FnMut(Option<Step>) + Send>;

/// The word of a daemon that starts, shared by the parts of its start, and taken back once with
/// [`Starting::over`].
pub struct Starting {
    /// Takes each step, and `None` where the start is over. It is gone after that.
    says: Mutex<Option<Says>>,
    /// The step said last, for the answers that the daemon gives while it starts
    /// (`listen/front.rs`), or `None` once the start is over.
    step: Mutex<Option<Step>>,
}

impl Starting {
    /// The word of this process in `home`, whose lock it holds: it says that it opens its store.
    pub fn begin(home: &Path) -> Begun {
        let folder: PathBuf = home.to_owned();
        let this = process(std::process::id());
        Begun::saying(Box::new(move |step| {
            // A word that fails is passed over: it is a help, and no part of the start.
            let _ = match (step, this) {
                (Some(step), Some(process)) => write_word(&folder, &Word { process, step }),
                // A process that the system does not name writes no word that a reader would take.
                (Some(_), None) => Ok(()),
                (None, _) => fs::remove_file(folder.join(STARTING_FILE)),
            };
        }))
    }

    /// Says a step, unless the start is over.
    pub fn says(&self, step: Step) {
        if let Some(says) = &mut *self.says.lock().unwrap_or_else(PoisonError::into_inner) {
            *self.step.lock().unwrap_or_else(PoisonError::into_inner) = Some(step);
            says(Some(step));
        }
    }

    /// The step said last, while the start goes on. It waits for no write of the word.
    pub fn step(&self) -> Option<Step> {
        *self.step.lock().unwrap_or_else(PoisonError::into_inner)
    }

    /// Takes the word back. Nothing is said after it.
    pub fn over(&self) {
        let says = self
            .says
            .lock()
            .unwrap_or_else(PoisonError::into_inner)
            .take();
        if let Some(mut says) = says {
            *self.step.lock().unwrap_or_else(PoisonError::into_inner) = None;
            says(None);
        }
    }

    /// A reader over `reader` that says how much of the log is read ([`Reading`]).
    pub fn reading<'a>(&'a self, reader: &'a (dyn Reader + Sync)) -> Reading<'a> {
        // A store that does not count its events fails its next read, which says so.
        let of = reader.counts().map_or(0, |counts| counts.held);
        self.says(Step::Reads { read: 0, of });
        Reading {
            reader,
            starting: self,
            read: Cell::new(0),
            of,
        }
    }
}

/// A start whose word stands: its drop takes the word back, so that a start that fails leaves none.
pub struct Begun(Arc<Starting>);

impl Begun {
    fn saying(says: Says) -> Self {
        let starting = Arc::new(Starting {
            says: Mutex::new(Some(says)),
            step: Mutex::new(None),
        });
        starting.says(Step::Opens);
        Self(starting)
    }

    /// The word, for a part of the start.
    pub fn starting(&self) -> Arc<Starting> {
        Arc::clone(&self.0)
    }
}

impl Drop for Begun {
    fn drop(&mut self) {
        self.0.over();
    }
}

/// A reader of the log that counts the events of the pages of the whole log that it gives, and says
/// each time that another hundredth of them is read. It gives what the reader under it gives.
pub struct Reading<'a> {
    reader: &'a (dyn Reader + Sync),
    starting: &'a Starting,
    read: Cell<u64>,
    of: u64,
}

impl Reading<'_> {
    /// The hundredths of the events that `read` events are.
    fn hundredths(&self, read: u64) -> u64 {
        read.saturating_mul(100) / self.of.max(1)
    }
}

impl Reader for Reading<'_> {
    fn store(&self) -> StoreId {
        self.reader.store()
    }

    fn read(
        &self,
        scope: &Scope,
        after: Option<&Position>,
        limit: NonZeroUsize,
    ) -> Result<Page, ReadError> {
        let page = self.reader.read(scope, after, limit)?;
        if matches!(scope, Scope::All) {
            let before = self.read.get();
            // Never more than there were: an event may come while the log is read.
            let read = before
                .saturating_add(u64::try_from(page.entries.len()).unwrap_or(u64::MAX))
                .min(self.of);
            self.read.set(read);
            if self.hundredths(read) > self.hundredths(before) {
                self.starting.says(Step::Reads { read, of: self.of });
            }
        }
        Ok(page)
    }

    fn ids_of(
        &self,
        scope: &Scope,
        until: u64,
        page: NonZeroUsize,
    ) -> Result<Vec<(Uuid, Option<SessionId>)>, StoreError> {
        self.reader.ids_of(scope, until, page)
    }

    fn earlier(&self, id: Uuid, before: u64) -> Result<Vec<Earlier>, StoreError> {
        self.reader.earlier(id, before)
    }

    fn get(&self, id: Uuid) -> Result<Option<Stored>, StoreError> {
        self.reader.get(id)
    }

    fn counts(&self) -> Result<Counts, StoreError> {
        self.reader.counts()
    }

    fn difference(&self, id: Uuid) -> Result<Option<Difference>, StoreError> {
        self.reader.difference(id)
    }

    fn run_named(&self, project: ProjectId, name: &RunName) -> Result<Option<RunId>, StoreError> {
        self.reader.run_named(project, name)
    }
}

#[cfg(test)]
mod tests {
    use hive_store::contract::{MemoryStore, Store as _, Writer as _};
    use hive_testkit::mock_api::golden::GoldenLog;
    use hive_testkit::runner::home::Home;

    use super::*;

    /// A process of the test, which no system is asked about.
    const ONE: Process = Process { id: 41, made: 7 };

    /// The word of a daemon reads back as it was written at each step, while its process runs, and
    /// says nothing once that process is gone, or once the system gave its id to another program.
    #[test]
    fn a_word_reads_back_while_the_process_that_wrote_it_runs() {
        let home = Home::new("starting-word").expect("a home of the test");
        let runs = |_: u32| Seen::Runs(ONE);
        assert_eq!(word_of(home.folder(), runs), None, "a home with no word");
        for step in [
            Step::Opens,
            Step::Migrates,
            Step::Renews,
            Step::Reads { read: 3, of: 10 },
            Step::MakesAnew,
            Step::HoldsWhole,
            Step::Readies,
            Step::Other,
        ] {
            let word = Word { process: ONE, step };
            write_word(home.folder(), &word).expect("the word is written");
            assert_eq!(word_of(home.folder(), runs), Some(word));
        }
        let later = Process { id: 41, made: 8 };
        for seen in [
            Seen::Gone,
            Seen::Refused,
            Seen::Unanswered,
            Seen::Runs(later),
        ] {
            assert_eq!(word_of(home.folder(), |_| seen), None, "{seen:?}");
        }
        let file = home.folder().join(STARTING_FILE);
        fs::remove_file(&file).expect("the word goes");
        create_own(&file)
            .and_then(|mut file| file.write_all(br#"{"process":41,"made":7,"step":"later"}"#))
            .expect("the word of another build");
        assert_eq!(
            word_of(home.folder(), runs).map(|word| word.step),
            Some(Step::Other),
            "a step that this build does not know is a start all the same"
        );
        fs::remove_file(&file).expect("the word goes");
        create_own(&file)
            .and_then(|mut file| file.write_all(b"{"))
            .expect("half a word");
        assert_eq!(word_of(home.folder(), runs), None, "half a word");
    }

    /// Only a store of Hive of a schema before that of this build is moved, by the header of its file.
    #[test]
    fn a_store_of_an_older_schema_is_moved_and_no_other() {
        let home = Home::new("starting-moves").expect("a home of the test");
        assert!(!moves(home.folder()), "a home with no store");
        let of = |schema: u32, application: i32| {
            let mut bytes = [0_u8; HEADER];
            bytes[..16].copy_from_slice(b"SQLite format 3\0");
            bytes[60..64].copy_from_slice(&schema.to_be_bytes());
            bytes[68..72].copy_from_slice(&application.to_be_bytes());
            fs::write(home.folder().join(FILE), bytes).expect("the header is written");
            moves(home.folder())
        };
        let (known, hive) = (schema::known(), schema::APPLICATION_ID);
        assert!(of(known - 1, hive) && of(1, hive), "an older schema");
        assert!(!of(known, hive), "the schema of this build");
        assert!(!of(known + 1, hive), "a newer schema, which is refused");
        assert!(!of(known - 1, 0), "a database that is none of Hive");
        fs::write(home.folder().join(FILE), b"SQLite").expect("half a header");
        assert!(!moves(home.folder()), "half a header");
    }

    /// The word of this process stands from the begin of its start until the start is over, or
    /// until the start fails and drops it, and nothing is said after that. The step said last is
    /// there as long.
    #[test]
    fn a_start_says_that_it_starts_until_it_is_over_or_fails() {
        let home = Home::new("starting-begin").expect("a home of the test");
        let begun = Starting::begin(home.folder());
        let said = word(home.folder()).expect("the start says that it starts");
        assert_eq!(said.process.id, std::process::id());
        assert_eq!(said.step, Step::Opens);
        let starting = begun.starting();
        starting.says(Step::Readies);
        assert_eq!(starting.step(), Some(Step::Readies));
        assert_eq!(
            word(home.folder()).map(|word| word.step),
            Some(Step::Readies)
        );
        drop(begun);
        starting.says(Step::Readies);
        assert_eq!(starting.step(), None);
        assert_eq!(word(home.folder()), None);
        assert!(!home.folder().join(STARTING_FILE).exists());
    }

    /// The reader of a start gives the pages of the reader under it, and says how much of the log
    /// is read each time that another hundredth of the events is, and no more often.
    #[test]
    fn the_read_of_the_log_says_how_far_it_is() {
        let log = GoldenLog::read(&hive_testkit::golden::logs().join("permission"))
            .unwrap_or_else(|why| panic!("{why}"));
        let mut store = MemoryStore::new(StoreId::from_uuid(Uuid::from_bytes([3; 16])));
        store.append(log.texts).expect("the store takes the log");
        let reader = store.reader();
        let of = reader.counts().expect("the counts").held;
        assert!(of > 2, "a log of some events");
        let said: Arc<Mutex<Vec<Option<Step>>>> = Arc::default();
        let begun = Begun::saying(Box::new({
            let said = Arc::clone(&said);
            move |step| said.lock().expect("the words").push(step)
        }));
        let starting = begun.starting();
        let reading = starting.reading(&reader);
        let one = NonZeroUsize::MIN;
        let mut at = None;
        loop {
            let page = reading
                .read(&Scope::All, at.as_ref(), one)
                .expect("a page of the log");
            let under = reader
                .read(&Scope::All, at.as_ref(), one)
                .expect("the page under it");
            assert_eq!(page.until, under.until);
            assert_eq!(page.entries.len(), under.entries.len());
            at = page.until.or(at);
            if !page.more {
                break;
            }
        }
        // A read of the log again passes the count of its events, and says no more than all.
        reading
            .read(&Scope::All, None, one)
            .expect("a page of the log");
        drop(begun);
        let said = said.lock().expect("the words").clone();
        let steps = |read: u64| Some(Step::Reads { read, of });
        assert_eq!(said.first(), Some(&Some(Step::Opens)));
        assert_eq!(said.last(), Some(&None), "the word is taken back");
        let reads = &said[1..said.len() - 1];
        assert_eq!(reads.first(), Some(&steps(0)));
        assert_eq!(reads.last(), Some(&steps(of)));
        assert!(
            reads.len() <= 101 && reads.windows(2).all(|two| two[0] != two[1]),
            "each hundredth is said once: {reads:?}"
        );
    }
}
