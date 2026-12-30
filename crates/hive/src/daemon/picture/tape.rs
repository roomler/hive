//! A search that a reader makes as a whole ([`Search`]), and what it asked and was told ([`Tape`]).
//!
//! The picture judges each question by itself (`picture/world.rs`), and says of some that nobody can judge them. Whoever
//! files a session, places work or answers for the person asks many questions in a row, and each answer decides the next one.
//! So that search is not put together from single answers. A reader makes it, over the disk itself and by the code that the
//! scan and the command lines use, and what it asked and was told comes back as one. The same code then runs over that, on
//! a thread that must not wait, and comes to the same end.
//!
//! - **An error is on the tape as the disk gave it**, whatever it says, so the search takes it as it takes it from the disk.
//! - **What the search did not ask is not on the tape.** Where something else changed meanwhile, so that the search asks
//!   something else now, nobody knows it ([`NotRead`]), and the search is made anew.
//! - **A search asks nobody who was not asked before.** The registry and the inbox made each of them on the thread of the
//!   writer, by the same rules of what may be asked.
//!
//! **A tape tells of one moment.** The folder of which it tells is asked for once more at its end, since its drive may have
//! gone in the middle, and what lay there would be told as gone. Where it is another one than at the begin, the search is
//! made anew, three times at most, and then nobody knows it.
//!
//! **A tape has an age and an end.** It is kept under its search alone, so no search goes by the tape of another folder, nor
//! by that of the same folder for something else. The next search of that folder takes its place, and it is let go after
//! 64 passes in which nobody asked for it, but where its folder gives no answer. A session is filed by one of the last
//! minute alone, and never by one from before it began ([`Picture::searched`](super::Picture::searched)). Only a
//! surface goes by an older one, to say what a rule will do.
//!
//! **It is written nowhere**, since it holds paths and the text of files. In memory it holds each question once, some 50 of
//! them and 10 KB for a worktree, and the text of the definition files that are new. Sessions in one folder share it, and
//! one that the log holds needs none. So 2,000 sessions that begin within two minutes, each in a folder of its own, hold
//! 20 MB for that time, and as many in a few folders hold nearly nothing.
//!
//! **What the file system of the ingest does not find** may be there, since that one has no error: a share that gave up is
//! to it as a folder that is gone. So where its answer lacks anything, a walk of the picture says why. If the system gave
//! up, that counts as below, and if the walk finds more, the question is asked once more.
//!
//! **An error by which the system gave up** makes the tape unknown, and whoever needs it waits, as for a folder that gives no
//! answer. Of a session in a transcript nobody waits for that: its folder is placed as on the disk then ([`Reported`]), and
//! so is its checkout.

use std::collections::HashMap;
use std::io;
use std::path::{Path, PathBuf};
use std::sync::{Arc, Mutex};

use hive_core::place::links::Stands;
use hive_core::place::{Folder, System};
use hive_registry::file::{Files, Item, Stamp, Standing};
use hive_store::ingest::places::{Resolution, Resolve};

use super::asked::{Answer, Answers, NotRead, Question, Refused, Reported, Unsure, Why, made};
use super::lock;
use super::world::is_silence;

/// How often a search is made whose folder is another one at its end.
const TRIES: usize = 3;

/// What a search looks for.
#[derive(Clone, Copy, PartialEq, Eq, Hash, Debug)]
pub enum What {
    /// The checkouts that hold the folder of a session, with their files (`defined.rs`).
    Checkouts,
    /// The same for a folder that the log names (`router.rs`).
    OfTheLog,
    /// What stands at a folder and above it, by which a standing rule answers there (`inbox/place.rs`).
    Place,
    /// Where a folder lies, as the ingest says it.
    Lies,
    /// What stands at a path, as the ingest says it.
    Stands,
}

/// A search for a folder.
#[derive(Clone, PartialEq, Eq, Hash, Debug)]
pub struct Search {
    folder: Folder,
    /// The folder beside which it is asked for, or `None` where its path is somebody's own word.
    beside: Option<Folder>,
    what: What,
}

impl Search {
    /// The search for the checkouts of a session.
    pub fn of_a_session(folder: &Reported) -> Self {
        Self {
            folder: folder.folder().clone(),
            beside: folder.file().cloned(),
            what: What::Checkouts,
        }
    }

    /// The search for the checkouts of `folder`, which the log names, beside `beside`.
    pub fn of_the_log(folder: Folder, beside: Folder) -> Self {
        Self {
            folder,
            beside: Some(beside),
            what: What::OfTheLog,
        }
    }

    /// The search for what stands at `folder` and above it.
    pub fn of_a_place(folder: Folder) -> Self {
        Self {
            beside: Some(folder.clone()),
            folder,
            what: What::Place,
        }
    }

    /// The question where `folder` lies, beside `beside` where a file names it.
    pub fn lies(folder: Folder, beside: Option<Folder>) -> Self {
        Self {
            folder,
            beside,
            what: What::Lies,
        }
    }

    /// The question what stands at the path `at`.
    pub fn stands(at: Folder) -> Self {
        Self {
            beside: Some(at.clone()),
            folder: at,
            what: What::Stands,
        }
    }

    /// The folder.
    pub fn folder(&self) -> &Folder {
        &self.folder
    }

    /// The folder beside which it is asked for.
    pub fn beside(&self) -> Option<&Folder> {
        self.beside.as_ref()
    }

    /// What it looks for.
    pub fn what(&self) -> What {
        self.what
    }

    /// Whether it is that of the session whose folder is `folder`.
    pub(super) fn is_of(&self, folder: &Reported) -> bool {
        self.what == What::Checkouts
            && self.folder == *folder.folder()
            && self.beside.as_ref() == folder.file()
    }

    /// Whether an error by which the system gave up counts, as it does on the disk: in a transcript.
    fn takes_what_gave_up(&self) -> bool {
        self.what == What::Checkouts && self.beside.is_some()
    }
}

/// How the searches are made that go by more than the disk.
pub trait Searches: Send + Sync {
    /// Makes the search `of` over `files` and `places`. What it finds is nobody's: it is made again over the tape.
    fn search(&self, of: &Search, files: &dyn Files, places: &dyn Resolve);
}

/// What a search asked and was told.
#[derive(Clone, PartialEq, Eq, Debug)]
pub struct Tape {
    system: System,
    said: HashMap<Question, Answer>,
}

impl Tape {
    fn new(system: System) -> Self {
        Self {
            system,
            said: HashMap::new(),
        }
    }

    /// What `makes` makes of the files and the folders as the search met them.
    ///
    /// # Errors
    ///
    /// The same, where it asked for something else.
    pub fn made<T>(
        &self,
        makes: impl FnOnce(&dyn Files, &dyn Resolve) -> T,
    ) -> Result<T, Unsure<T>> {
        made(self, makes)
    }
}

impl Answers for Tape {
    fn system(&self) -> System {
        self.system
    }

    fn answer(&self, question: Question) -> Result<Answer, NotRead> {
        let said = self.said.get(&question).cloned();
        said.ok_or_else(|| NotRead {
            at: question.path().to_owned(),
            why: None,
        })
    }
}

/// The disk, and what a walk says of a question to the places, which have no error by themselves.
pub(super) type Disk<'a> = ((&'a dyn Files, &'a dyn Resolve), &'a Judges<'a>);

/// What a walk says of a question.
type Judges<'a> = dyn Fn(&Question) -> Result<Answer, Why> + Sync + 'a;

/// The disk while a search is made over it, which is told each thing once.
pub(super) struct Taping<'a> {
    files: &'a dyn Files,
    places: &'a dyn Resolve,
    judges: &'a Judges<'a>,
    tape: Mutex<Tape>,
    /// The first error by which the system gave up.
    gave_up: Mutex<Option<Why>>,
}

impl<'a> Taping<'a> {
    fn new(((files, places), judges): Disk<'a>) -> Self {
        Self {
            files,
            places,
            judges,
            tape: Mutex::new(Tape::new(places.system())),
            gave_up: Mutex::default(),
        }
    }

    /// What the search `of` asks and is told, where `searches` makes those that go by more than the disk. It is made anew where
    /// its folder is another one at the end than as it began, a few times.
    ///
    /// # Errors
    ///
    /// Where the system gave up, or the folder is another one each time.
    pub(super) fn of(
        of: &Search,
        searches: Option<&dyn Searches>,
        disk: Disk<'a>,
    ) -> Result<Answer, Why> {
        for _ in 0..TRIES {
            if let Some(tape) = Self::once(of, searches, disk)? {
                return Ok(Answer::Tape(Arc::new(tape)));
            }
        }
        Err("its folder is another one than as the search began".into())
    }

    /// The same once, or `None` where the folder is another one at the end.
    fn once(
        of: &Search,
        searches: Option<&dyn Searches>,
        disk: Disk<'a>,
    ) -> Result<Option<Tape>, Why> {
        let taping = Self::new(disk);
        match (of.what, &of.beside) {
            (What::Lies, Some(beside)) => drop(taping.resolve_named(&of.folder, beside)),
            (What::Lies, None) => drop(taping.resolve(&of.folder)),
            (What::Stands, _) => drop(taping.stands(of.folder.as_str())),
            _ => {
                if let Some(searches) = searches {
                    searches.search(of, &taping, &taping);
                }
            }
        }
        taping.ends(of)
    }

    fn ends(self, of: &Search) -> Result<Option<Tape>, Why> {
        let (files, places) = (self.files, self.places);
        let tape = self.tape.into_inner();
        let tape = tape.unwrap_or_else(std::sync::PoisonError::into_inner);
        let gave_up = lock(&self.gave_up).take();
        if let Some(why) = gave_up.filter(|_| !of.takes_what_gave_up()) {
            return Err(why);
        }
        // The search began with its folder.
        let folder = Path::new(of.folder.as_str());
        for (question, said) in &tape.said {
            let now = match question {
                Question::Canonical(path) if path == folder => match files.canonical(path) {
                    Ok(path) => Answer::Path(path),
                    Err(error) => Answer::Refused(Refused::of(&error)),
                },
                Question::Named(named, beside) if *named == of.folder => {
                    Answer::Resolution(places.resolve_named(named, beside))
                }
                _ => continue,
            };
            if now != *said {
                return Ok(None);
            }
        }
        Ok(Some(tape))
    }

    /// What the disk says of `question`, which is asked by `asks`, once more at once where the system gives up: a connection to
    /// a share may be made anew by the first.
    fn told<T>(
        &self,
        question: Question,
        asks: impl Fn() -> io::Result<T>,
        says: impl FnOnce(T) -> Answer,
    ) -> Answer {
        if let Some(said) = lock(&self.tape).said.get(&question) {
            return said.clone();
        }
        let given = match asks() {
            Err(error) if is_silence(&error) => asks(),
            given => given,
        };
        let said = match given {
            Ok(given) => says(given),
            Err(error) => {
                if is_silence(&error) {
                    lock(&self.gave_up).get_or_insert_with(|| Why::of(&error));
                }
                Answer::Refused(Refused::of(&error))
            }
        };
        lock(&self.tape).said.insert(question, said.clone());
        said
    }

    /// What the places say of `question`, which is asked by `asks`. They have no error, so what they do not find may be there,
    /// and the system gave up on the way. So where the answer is not `whole` a walk says why. Where that one finds more, the
    /// places are asked once more, as they may have met a share that was away for a moment.
    fn placed(
        &self,
        question: Question,
        asks: impl Fn() -> Answer,
        is_whole: impl Fn(&Answer) -> bool,
    ) -> Answer {
        if let Some(said) = lock(&self.tape).said.get(&question) {
            return said.clone();
        }
        let mut said = asks();
        if !is_whole(&said) {
            match (self.judges)(&question) {
                Err(why) if why.gave_up() => {
                    lock(&self.gave_up).get_or_insert(why);
                }
                Ok(more) if more != said => said = asks(),
                _ => {}
            }
        }
        lock(&self.tape).said.insert(question, said.clone());
        said
    }
}

/// Whether nothing is missing in where a folder lies.
fn is_in_a_checkout(said: &Answer) -> bool {
    matches!(said, Answer::Resolution(given) if given.resolved.is_some() && given.checkout.is_some())
}

macro_rules! tapes {
    ($self:ident, $question:ident, $ask:ident, $path:expr, $answer:ident) => {
        match $self.told(
            Question::$question($path.to_owned()),
            || $self.files.$ask($path),
            Answer::$answer,
        ) {
            Answer::$answer(given) => Ok(given),
            Answer::Refused(refused) => Err(refused.error()),
            _ => Err(io::Error::other("another question was answered")),
        }
    };
}

impl Files for Taping<'_> {
    fn items(&self, folder: &Path) -> io::Result<Vec<Item>> {
        tapes!(self, Items, items, folder, Items)
    }

    fn stamp(&self, file: &Path) -> io::Result<Option<Stamp>> {
        tapes!(self, Stamp, stamp, file, Stamp)
    }

    fn read(&self, file: &Path) -> io::Result<Vec<u8>> {
        let said = self.told(
            Question::Read(file.to_owned()),
            || self.files.read(file),
            |bytes| Answer::Bytes(bytes.into()),
        );
        bytes(said)
    }

    fn canonical(&self, path: &Path) -> io::Result<PathBuf> {
        tapes!(self, Canonical, canonical, path, Path)
    }

    fn entries(&self, folder: &Path) -> io::Result<Vec<Item>> {
        tapes!(self, Entries, entries, folder, Items)
    }

    fn standing(&self, path: &Path) -> io::Result<Standing> {
        tapes!(self, Standing, standing, path, Standing)
    }

    fn read_here(&self, file: &Path) -> io::Result<Vec<u8>> {
        let said = self.told(
            Question::ReadHere(file.to_owned()),
            || self.files.read_here(file),
            |bytes| Answer::Bytes(bytes.into()),
        );
        bytes(said)
    }
}

fn bytes(said: Answer) -> io::Result<Vec<u8>> {
    match said {
        Answer::Bytes(given) => Ok(given.to_vec()),
        Answer::Refused(refused) => Err(refused.error()),
        _ => Err(io::Error::other("another question was answered")),
    }
}

impl Resolve for Taping<'_> {
    fn system(&self) -> System {
        self.places.system()
    }

    fn resolve(&self, folder: &Folder) -> Resolution {
        let asks = || Answer::Resolution(self.places.resolve(folder));
        resolution(self.placed(Question::Resolve(folder.clone()), asks, is_in_a_checkout))
    }

    /// As the thread that goes by the tape asks for it.
    fn resolve_where(&self, folder: &Folder, may: &dyn Fn(&Folder) -> bool) -> Resolution {
        if may(folder) {
            self.resolve_named(folder, folder)
        } else {
            Resolution::default()
        }
    }

    fn stands(&self, path: &str) -> Stands {
        let asks = || Answer::Stands(self.places.stands(path));
        let is_there =
            |said: &Answer| !matches!(said, Answer::Stands(Stands::Nothing | Stands::Other));
        match self.placed(Question::Stands(path.to_owned()), asks, is_there) {
            Answer::Stands(given) => given,
            _ => Stands::Other,
        }
    }

    fn resolve_named(&self, folder: &Folder, beside: &Folder) -> Resolution {
        let asks = || Answer::Resolution(self.places.resolve_named(folder, beside));
        let question = Question::Named(folder.clone(), beside.clone());
        resolution(self.placed(question, asks, is_in_a_checkout))
    }
}

fn resolution(said: Answer) -> Resolution {
    match said {
        Answer::Resolution(given) => given,
        _ => Resolution::default(),
    }
}
