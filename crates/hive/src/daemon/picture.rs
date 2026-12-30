//! The picture of the disk ([`Picture`]): what the readers of the daemon brought last of each folder that it goes by.
//!
//! A folder may lie on a drive that is away, on a share that hangs or on a disk that is only slow, and the system stops
//! no question that was asked of it. So nobody who has other work asks the disk. Readers ask it, on threads of
//! their own, and everybody else goes by what they brought.
//!
//! # A place
//!
//! What is read together is a place: a checkout with its definition files, a folder that a file names, a folder of the
//! home. It is known by the key of its spelling (`hive_core::place`), so `\\?\C:\shop` and `C:\shop` are one. A place
//! is read by one reader at a time, and what a reading brought is taken as a whole at its end.
//!
//! - **What was brought last stands**, for as long as nothing newer comes, however old it is.
//! - **A late answer counts when it comes.** Each question has a number from the moment at which it was asked, and an
//!   answer never takes the place of one to a later question.
//! - **What was never brought is unknown.** [`NotRead`] says so, and nothing else leaves the picture where nobody knows: no
//!   error by which the system gave up, no "not found" and no folder that resolves to nothing. Whoever makes something of
//!   the files and the folders has it only with the first thing of which nobody knows ([`Pass::made`], [`Memory::made`]).
//! - **No question goes out for a path with a link on it that nobody judged.** The way to each is walked name by name,
//!   whoever asks and whenever, the readers by themselves too. So a pull that put links where folders were has no other
//!   machine asked, however they lead on, and a file that names a folder has none asked either (`picture/world.rs`). What a
//!   walk met counts for [`WITHIN`] in its reading: a link that somebody puts there in that time, or while a question is
//!   out, is followed by the questions of that reading, as a scan of the disk itself follows it.
//! - **An error by which the system gives up is no answer** (`picture/world.rs`): nothing that was known goes by it,
//!   and nobody hears that the folder answers again. Where a place gives none at the end of its reading, nothing of
//!   that reading counts. A drive or a volume of which the system said "not found" and that is back within one reading may
//!   be told as gone until the next.
//! - **The folder that a session reports is asked for as its program has it already**, wherever that leads
//!   ([`Reported`]): where nobody can judge the way there, a reader has the ingest search for it by its text, so that the session
//!   is filed as that search says. The one that stands in its transcript is asked for so too, but beside that file, so that no
//!   other machine is asked for it than the file's.
//! - **What many answers decide together is one search** ([`Search`]): which checkouts hold a folder, and what their files
//!   declare, and by which project a standing rule answers there. A reader makes it as a whole, by the code that asks the disk
//!   itself elsewhere, and what it asked and was told comes back as one ([`Tape`]).
//! - **Behind a link that leads nowhere nobody knows what is there.** A volume that goes may leave its empty mount point,
//!   and what lay on it is not gone while a link still leads there.
//!
//! # Who waits
//!
//! - **A scan** begins a pass ([`Picture::pass`]). It has all that the pass before asked brought again, waits for the
//!   readers together, and at most [`WITHIN`] in all. Then it reads from the memory. What is new to it, as a file that
//!   somebody wrote, is brought within the same time, and what does not come is there for a later pass.
//! - **Who can wait a moment**, as the hook of a session that starts, looks at one folder ([`Picture::look`]).
//! - **Who must not wait**, as a job of the writer of the log, asks the memory ([`Picture::memory`]). It never asks the
//!   disk. What it asked for is brought behind it, so the next one has it, and whoever was told that a folder is
//!   unknown hears when it answers ([`Picture::on_answer`]).
//! - **Who files a session** asks the memory too, and an answer of the last minute alone counts for him while the folder
//!   gives answers ([`LATELY`]), as the session keeps the project that it gets ([`Picture::reported`]). An answer from before
//!   the session began counts for him no more, however new it is: its checkout may have been made in between.
//!
//! # The readers
//!
//! The places that answered in time when they were read last have [`LANES`] readers, and all others, the new ones and
//! the late ones, have as many of their own, so that a folder without an answer does not take the reader of one that
//! answers (`picture/places.rs`).
//!
//! - **A place is late** where nothing came of it within [`WITHIN`]. Its reader stays with it, and another one takes
//!   the next place. Nobody waits for its next reading either, so a folder that is only slow holds up one pass. At most
//!   [`LATE`] readers stay so. From then on a late place keeps the turn of the others, and a pass waits for none that has
//!   no reader. So there are twice [`LANES`] threads and [`LATE`] more at most, and one that tells the news.
//! - **A folder is quiet** where [`MISSES`] places below it gave no answer and none below it gave one since. Then
//!   nothing below it is asked but one place, and the next one where that gives no answer either, for as long as fewer
//!   than twice [`MISSES`] are out, or than [`MISSES`] where half of [`LATE`] are taken. After [`AGAIN`] one more is
//!   asked, each in its turn, and where as many are out already, one that nobody read yet, while less than half of
//!   [`LATE`] is taken. A new place is asked at once. One answer ends it. So a share with hundreds of checkouts that
//!   goes away is waited for once, and nobody needs a list of the drives, the shares and the mounts of the node. Where
//!   the disk said that a place lies elsewhere, as behind a link, the folders above that one count.
//! - **A place that the system gave up** is asked again after [`AGAIN`]. On Windows a share is given up after some time,
//!   while a question of Linux to a mount that hangs may never come back. Where one is out for [`GIVEN_UP`], the place
//!   is asked again beside it, for twice as many readings as [`MISSES`] in all. One that never comes back keeps its part
//!   of that room. Once all of it is taken, a place whose question is out is read again when that comes back, or after a
//!   start of the daemon.
//! - **A link that nobody read yet** gives its text first, which hangs on nothing that lies elsewhere. So links to a
//!   dead share count for the share, and not for the folder in which they stand beside others that answer.
//!
//! Whoever uses a picture begins a pass every some seconds, since nobody else sees that a reading is late for which
//! nobody waits.

use std::collections::BTreeMap;
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicBool, AtomicU64, Ordering};
use std::sync::{Arc, Condvar, Mutex, MutexGuard, PoisonError};
use std::time::Duration;

use hive_core::clock::Clock;
use hive_core::place::{Folder, System};
use hive_core::time::Timestamp;
use hive_registry::file::Files;
use hive_registry::version::VERIFY_EVERY;
use hive_store::ingest::places::{Resolution, Resolve};

#[cfg(test)]
pub use asked::every_reason;
use asked::{Answer, Answers, Question};
pub use asked::{EndsWith, NotRead, Reported, Unsure, Why};
use places::State;
pub use tape::{Search, Searches, Tape, What};
pub use world::Person;
use world::{By, World};

mod asked;
mod last;
mod places;
mod readers;
mod tape;
#[cfg(test)]
pub(super) mod tests;
mod world;

/// How long a pass waits for the readers in all, and whoever looks at one folder for that one.
pub const WITHIN: Duration = Duration::from_secs(2);

/// After how long a place that the system gave up is asked again, and one place of a quiet folder.
pub const AGAIN: Duration = Duration::from_secs(60);

/// How old an answer may be by which a session is filed, while its folder gives answers.
pub const LATELY: Duration = Duration::from_secs(60);

/// After how long a question that never came back is given up, and its place asked again beside it.
pub const GIVEN_UP: Duration = Duration::from_secs(60 * 60);

/// How many readers read the places that answered in time, and as many read the others.
pub const LANES: usize = 4;

/// How many readers may stay with places that are late.
pub const LATE: usize = 32;

/// After how many places without an answer the folder above them is quiet.
pub const MISSES: usize = 4;

/// After how many passes in which nobody asked for it an answer about a file is forgotten.
const FORGOTTEN_AFTER: u64 = 64;

/// How many answers about where a folder lies are kept. The ones that nobody asked for the longest go first.
const PLACES_KEPT: usize = 4096;

/// The folder in which a checkout keeps its definition files, and what says of which repository it is.
const IN_A_CHECKOUT: [&str; 2] = [".hive", ".git"];

/// What a reading of a whole folder asks, as [`Picture::look`] has it read.
pub type Reads = Arc<dyn Fn(&Path, &dyn Files, &dyn Resolve) + Send + Sync>;

/// The bounds of the readers.
#[derive(Clone)]
struct Bounds {
    /// [`WITHIN`].
    within: Duration,
    /// Whether a place is late as soon as it is asked, as a test says of one that it holds, so that it waits for no
    /// real time. No place is in a daemon.
    is_late_at_once: Arc<dyn Fn(&Path) -> bool + Send + Sync>,
}

impl Default for Bounds {
    fn default() -> Self {
        Self {
            within: WITHIN,
            is_late_at_once: Arc::new(|_| false),
        }
    }
}

/// The picture of the disk (the module doc). A clone is the same picture.
#[derive(Clone)]
pub struct Picture {
    of: Arc<Kept>,
}

struct Kept {
    world: Arc<World>,
    reads: Reads,
    clock: Arc<dyn Clock>,
    bounds: Bounds,
    /// The number of the last question.
    count: Arc<AtomicU64>,
    state: Mutex<State>,
    /// Rings where a reading ended, or a place is late.
    came: Condvar,
    wakes: Mutex<Option<Arc<dyn Fn() + Send + Sync>>>,
    searches: Mutex<Option<Arc<dyn Searches>>>,
}

impl std::fmt::Debug for Picture {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        let silent = self.silent();
        f.debug_struct("Picture").field("silent", &silent).finish()
    }
}

/// What the disk said last.
#[derive(Clone, PartialEq, Eq, Debug)]
pub struct Known<T> {
    /// What it said.
    pub given: T,
    /// When it was asked for, as the clock of the daemon says it: the answer may have come much later.
    pub brought: Timestamp,
    /// Whether the folder gives no answer now, so that nobody knows whether it is so still.
    pub is_silent: bool,
}

/// That nobody knows it now, and what may still come of that ([`Picture::searched`]).
#[derive(Clone, PartialEq, Eq, Debug)]
pub struct Unread {
    /// What nobody knows.
    pub not: NotRead,
    /// Whether its folder gives no answer now.
    is_silent: bool,
    /// Whether whoever was asked says nothing at all to it now, neither an answer nor why there is none: a drive that hangs, or
    /// a scan that is at work.
    is_unheard: bool,
    /// Whether an answer may come without a long wait.
    may_come: bool,
}

impl Unread {
    /// That nobody knows yet what is at `at`, for a reason that no reader of the picture takes away: a scan reads it.
    /// `is_under_way` says whether one is at work now.
    pub fn waits(at: PathBuf, is_under_way: bool) -> Self {
        Self {
            not: NotRead { at, why: None },
            is_silent: false,
            is_unheard: is_under_way,
            may_come: false,
        }
    }

    #[cfg(test)]
    fn of(not: NotRead, (is_silent, is_unheard): (bool, bool)) -> Self {
        let may_come = false;
        Self {
            not,
            is_silent,
            is_unheard,
            may_come,
        }
    }

    /// What ends the wait of a session for it. Each reason has its end here and nowhere else, so none is without one: also
    /// one that says nothing, as an answer that is too old each time, or a scan that never comes. What the disk said before
    /// it fell silent is no reason any more.
    pub fn ends(&self) -> EndsWith {
        if self.is_unheard {
            return EndsWith::WithAnAnswer;
        }
        let by_its_place = if self.is_silent {
            EndsWith::WithAnAnswer
        } else {
            EndsWith::WithADay
        };
        let why = self.not.why.as_ref();
        why.and_then(Why::ends).unwrap_or(by_its_place)
    }

    /// Whether an answer may come without a long wait, so that somebody who can wait a moment does ([`Picture::until`]).
    pub fn may_come(&self) -> bool {
        self.may_come
    }

    /// Whether nobody asked yet, or an answer is on its way that is not late. It is known after a moment, whatever it is.
    pub fn is_awaited(&self) -> bool {
        let is_told = |why: &Why| why.is_of_the_disk() || why.leads_to_silence();
        !self.is_silent && !self.not.why.as_ref().is_some_and(is_told)
    }
}

/// What gave no answer as somebody made something of all that did, for whoever keeps that ([`Picture::is_still`]).
#[derive(Clone, PartialEq, Eq, Debug)]
pub struct Silence {
    pass: u64,
    /// The number of the last thing that had happened as he began.
    count: u64,
    /// The places, each with whether it was silent: the disk may also have said that nobody can know it.
    places: BTreeMap<u64, bool>,
}

impl Silence {
    /// Whether everything gave an answer.
    pub fn is_none(&self) -> bool {
        self.places.is_empty()
    }
}

/// What came of a look at a folder ([`Picture::look`]).
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Looked {
    /// It was read now. Where the way to it leads to what nobody can judge, nobody knows still what is there
    /// ([`Picture::placed`]).
    Now,
    /// It gave no answer now, and what was brought before stands.
    Before,
    /// It never gave an answer.
    Unknown,
}

/// A place without an answer, or a folder below which nothing gives one ([`Picture::silent`]).
#[derive(Clone, PartialEq, Eq, Debug)]
pub struct Silent {
    /// The folder.
    pub at: PathBuf,
    /// Since when nobody has an answer, as the clock of the daemon says it.
    pub since: Timestamp,
    /// Whether it stands for all the places below it.
    pub is_all_below: bool,
}

impl Picture {
    /// The picture of what `files` and `places` say, on the node of `person`. A whole folder is read as `reads` reads it.
    pub fn new(
        files: Arc<dyn Files>,
        places: Arc<dyn Resolve>,
        reads: Reads,
        person: Person,
        clock: Arc<dyn Clock>,
    ) -> Self {
        // This is the picture of the daemon. Where it runs in a test, it waits for the disk for as long as that takes.
        let within = if cfg!(test) { WITHIN * 30 } else { WITHIN };
        let bounds = Bounds {
            within,
            ..Bounds::default()
        };
        Self::within((files, places), reads, person, clock, bounds)
    }

    fn within(
        (files, places): (Arc<dyn Files>, Arc<dyn Resolve>),
        reads: Reads,
        person: Person,
        clock: Arc<dyn Clock>,
        bounds: Bounds,
    ) -> Self {
        let system = places.system();
        Self {
            of: Arc::new(Kept {
                world: Arc::new(World::new(files, places, person, Arc::clone(&clock))),
                reads,
                clock,
                count: Arc::default(),
                state: Mutex::new(State::new(system, bounds.within)),
                bounds,
                came: Condvar::new(),
                wakes: Mutex::default(),
                searches: Mutex::default(),
            }),
        }
    }

    /// Has `wakes` called each time an answer comes of which somebody was told that nobody knows it. The question is asked
    /// again and again, until 64 passes went by in which nobody asked it: who waits longer asks it in each pass. It is
    /// called on the thread of a reader, which holds nothing meanwhile, and once for all that answers while it runs.
    pub fn on_answer(&self, wakes: impl Fn() + Send + Sync + 'static) {
        *lock(&self.of.wakes) = Some(Arc::new(wakes));
    }

    /// Has `searches` make the searches that go by more than the disk.
    pub fn searches_by(&self, searches: Arc<dyn Searches>) {
        *lock(&self.of.searches) = Some(searches);
    }

    /// The time, as the clock of the daemon says it.
    pub fn now(&self) -> Timestamp {
        self.of.clock.now()
    }

    /// Begins a pass (the module doc, Who waits): what it gives is asked by one scan.
    pub fn pass(&self) -> Pass {
        let began = self.of.clock.now();
        let mut state = lock(&self.of.state);
        state.is_overdue(began);
        let number = state.pass_begins(began);
        self.of.start(&mut state);
        let wait = state.wait_begins();
        let state = self
            .of
            .came
            .wait_timeout_while(state, self.of.bounds.within, |state| state.awaits_any());
        let (mut state, waited) = state.unwrap_or_else(PoisonError::into_inner);
        if waited.timed_out() {
            state.wait_is_over(wait, began);
            state.awaits_none();
            self.of.start(&mut state);
        }
        drop(state);
        Pass {
            of: self.clone(),
            number,
            began,
            is_spent: AtomicBool::new(waited.timed_out()),
        }
    }

    /// Has what was missed asked for again, as a pass does, and waits for none of it.
    pub fn asks_again(&self) {
        let now = self.of.clock.now();
        let mut state = lock(&self.of.state);
        state.is_overdue(now);
        state.pass_begins(now);
        state.awaits_none();
        self.of.start(&mut state);
    }

    /// What was brought until now, for one who must not wait (the module doc, Who waits).
    pub fn memory(&self) -> Memory {
        Memory { of: self.clone() }
    }

    /// Where `folder` lies, as it is known now. It asks no disk ([`Picture::memory`]).
    ///
    /// # Errors
    ///
    /// Where nobody knows it.
    pub fn placed(&self, folder: &Folder) -> Result<Known<Resolution>, NotRead> {
        self.of_a_place(&Question::Resolve(folder.clone()), |question| {
            self.known(question)
        })
    }

    /// Where the folder of a session lies, as [`Picture::placed`] says it, and as the ingest finds it where nobody can judge the
    /// way there.
    ///
    /// # Errors
    ///
    /// Where nobody knows it, as no answer came, or none within the last minute from a folder that gives answers
    /// ([`LATELY`]).
    pub fn reported(&self, folder: &Reported) -> Result<Known<Resolution>, NotRead> {
        self.reported_since(folder, None)
    }

    /// The same for a session that began at `since`, where that is known: an answer from before is too old, but where its folder
    /// gives none now.
    ///
    /// # Errors
    ///
    /// Where nobody knows it.
    pub fn reported_since(
        &self,
        folder: &Reported,
        since: Option<Timestamp>,
    ) -> Result<Known<Resolution>, NotRead> {
        self.of_a_place(&Question::Reported(folder.clone()), |question| {
            self.lately(question, since)
        })
    }

    /// What the search `of` met, for somebody to whom an answer from before `since` says nothing, also where the folder gives
    /// none now. It asks no disk.
    ///
    /// # Errors
    ///
    /// Where nobody knows it, or not for the last minute though the folder gives answers ([`LATELY`]).
    pub fn searched(
        &self,
        of: &Search,
        since: Option<Timestamp>,
    ) -> Result<Known<Arc<Tape>>, Unread> {
        let question = Question::Search(of.clone());
        let not_read = || NotRead {
            at: question.path().to_owned(),
            why: None,
        };
        let known = self.lately(&question, since).and_then(|known| {
            let is_before = is_past(since, self.now()).is_some_and(|since| known.brought < since);
            let given = match known.given {
                Answer::Tape(tape) if !is_before => tape,
                _ => return Err(not_read()),
            };
            Ok(Known {
                given,
                brought: known.brought,
                is_silent: known.is_silent,
            })
        });
        known.map_err(|not| self.unread(&question, not))
    }

    /// What the search `of` met last, however long ago that is, for whoever only shows it. It is asked again meanwhile.
    pub fn remembers(&self, of: &Search) -> Option<Known<Arc<Tape>>> {
        let known = self.known(&Question::Search(of.clone())).ok()?;
        let Answer::Tape(given) = known.given else {
            return None;
        };
        Some(Known {
            given,
            brought: known.brought,
            is_silent: known.is_silent,
        })
    }

    /// Has the search `of` made anew behind whoever asks, since it asks for something else now than what it met. Nobody knows it
    /// until then.
    pub fn again(&self, of: &Search) -> Unread {
        let question = Question::Search(of.clone());
        let mut state = lock(&self.of.state);
        let place = self.of.place(&mut state, &question);
        state.wants(place, &question, self.now());
        self.of.start(&mut state);
        drop(state);
        let not = NotRead {
            at: question.path().to_owned(),
            why: None,
        };
        self.unread(&question, not)
    }

    /// Has all of `of` searched now, each anew, and waits until that is done, as [`Picture::until`] does.
    pub fn brings(&self, of: &[Search], within: Duration) {
        let began = self.now();
        self.until((began, within), || {
            let unread = (of.iter()).filter_map(|of| self.searched(of, Some(began)).err());
            unread
                .max_by_key(|unread| unread.may_come)
                .map_or(Ok(()), Err)
        });
    }

    /// The same as [`Picture::reported_since`], with what may still come where nobody knows it.
    ///
    /// # Errors
    ///
    /// Where nobody knows it.
    pub fn reported_or_not(
        &self,
        folder: &Reported,
        since: Option<Timestamp>,
    ) -> Result<Known<Resolution>, Unread> {
        let known = self.reported_since(folder, since);
        known.map_err(|not| self.unread(&Question::Reported(folder.clone()), not))
    }

    /// What is so now of a question of which nobody knew the answer a moment ago. All of it is of one moment, also why:
    /// another word may have come since `not`.
    fn unread(&self, question: &Question, not: NotRead) -> Unread {
        let mut state = lock(&self.of.state);
        let place = self.of.place(&mut state, question);
        state.is_missed(place, question);
        let why = state.says(question).err().and_then(|now| now.why);
        let not = NotRead { why, ..not };
        Unread {
            not,
            is_silent: state.is_silent(place),
            is_unheard: state.is_unheard(place),
            may_come: state.may_come(place),
        }
    }

    /// The silence of now, for whoever begins to make something of many folders. Nothing is in it yet.
    pub fn silence(&self) -> Silence {
        let state = lock(&self.of.state);
        Silence {
            pass: state.last.pass,
            count: state.count,
            places: BTreeMap::new(),
        }
    }

    /// Notes in `silence` that the search `of` gave no answer.
    pub fn is_without(&self, silence: &mut Silence, of: &Search) {
        let mut state = lock(&self.of.state);
        let place = self.of.place(&mut state, &Question::Search(of.clone()));
        silence.places.insert(place, state.is_silent(place));
    }

    /// Whether nothing of `silence` gave an answer since it began, or may give one now. It is so for one pass at most, as what
    /// nobody asks for any more is not asked again.
    pub fn is_still(&self, silence: &Silence) -> bool {
        let state = lock(&self.of.state);
        let mut places = silence.places.iter();
        silence.pass == state.last.pass
            && places.all(|(id, was_silent)| state.is_as_it_was(*id, (silence.count, *was_silent)))
    }

    /// Whether the folder of a session gives no answer now, and not only none yet: itself, a folder over it, or the one to which a
    /// link leads it.
    pub fn is_silent(&self, folder: &Reported) -> bool {
        let mut state = lock(&self.of.state);
        let place = self
            .of
            .place(&mut state, &Question::Reported(folder.clone()));
        state.is_silent(place)
    }

    /// Where the folder lies that a file in `beside` names, as [`Picture::placed`] says it.
    ///
    /// # Errors
    ///
    /// Where nobody knows it, as [`Picture::reported`] says.
    #[cfg(test)]
    pub fn placed_beside(
        &self,
        folder: &Folder,
        beside: &Folder,
    ) -> Result<Known<Resolution>, NotRead> {
        let named = Question::Named(folder.clone(), beside.clone());
        self.of_a_place(&named, |question| self.lately(question, None))
    }

    /// What is known of the folder of a session, where that is of now. A session keeps the project that it begins with, and
    /// something else may have come to stand in the folder since somebody asked for it. So an older answer is none and is
    /// asked for anew, but for a folder that gives none now: there the last one stands, until the folder is asked again and
    /// answers ([`AGAIN`]). One from after now is an older one too, as the clock was set back since. So is one from before
    /// `since`, the time at which the session began. A session that began after now says nothing, for the same reason.
    fn lately(
        &self,
        question: &Question,
        since: Option<Timestamp>,
    ) -> Result<Known<Answer>, NotRead> {
        let known = self.known(question)?;
        let kept = &self.of;
        let now = kept.clock.now();
        let is_of_now = known.brought <= now
            && between(known.brought, now) <= LATELY
            && is_past(since, now).is_none_or(|since| known.brought >= since);
        if known.is_silent || is_of_now {
            return Ok(known);
        }
        let mut state = lock(&kept.state);
        let place = kept.place(&mut state, question);
        state.wants(place, question, now);
        state.is_missed(place, question);
        kept.start(&mut state);
        Err(NotRead {
            at: question.path().to_owned(),
            why: None,
        })
    }

    fn of_a_place(
        &self,
        question: &Question,
        known: impl FnOnce(&Question) -> Result<Known<Answer>, NotRead>,
    ) -> Result<Known<Resolution>, NotRead> {
        let known = known(question)?;
        let given = match known.given {
            Answer::Resolution(given) => given,
            _ => Resolution::default(),
        };
        Ok(Known {
            given,
            brought: known.brought,
            is_silent: known.is_silent,
        })
    }

    /// What is known of a question now, which is brought anew behind it.
    fn known(&self, question: &Question) -> Result<Known<Answer>, NotRead> {
        let kept = &self.of;
        let now = kept.clock.now();
        let mut state = lock(&kept.state);
        let place = kept.place(&mut state, question);
        if !state.last.is_of_this_pass(question) {
            state.wants(place, question, now);
            kept.start(&mut state);
        }
        let known = state.says(question);
        if known.is_err() {
            state.is_missed(place, question);
        }
        known
    }

    /// Reads the whole folder `folder` now, and waits for it at most `within`, and [`WITHIN`] in any case. Where it is
    /// silent already it waits for nothing.
    pub fn look(&self, folder: &Path, within: Duration) -> Looked {
        self.looks((folder, By::Given), &[], within)
    }

    /// The same for the folder of a session, so that [`Picture::reported`] knows it then.
    pub fn look_at(&self, folder: &Reported, within: Duration) -> Looked {
        let asked = Question::Reported(folder.clone());
        self.looks((asked.path(), By::Given), &[&asked], within)
    }

    /// The same, with the search for the checkouts of the session, so that [`Picture::searched`] knows that too.
    pub fn look_all_over(&self, folder: &Reported, within: Duration) -> Looked {
        let asked = Question::Reported(folder.clone());
        let search = Question::Search(Search::of_a_session(folder));
        let by = self.of.world.by(&asked);
        self.looks((asked.path(), by), &[&asked, &search], within)
    }

    /// Has the folder of a session and the checkouts that hold it looked for now, as whoever files the session is about to
    /// ask, until `known` says that all is known: for `within` after `began` at most ([`Picture::until`]).
    pub fn finds_out(
        &self,
        folder: &Reported,
        (began, within): (Timestamp, Duration),
        known: impl Fn() -> Result<(), Unread>,
    ) {
        self.look_all_over(folder, within);
        self.until((began, within), known);
    }

    /// Makes the search `of` now, as [`Picture::look`] reads a folder.
    pub fn looks_for(&self, of: &Search, within: Duration) -> Looked {
        let search = Question::Search(of.clone());
        self.looks(
            (search.path(), self.of.world.by(&search)),
            &[&search],
            within,
        )
    }

    /// Waits until `known` says that all is known, for as long after `began` as `within` says, and [`WITHIN`] in any case, and
    /// no longer once no answer may come without a long wait. `known` asks the memory, so what it misses is brought.
    pub fn until(
        &self,
        (began, within): (Timestamp, Duration),
        known: impl Fn() -> Result<(), Unread>,
    ) {
        let within = within.min(self.of.bounds.within);
        loop {
            let state = lock(&self.of.state);
            let turns = state.turns;
            drop(state);
            let Err(unread) = known() else {
                return;
            };
            let left = within.saturating_sub(between(began, self.now()));
            let state = lock(&self.of.state);
            // Where a reading ended since, it may have been the one that was missed.
            if left.is_zero() || !unread.may_come && state.turns == turns {
                return;
            }
            let waited =
                (self.of.came).wait_timeout_while(state, left, |state| state.turns == turns);
            let (state, waited) = waited.unwrap_or_else(PoisonError::into_inner);
            drop(state);
            if waited.timed_out() {
                return;
            }
        }
    }

    fn looks(&self, (folder, by): (&Path, By), asked: &[&Question], within: Duration) -> Looked {
        let now = self.of.clock.now();
        let mut state = lock(&self.of.state);
        let place = state.place(folder, by);
        state.is_overdue(now);
        state.touches(place);
        for asked in asked {
            state.wants(place, asked, now);
        }
        let reading = state.wants_whole(place, now);
        self.of.start(&mut state);
        let Some(reading) = reading else {
            return state.looked(place, None);
        };
        let wait = state.wait_begins();
        let state =
            self.of
                .came
                .wait_timeout_while(state, within.min(self.of.bounds.within), |state| {
                    state.may_read(place, reading)
                });
        let (mut state, waited) = state.unwrap_or_else(PoisonError::into_inner);
        // A shorter wait says nothing of what others wait for: that is late once its own time is over.
        if waited.timed_out() && within >= self.of.bounds.within {
            state.wait_is_over(wait, now);
            self.of.start(&mut state);
        }
        state.looked(place, Some(reading))
    }

    /// The places that give no answer now, and once for all of them each folder below which none does.
    pub fn silent(&self) -> Vec<Silent> {
        lock(&self.of.state).silent()
    }
}

impl Kept {
    /// The place in which `path` lies: a checkout for what is in its definition files, one folder of the home, and
    /// any other path itself.
    fn place_of<'a>(&self, path: &'a Path) -> &'a Path {
        if let Some(home) = self.world.home_of(path)
            && let Ok(below) = path.strip_prefix(home)
        {
            let names = below.components().count();
            let is_kept = below.starts_with(hive_registry::file::PROJECTS);
            let own = names.min(if is_kept { 2 } else { 1 });
            return path.ancestors().nth(names - own).unwrap_or(path);
        }
        let is_in_one = |at: &&Path| {
            at.file_name()
                .is_some_and(|name| IN_A_CHECKOUT.iter().any(|own| name == *own))
        };
        let own = path.ancestors().find(is_in_one).and_then(Path::parent);
        own.unwrap_or(path)
    }

    /// The place of a question.
    fn place(&self, state: &mut State, question: &Question) -> u64 {
        let known = state.last.place_of(question);
        let place = known.unwrap_or_else(|| {
            let path = question.path();
            let is_itself = question.is_of_the_path();
            let own = if is_itself { path } else { self.place_of(path) };
            state.place(own, self.world.by(question))
        });
        state.touches(place);
        place
    }
}

/// The answers of one pass ([`Picture::pass`]).
pub struct Pass {
    of: Picture,
    number: u64,
    began: Timestamp,
    /// Whether the time of the pass is over.
    is_spent: AtomicBool,
}

impl Pass {
    /// What `makes` makes of the files and the folders.
    ///
    /// # Errors
    ///
    /// The same, where it met something of which nobody knows.
    pub fn made<T>(
        &self,
        makes: impl FnOnce(&dyn Files, &dyn Resolve) -> T,
    ) -> Result<T, Unsure<T>> {
        asked::made(self, makes)
    }

    /// How long this pass may wait still. A clock that is set back gives it no more than the whole time.
    fn left(&self) -> Duration {
        if self.is_spent.load(Ordering::SeqCst) {
            return Duration::ZERO;
        }
        let gone = between(self.began, self.of.of.clock.now());
        self.of.of.bounds.within.saturating_sub(gone)
    }
}

impl Answers for Pass {
    fn system(&self) -> System {
        self.of.of.world.system()
    }

    fn answer(&self, question: Question) -> Result<Answer, NotRead> {
        let kept = &self.of.of;
        let mut state = lock(&kept.state);
        state.last.is_used(&question, self.number);
        if state.last.is_of(&question, self.number) {
            return state.says(&question).map(|known| known.given);
        }
        let left = self.left();
        let place = kept.place(&mut state, &question);
        state.is_overdue(kept.clock.now());
        let is_asked = state.wants(place, &question, self.began);
        kept.start(&mut state);
        if is_asked && !left.is_zero() {
            let waited = kept.came.wait_timeout_while(state, left, |state| {
                !state.last.is_of(&question, self.number) && state.may_come(place)
            });
            let (after, waited) = waited.unwrap_or_else(PoisonError::into_inner);
            state = after;
            if waited.timed_out() {
                self.is_spent.store(true, Ordering::SeqCst);
                // It may have begun a moment ago, as what is left of the time of a pass may be short.
                state.is_overdue(kept.clock.now());
                kept.start(&mut state);
            }
        }
        state.last.is_used(&question, self.number);
        state.says(&question).map(|known| known.given)
    }
}

/// The answers that were brought until now ([`Picture::memory`]).
pub struct Memory {
    of: Picture,
}

impl Memory {
    /// What `makes` makes of the files and the folders.
    ///
    /// # Errors
    ///
    /// The same, where it met something of which nobody knows.
    pub fn made<T>(
        &self,
        makes: impl FnOnce(&dyn Files, &dyn Resolve) -> T,
    ) -> Result<T, Unsure<T>> {
        asked::made(self, makes)
    }
}

impl Answers for Memory {
    fn system(&self) -> System {
        self.of.of.world.system()
    }

    fn answer(&self, question: Question) -> Result<Answer, NotRead> {
        self.of.known(&question).map(|known| known.given)
    }
}

/// The time `since`, where it is none after `now`.
fn is_past(since: Option<Timestamp>, now: Timestamp) -> Option<Timestamp> {
    since.filter(|since| *since <= now)
}

/// The time from `earlier` to `now`, and none where the clock was set back meanwhile.
fn between(earlier: Timestamp, now: Timestamp) -> Duration {
    let gone = now.since(earlier);
    gone.map_or(Duration::ZERO, |gone| {
        Duration::from_millis(gone.as_millis())
    })
}

/// The time `by` after `now`.
fn after(now: Timestamp, by: Duration) -> Timestamp {
    let millis = u64::try_from(by.as_millis()).ok();
    let by = millis.and_then(|millis| hive_core::time::Duration::from_millis(millis).ok());
    by.and_then(|by| now.checked_add(by))
        .unwrap_or(Timestamp::MAX)
}

fn lock<T>(of: &Mutex<T>) -> MutexGuard<'_, T> {
    of.lock().unwrap_or_else(PoisonError::into_inner)
}
