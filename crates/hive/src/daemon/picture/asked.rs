//! The questions about files and folders, what became of each ([`Outcome`]), and one reading of a place ([`Reading`]).
//!
//! What leaves the picture is an answer or [`NotRead`], and never an error by which the system gave up. How the disk is
//! asked, and what of it may be, stands in `picture/world.rs`.

use std::collections::HashMap;
use std::io;
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicU64, Ordering};
use std::sync::{Arc, Mutex, PoisonError};

use hive_core::place::links::Stands;
use hive_core::place::{Folder, Spelling, System};
use hive_core::time::Timestamp;
use hive_registry::file::{Files, Item, NotAFile, Stamp, Standing};
use hive_store::ingest::places::{Resolution, Resolve};

use super::lock;
use super::tape::{Search, Searches, Tape, Taping, What};
use super::world::{By, End, Here, Known, Steps, Tells, World, is_silence};

/// Nobody knows what is there: nobody read it yet, or it gives no answer. It is no error of the system, and whoever asks
/// the files gets it as the error by which they say that nobody knows ([`Files`]).
#[derive(Clone, PartialEq, Eq, Debug)]
pub struct NotRead {
    /// What was asked for.
    pub at: PathBuf,
    /// Why the disk gave no answer, where it said something.
    pub why: Option<Why>,
}

/// What ends the wait of a session for something that nobody knows ([`Unread::ends`](super::Unread::ends)).
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum EndsWith {
    /// An answer alone, however long that takes: the drive gives none, and whose the session is stands on it.
    WithAnAnswer,
    /// A day, where no answer comes before: whatever it is, the drive is not what is waited for.
    WithADay,
}

/// Why nobody knows what is there.
#[derive(Clone, PartialEq, Eq, Debug)]
pub struct Why {
    words: Arc<str>,
    kind: Kind,
}

/// What a [`Why`] is. Whoever goes by it asks for this, and never for the words.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
enum Kind {
    /// Nobody asked the disk, or what it said on the way counts no more. An answer may come.
    NotAsked,
    /// The system gave up.
    GaveUp,
    /// It gave an error of which no rule here knows anything: neither that it is an answer, nor that nobody answered.
    Unruled,
    /// The disk answers there, and nobody can judge by it where the way goes on.
    Unjudged,
    /// What the way itself says.
    Of(Way),
}

/// A reason that the way to a folder gives.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub(super) enum Way {
    /// The disk answers, and something on the way is not there.
    IsNotThere,
    /// The disk answers, and nothing is at the end of a link.
    LeadsToNothing,
    /// A link leads to where nobody asks now, as nothing gave an answer there.
    LeadsToSilence,
}

impl Why {
    /// That the disk answers there, and that nobody can judge by it where the way goes on.
    pub(super) fn unjudged(words: &str) -> Self {
        Self {
            words: words.into(),
            kind: Kind::Unjudged,
        }
    }

    /// What `error` says, by which somebody gave up.
    pub(super) fn of(error: &io::Error) -> Self {
        let own = error.get_ref().and_then(|error| error.downcast_ref());
        own.cloned().unwrap_or_else(|| Self {
            words: error.to_string().into(),
            kind: if is_away(error) {
                Kind::Of(Way::IsNotThere)
            } else if is_silence(error) {
                Kind::GaveUp
            } else {
                Kind::Unruled
            },
        })
    }

    /// Whether the disk answers, and nothing is where the way leads. The drive to which it leads may be out, and come back.
    pub fn leads_to_nothing(&self) -> bool {
        matches!(self.kind, Kind::Of(Way::IsNotThere | Way::LeadsToNothing))
    }

    /// What ends the wait of a session for it, or `None` where only its place says that: nobody asked, or no answer came yet.
    pub(super) fn ends(&self) -> Option<EndsWith> {
        match self.kind {
            Kind::NotAsked => None,
            Kind::GaveUp | Kind::Of(Way::LeadsToSilence) => Some(EndsWith::WithAnAnswer),
            Kind::Unruled | Kind::Unjudged | Kind::Of(Way::IsNotThere | Way::LeadsToNothing) => {
                Some(EndsWith::WithADay)
            }
        }
    }

    /// Whether nothing is there, or the disk gives an error of which nobody knows whether an answer comes behind it, as a broken
    /// one does. The folder may come back, and it may be gone.
    pub fn is_gone_or_broken(&self) -> bool {
        self.leads_to_nothing() || self.is_unruled()
    }

    /// Whether that is so at the end of a link.
    pub(super) fn is_behind_a_link(&self) -> bool {
        self.kind == Kind::Of(Way::LeadsToNothing)
    }

    /// Whether nobody asked since nothing answers there now.
    pub fn leads_to_silence(&self) -> bool {
        self.kind == Kind::Of(Way::LeadsToSilence)
    }

    pub(super) fn is_unruled(&self) -> bool {
        self.kind == Kind::Unruled
    }

    /// Whether the system gave up.
    pub(super) fn gave_up(&self) -> bool {
        self.kind == Kind::GaveUp
    }

    /// Whether the disk answered, be it with an error of which no rule knows anything, so that whoever asks it himself is told
    /// the same.
    pub(super) fn is_answered(&self) -> bool {
        self.is_of_the_disk() && !self.gave_up()
    }

    /// Whether the disk answers there, so that no waiting makes known what lies behind.
    pub fn is_unjudged(&self) -> bool {
        self.kind == Kind::Unjudged
    }

    /// Whether the disk was asked and this is what came of it, be it that the system gave up. Otherwise no answer came yet.
    pub fn is_of_the_disk(&self) -> bool {
        self.kind != Kind::NotAsked && !self.leads_to_silence()
    }
}

/// Whether the registry says by `error` that the way is not there and that its drive may be out: that of Windows has no top then
/// ([`hive_registry::file::Whose`]). It has the kind of an error by which the system gives up, and words of its own, which
/// that of the system has not.
fn is_away(error: &io::Error) -> bool {
    error.kind() == io::ErrorKind::NotConnected && error.get_ref().is_some()
}

impl From<&str> for Why {
    /// That no answer came yet.
    fn from(words: &str) -> Self {
        Self {
            words: words.into(),
            kind: Kind::NotAsked,
        }
    }
}

impl From<Way> for Why {
    fn from(way: Way) -> Self {
        let words = match way {
            Way::IsNotThere => "the way to it is not there",
            Way::LeadsToNothing => "a link leads there, and nothing is there",
            Way::LeadsToSilence => "nothing answers where the link leads",
        };
        Self {
            words: words.into(),
            kind: Kind::Of(way),
        }
    }
}

/// Every reason for which nobody knows something, with whether the drive gives no answer: each kind, and none, both where the
/// place is silent and where it is not, and both where no word at all comes of it and where one does. A kind that is added
/// has to be named here first.
#[cfg(test)]
pub fn every_reason(at: &Path) -> Vec<(super::Unread, bool)> {
    let next = |kind: Option<Kind>| match kind {
        None => Some(Kind::NotAsked),
        Some(Kind::NotAsked) => Some(Kind::GaveUp),
        Some(Kind::GaveUp) => Some(Kind::Unruled),
        Some(Kind::Unruled) => Some(Kind::Unjudged),
        Some(Kind::Unjudged) => Some(Kind::Of(Way::IsNotThere)),
        Some(Kind::Of(Way::IsNotThere)) => Some(Kind::Of(Way::LeadsToNothing)),
        Some(Kind::Of(Way::LeadsToNothing)) => Some(Kind::Of(Way::LeadsToSilence)),
        Some(Kind::Of(Way::LeadsToSilence)) => None,
    };
    let kinds = std::iter::successors(Some(None), |kind| next(*kind).map(Some));
    let of = |(kind, is_silent, is_unheard): (Option<Kind>, bool, bool)| {
        let words = Arc::from(format!("{kind:?}"));
        let why = kind.map(|kind| Why { words, kind });
        let at = at.to_owned();
        let gives_none = match kind {
            None | Some(Kind::NotAsked) => is_silent,
            Some(kind) => [Kind::GaveUp, Kind::Of(Way::LeadsToSilence)].contains(&kind),
        };
        let unread = super::Unread::of(NotRead { at, why }, (is_silent, is_unheard));
        (unread, gives_none || is_unheard)
    };
    let each = kinds.flat_map(|kind| {
        let both = [false, true].into_iter();
        both.flat_map(move |is| [(kind, is, false), (kind, is, true)])
    });
    each.map(of).collect()
}

impl std::fmt::Display for Why {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str(&self.words)
    }
}

impl std::error::Error for Why {}

/// The folder that a session reports as its own, by its hook, by the stream of a harness that Hive launched or in its transcript,
/// and no other one: none that a file names for anything else or a repository holds, and none below it.
///
/// Its program runs there already, or ran there. So where the picture may not judge the way to it, or a link of a repository
/// leads it to another machine, the search of the ingest is made for it as the text has it, by a reader and at the end of its
/// reading. The session has the project, the checkout and the folder of that search then. So it is where the folder is there and
/// its driver gives no final path of it, where a file of git in it names something behind a link that leads to nothing, and where
/// the disk gives an error of the device at such a file: the disk answered, and says no more later.
///
/// **By a hook,** where the way to the folder itself leads to nothing, a checkout that this search finds is there all the same,
/// and without one the drive may be away. That session waits, but not for good ([`Unread::ends`](super::Unread::ends)). So it is with an error of
/// which no rule knows anything, at the folder itself.
///
/// **In a transcript,** somebody else may have written the file. So the search is the one of the ingest for a folder that a file
/// names (`Resolve::resolve_named`), which asks no other machine for it than that of the file. It is made as well where the
/// system gave up on the way, as where the folder is there and the share of its repository is not, since the ingest makes it at
/// that moment too. It is not made where the disk was not asked at all: an answer may still come
/// ([`Why::is_of_the_disk`]).
#[derive(Clone, PartialEq, Eq, Hash, Debug)]
pub struct Reported {
    folder: Folder,
    /// The folder of the transcript.
    file: Option<Folder>,
}

impl Reported {
    /// `folder`, which stood in the input of a hook as the folder of its session.
    pub fn by_a_hook(folder: Folder) -> Self {
        Self { folder, file: None }
    }

    /// `folder`, which stood as the folder of its session in a line of its transcript, a file in the folder `file`.
    pub fn in_a_transcript(folder: Folder, file: Folder) -> Self {
        Self {
            folder,
            file: Some(file),
        }
    }

    /// The folder, as the session has it.
    pub fn folder(&self) -> &Folder {
        &self.folder
    }

    /// The folder of the transcript, where it stood in one.
    pub fn file(&self) -> Option<&Folder> {
        self.file.as_ref()
    }
}

impl std::fmt::Display for NotRead {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        write!(f, "{} gave no answer yet", self.at.display())?;
        match &self.why {
            Some(why) => write!(f, ": {why}"),
            None => Ok(()),
        }
    }
}

impl std::error::Error for NotRead {}

impl NotRead {
    /// What `error` says of it, where it is this one.
    pub fn of(error: &io::Error) -> Option<&Self> {
        error.get_ref()?.downcast_ref()
    }
}

/// An error that is an answer, as it is kept and given more than once.
#[derive(Clone, PartialEq, Eq, Debug)]
pub(super) enum Refused {
    /// What was to be read is no regular file.
    NotAFile,
    /// An error of the system, by its number.
    System(i32),
    /// Any other, by its kind and its words.
    Other(io::ErrorKind, String),
}

impl Refused {
    pub(super) fn of(error: &io::Error) -> Self {
        if NotAFile::is(error) {
            return Self::NotAFile;
        }
        let other = || Self::Other(error.kind(), error.to_string());
        error.raw_os_error().map_or_else(other, Self::System)
    }

    pub(super) fn error(&self) -> io::Error {
        match self {
            Self::NotAFile => NotAFile::error(),
            Self::System(raw) => io::Error::from_raw_os_error(*raw),
            Self::Other(kind, text) => io::Error::new(*kind, text.clone()),
        }
    }
}

/// A question to the file system: one of [`Files`] or of [`Resolve`].
#[derive(Clone, PartialEq, Eq, Hash, Debug)]
pub(super) enum Question {
    /// [`Files::items`].
    Items(PathBuf),
    /// [`Files::entries`].
    Entries(PathBuf),
    /// [`Files::stamp`].
    Stamp(PathBuf),
    /// [`Files::standing`].
    Standing(PathBuf),
    /// [`Files::canonical`].
    Canonical(PathBuf),
    /// [`Files::read`].
    Read(PathBuf),
    /// [`Files::read_here`].
    ReadHere(PathBuf),
    /// [`Resolve::resolve`].
    Resolve(Folder),
    /// The same for a folder that a session reports ([`Reported`]).
    Reported(Reported),
    /// [`Resolve::resolve_named`], with the folder of the file that names it.
    Named(Folder, Folder),
    /// [`Resolve::stands`].
    Stands(String),
    /// A search, which its reader makes over the disk itself (`picture/tape.rs`).
    Search(Search),
}

impl Question {
    /// What it asks for.
    pub(super) fn path(&self) -> &Path {
        match self {
            Self::Items(path)
            | Self::Entries(path)
            | Self::Stamp(path)
            | Self::Standing(path)
            | Self::Canonical(path)
            | Self::Read(path)
            | Self::ReadHere(path) => path,
            Self::Resolve(folder)
            | Self::Reported(Reported { folder, .. })
            | Self::Named(folder, _) => Path::new(folder.as_str()),
            Self::Stands(path) => Path::new(path),
            Self::Search(search) => Path::new(search.folder().as_str()),
        }
    }

    /// Whether a scan asks it each time anew, and not only where something changed.
    pub(super) fn is_of_each_pass(&self) -> bool {
        matches!(
            self,
            Self::Items(_)
                | Self::Entries(_)
                | Self::Stamp(_)
                | Self::Standing(_)
                | Self::Canonical(_)
        )
    }

    /// What is asked with it in one reading: with the search for the checkouts of a session its folder.
    pub(super) fn also(&self) -> Option<Self> {
        match self {
            Self::Search(search) if search.what() == What::Checkouts => {
                Some(Self::Reported(Reported {
                    folder: search.folder().clone(),
                    file: search.beside().cloned(),
                }))
            }
            _ => None,
        }
    }

    /// Whether its place is the path itself, and no checkout around it.
    pub(super) fn is_of_the_path(&self) -> bool {
        self.is_of_the_ingest() || matches!(self, Self::Search(_))
    }

    /// Whether it is one of the ingest, whose file system has no error.
    pub(super) fn is_of_the_ingest(&self) -> bool {
        matches!(
            self,
            Self::Resolve(_) | Self::Reported(_) | Self::Named(..) | Self::Stands(_)
        )
    }
}

/// A folder, with from whom its path came. The readers walk to it by themselves too, where nobody asks and where a link led to
/// it, and then as whoever was given it: who reads its files follows no link that a session in it does not.
#[derive(Clone, PartialEq, Eq, Debug)]
pub(super) struct Own {
    spelt: Option<Spelling>,
    folder: PathBuf,
    by: By,
}

impl Own {
    pub(super) fn new(system: System, folder: &Path, by: By) -> Self {
        let text = folder.to_str().and_then(|text| Folder::new(text).ok());
        Self {
            spelt: text.map(|text| Spelling::of(system, &text)),
            folder: folder.to_owned(),
            by: if by == By::Checkout { By::Given } else { by },
        }
    }

    pub(super) fn folder(&self) -> &Path {
        &self.folder
    }

    /// The folder as it is spelled, or nothing where it has no text.
    pub(super) fn spelt(&self) -> Option<&Spelling> {
        self.spelt.as_ref()
    }

    /// What is one for each name of one folder. A session in it and whoever reads its files have one place, and each their own
    /// way to it ([`Reading::begins`]). One that a file names is a place of its own.
    pub(super) fn key(&self, system: System) -> String {
        let own = match &self.spelt {
            Some(spelt) => spelt.key().to_owned(),
            // It is known by its path alone, which no spelling is like.
            None => format!("{}\0", self.folder.display()),
        };
        match &self.by {
            By::File(beside) => format!("{own}\0{}", Spelling::of(system, beside).key()),
            _ => own,
        }
    }

    /// Whether `path` is this folder by whichever of its names.
    fn is_at(&self, system: System, path: &Path) -> bool {
        let other = path.to_str().and_then(|text| Folder::new(text).ok());
        let other = other.map(|other| Spelling::of(system, &other));
        let is_spelt =
            |own: &Spelling| other.as_ref().is_some_and(|other| own.key() == other.key());
        path == self.folder || self.spelt.as_ref().is_some_and(is_spelt)
    }
}

/// An answer.
#[derive(Clone, PartialEq, Eq, Debug)]
pub(super) enum Answer {
    /// The entries of a folder.
    Items(Vec<Item>),
    /// The stamp of a file, where it is there.
    Stamp(Option<Stamp>),
    /// What stands at a path.
    Standing(Standing),
    /// A canonical path.
    Path(PathBuf),
    /// The bytes of a file.
    Bytes(Arc<[u8]>),
    /// Where a folder lies.
    Resolution(Resolution),
    /// What stands at a path, as the ingest asks it.
    Stands(Stands),
    /// What a search met.
    Tape(Arc<Tape>),
    /// An error that is an answer ([`is_an_answer`]).
    Refused(Refused),
}

impl Answer {
    /// The answer to `question` where nothing is there.
    pub(super) fn nothing(question: &Question) -> Self {
        match question {
            Question::Items(_) | Question::Entries(_) => Self::Items(Vec::new()),
            Question::Stamp(_) => Self::Stamp(None),
            Question::Resolve(_) | Question::Reported(_) | Question::Named(..) => {
                Self::Resolution(Resolution::default())
            }
            Question::Stands(_) => Self::Stands(Stands::Nothing),
            Question::Standing(_)
            | Question::Canonical(_)
            | Question::Read(_)
            | Question::ReadHere(_)
            | Question::Search(_) => Self::Refused(Refused::of(&io::ErrorKind::NotFound.into())),
        }
    }

    /// The answer to `question` where nobody may ask for it. The file system of the ingest has no error.
    pub(super) fn refused(question: &Question, refused: Refused) -> Self {
        match question {
            Question::Resolve(_) | Question::Reported(_) | Question::Named(..) => {
                Self::Resolution(Resolution::default())
            }
            Question::Stands(_) => Self::Stands(Stands::Other),
            _ => Self::Refused(refused),
        }
    }
}

/// What became of a question: its answer, or why the disk gave none.
pub(super) type Outcome = Result<Answer, Why>;

/// Who answers questions, from the disk or from the memory.
pub(super) trait Answers: Send + Sync {
    /// The system of the node.
    fn system(&self) -> System;

    /// What is known of `question`.
    fn answer(&self, question: Question) -> Result<Answer, NotRead>;
}

/// What somebody made of the files and the folders where he asked for something of which nobody knows anything.
#[derive(Clone, PartialEq, Eq, Debug)]
pub struct Unsure<T> {
    /// What he made of the rest. The files said [`NotRead`] there, and a folder of the ingest resolved to nothing, as that
    /// file system has no error.
    pub made: T,
    /// The first thing of which nobody knows.
    pub met: NotRead,
}

/// What `makes` makes of the files and the folders as `of` knows them, or the same with the first thing of which it does
/// not know. There is no other way to ask for them.
pub(super) fn made<T>(
    of: &dyn Answers,
    makes: impl FnOnce(&dyn Files, &dyn Resolve) -> T,
) -> Result<T, Unsure<T>> {
    let asks = Asks {
        of,
        met: Mutex::default(),
    };
    let made = makes(&asks, &asks);
    let met = asks
        .met
        .into_inner()
        .unwrap_or_else(PoisonError::into_inner);
    match met {
        Some(met) => Err(Unsure { made, met }),
        None => Ok(made),
    }
}

/// The files and the folders while somebody makes something of them.
struct Asks<'a> {
    of: &'a dyn Answers,
    met: Mutex<Option<NotRead>>,
}

impl Asks<'_> {
    fn told(&self, question: Question) -> Result<Answer, NotRead> {
        self.notes(self.of.answer(question))
    }

    /// Notes that something was asked for of which nobody knows.
    fn notes<T>(&self, told: Result<T, NotRead>) -> Result<T, NotRead> {
        told.inspect_err(|not_read| {
            lock(&self.met).get_or_insert_with(|| not_read.clone());
        })
    }
}

macro_rules! gives {
    ($self:ident, $question:expr, $answer:ident) => {
        match $self.told($question) {
            Ok(Answer::$answer(given)) => Ok(given),
            Ok(Answer::Refused(refused)) => Err(refused.error()),
            Ok(_) => Err(io::Error::other("another question was answered")),
            Err(not_read) => Err(io::Error::other(not_read)),
        }
    };
}

impl Files for Asks<'_> {
    fn items(&self, folder: &Path) -> io::Result<Vec<Item>> {
        gives!(self, Question::Items(folder.to_owned()), Items)
    }

    fn stamp(&self, file: &Path) -> io::Result<Option<Stamp>> {
        gives!(self, Question::Stamp(file.to_owned()), Stamp)
    }

    fn read(&self, file: &Path) -> io::Result<Vec<u8>> {
        gives!(self, Question::Read(file.to_owned()), Bytes).map(|bytes| bytes.to_vec())
    }

    fn canonical(&self, path: &Path) -> io::Result<PathBuf> {
        gives!(self, Question::Canonical(path.to_owned()), Path)
    }

    fn entries(&self, folder: &Path) -> io::Result<Vec<Item>> {
        gives!(self, Question::Entries(folder.to_owned()), Items)
    }

    fn standing(&self, path: &Path) -> io::Result<Standing> {
        gives!(self, Question::Standing(path.to_owned()), Standing)
    }

    fn read_here(&self, file: &Path) -> io::Result<Vec<u8>> {
        gives!(self, Question::ReadHere(file.to_owned()), Bytes).map(|bytes| bytes.to_vec())
    }
}

impl Resolve for Asks<'_> {
    fn system(&self) -> System {
        self.of.system()
    }

    fn resolve(&self, folder: &Folder) -> Resolution {
        resolution(self.told(Question::Resolve(folder.clone())))
    }

    /// Whoever asks so walked to the folder himself. From there on it is asked for beside itself, now and by each reader,
    /// and so are the folders that are met in turn.
    fn resolve_where(&self, folder: &Folder, may: &dyn Fn(&Folder) -> bool) -> Resolution {
        if may(folder) {
            self.resolve_named(folder, folder)
        } else {
            Resolution::default()
        }
    }

    fn stands(&self, path: &str) -> Stands {
        match self.told(Question::Stands(path.to_owned())) {
            Ok(Answer::Stands(given)) => given,
            _ => Stands::Other,
        }
    }

    fn resolve_named(&self, folder: &Folder, beside: &Folder) -> Resolution {
        resolution(self.told(Question::Named(folder.clone(), beside.clone())))
    }
}

fn resolution(told: Result<Answer, NotRead>) -> Resolution {
    match told {
        Ok(Answer::Resolution(given)) => given,
        _ => Resolution::default(),
    }
}

/// One question with what became of it, and its number among all that were asked, taken before it was asked.
pub(super) struct Brought {
    pub(super) question: Question,
    pub(super) asked: u64,
    /// When it was asked. An answer may come much later, and says how it was then.
    pub(super) at: Timestamp,
    pub(super) outcome: Outcome,
    /// Whether the place answers whoever asks so.
    pub(super) answers: bool,
}

/// What one reading of a place brought.
#[derive(Default)]
pub(super) struct Read {
    pub(super) brought: Vec<Brought>,
    /// Whether the place answers each who asked.
    pub(super) answers: bool,
    pub(super) lies: Lies,
}

/// Where the folder of a place lies, as a reading found it.
#[derive(Clone, PartialEq, Eq, Default, Debug)]
pub(super) struct Lies {
    /// Whether a link leads there.
    pub(super) is_led: bool,
    /// The folder, as the system says it or else as the walk ended. The inner `None` is nowhere.
    pub(super) at: Option<Option<PathBuf>>,
}

/// One reading of a place: it asks the file system on the thread of a reader, and keeps what it brought.
pub(super) struct Reading<'a> {
    steps: Steps<'a>,
    own: &'a Own,
    /// The link that led to the place or through it, where one did.
    link: Option<&'a Own>,
    /// Who hears where each link on the way to the place leads.
    tells: Tells<'a>,
    /// For whom the way to the place was walked, and why it gave no answer where it gave none.
    ways: Mutex<Vec<(By, Result<(), Why>)>>,
    /// The number of the last question of all readings.
    count: &'a AtomicU64,
    /// Each with the folder that must stand still at the end.
    brought: Mutex<Vec<(Brought, Option<Here>)>>,
    /// How the searches are made that go by more than the disk.
    searches: Option<Arc<dyn Searches>>,
}

/// Why nobody knows yet what a search meets, which is made at the end of its reading.
const AT_THE_END: &str = "its search is not made yet";

impl<'a> Reading<'a> {
    /// A reading of the place `own`.
    pub(super) fn new(
        world: &'a World,
        count: &'a AtomicU64,
        (own, link): (&'a Own, Option<&'a Own>),
        tells: Tells<'a>,
    ) -> Self {
        Self {
            steps: Steps::new(world),
            own,
            link,
            tells,
            ways: Mutex::default(),
            count,
            brought: Mutex::default(),
            searches: None,
        }
    }

    /// The same, whose searches `searches` makes.
    pub(super) fn searching(mut self, searches: Option<Arc<dyn Searches>>) -> Self {
        self.searches = searches;
        self
    }

    /// Walks to the place, before anything of it is asked by whoever asks so. A link that a repository holds leads one there
    /// and not the other, so what the one hears says nothing of what the other does.
    ///
    /// # Errors
    ///
    /// Why it gives no answer, or that a link on the way is not to be followed now.
    pub(super) fn begins(&self, by: &By) -> Result<(), Why> {
        let ways = lock(&self.ways);
        let known = ways.iter().find(|(one, _)| one == by);
        let known = known.map(|(_, way)| way.clone());
        drop(ways);
        known.unwrap_or_else(|| {
            let end = self.steps.walk(self.own.folder(), by, Some(self.tells));
            let way = end.map(drop);
            lock(&self.ways).push((by.clone(), way.clone()));
            way
        })
    }

    /// What it brought. The drive or the share may have gone in the middle of the reading. So each folder is asked for once
    /// more in which something is not there, and so is the place itself where a question gave no answer. Where nothing
    /// stands at the place, the link is asked that led there: while that leads nowhere, nobody knows. Where the place gives
    /// whoever asks so no answer, nothing that he asked in this reading has one. And where nobody can judge the way to a folder
    /// that a session reports, the search of the ingest is made for it ([`Reported`]).
    pub(super) fn ends(self) -> Read {
        let rested = std::mem::take(&mut *lock(&self.brought));
        let mut stood = HashMap::<Here, Result<(), Why>>::new();
        let mut stands = |folder: Here| {
            let stands = stood.entry(folder);
            let stands = stands.or_insert_with_key(|folder| self.steps.is_there(folder));
            stands.clone()
        };
        let mut brought = Vec::with_capacity(rested.len());
        for (mut one, above) in rested {
            if let Some(Err(why)) = above.filter(|_| one.outcome.is_ok()).map(&mut stands) {
                one.outcome = Err(why);
            }
            brought.push(one);
        }
        if self.link.is_some() || brought.iter().any(|one| one.outcome.is_err()) {
            self.steps.forgets();
        }
        let mut ways = std::mem::take(&mut *lock(&self.ways));
        if ways.is_empty() {
            ways.push((self.own.by.clone(), Ok(())));
        }
        let mut ends = Vec::with_capacity(ways.len());
        for (by, way) in ways {
            let end = way.and_then(|()| {
                let end = self.steps.walk(self.own.folder(), &by, None)?;
                if let End::Nothing(above) = &end {
                    stands(above.clone())?;
                    if let Some(link) = self.link {
                        self.steps.walk(link.folder(), &link.by, None)?;
                    }
                }
                Ok(end)
            });
            ends.push((by, end));
        }
        for one in &mut brought {
            let by = self.steps.by(&one.question);
            if let Some((_, Err(why))) = ends.iter().find(|(of, _)| *of == by) {
                one.outcome = Err(why.clone());
                one.answers = why.is_unjudged();
            }
            if let (Question::Reported(folder), Err(why)) = (&one.question, &one.outcome) {
                let found = self.steps.searched_by_its_text(folder, why);
                one.answers = found.is_ok();
                one.outcome = found.map(Answer::Resolution);
            }
        }
        self.searches(&mut brought, &ends);
        let is_an_end = |end: &Result<End, Why>| end.as_ref().err().is_none_or(Why::is_unjudged);
        let answers =
            brought.iter().all(|one| one.answers) && ends.iter().all(|(_, end)| is_an_end(end));
        let ends = ends.into_iter().filter_map(|(_, end)| end.ok());
        // A link of the repository leads one who asked there, and the other not.
        let end = ends.max_by_key(|end| matches!(end, End::At(_, true)));
        let lies = end.map(|end| self.lies(end, &brought));
        Read {
            lies: lies.unwrap_or_default(),
            answers,
            brought,
        }
    }

    /// Makes the searches of the reading (`picture/tape.rs`), once everything else is known. That for the checkouts of a session
    /// is made where the folder of the session is known, so that nobody is asked for it who was not asked for that one, and any
    /// other where its place answers, whatever that said. Whoever judges the way there cannot judge each: the search takes an
    /// error as it takes it from the disk.
    fn searches(&self, brought: &mut [Brought], ends: &[(By, Result<End, Why>)]) {
        let known = |search: &Search, brought: &[Brought]| {
            if search.what() == What::Checkouts {
                let of_the_session = brought.iter().find(
                    |one| matches!(&one.question, Question::Reported(folder) if search.is_of(folder)),
                );
                let outcome = of_the_session.map(|one| one.outcome.as_ref().map(drop));
                return outcome
                    .map_or_else(|| Err(AT_THE_END.into()), |known| known.map_err(Why::clone));
            }
            let by = self.steps.by(&Question::Search(search.clone()));
            match ends.iter().find(|(of, _)| *of == by) {
                Some((_, Err(why))) if !why.is_answered() => Err(why.clone()),
                _ => Ok(()),
            }
        };
        let judges = |question: &Question| {
            let known = self.steps.answers(question, &self.steps.by(question))?;
            Ok(known.told().0)
        };
        for at in 0..brought.len() {
            let Question::Search(search) = &brought[at].question else {
                continue;
            };
            let searches = self.searches.as_deref();
            let outcome = known(search, brought)
                .and_then(|()| Taping::of(search, searches, (self.steps.disk(), &judges)));
            let one = &mut brought[at];
            // What another place did not answer says nothing of this one, but that its search is to be made again.
            one.answers = outcome.as_ref().err().is_none_or(|why| !why.gave_up());
            one.outcome = outcome;
        }
    }

    /// Where the place lies. What the system says of it counts before the end of the walk, as it knows a drive that is
    /// mapped to a share.
    fn lies(&self, end: End, brought: &[Brought]) -> Lies {
        let system = self.steps.system();
        let said = brought.iter().find_map(|one| {
            let at = match &one.outcome {
                Ok(Answer::Path(at)) => Some(at.clone()),
                Ok(Answer::Resolution(given)) => {
                    given.resolved.as_ref().map(|at| at.as_str().into())
                }
                _ => return None,
            };
            self.own.is_at(system, one.question.path()).then_some(at)
        });
        match end {
            End::At(at, true) => Lies {
                is_led: true,
                at: Some(said.flatten().or_else(|| Some(at.at().to_owned()))),
            },
            _ => Lies {
                is_led: false,
                at: said,
            },
        }
    }
}

impl Answers for Reading<'_> {
    fn system(&self) -> System {
        self.steps.system()
    }

    fn answer(&self, question: Question) -> Result<Answer, NotRead> {
        let asked = self.count.fetch_add(1, Ordering::SeqCst) + 1;
        let began = self.steps.now();
        if let Question::Search(_) = question {
            let why = Why::from(AT_THE_END);
            let not = NotRead {
                at: question.path().to_owned(),
                why: Some(why.clone()),
            };
            let brought = Brought {
                question,
                asked,
                at: began,
                outcome: Err(why),
                answers: true,
            };
            lock(&self.brought).push((brought, None));
            return Err(not);
        }
        let by = self.steps.by(&question);
        let given = self.begins(&by);
        let given = given.and_then(|()| self.steps.answers(&question, &by));
        let (outcome, above) = match given.map(Known::told) {
            Ok((answer, above)) => (Ok(answer), above),
            Err(why) => (Err(why), None),
        };
        let at = question.path().to_owned();
        let brought = Brought {
            question,
            asked,
            at: began,
            outcome: outcome.clone(),
            answers: true,
        };
        lock(&self.brought).push((brought, above));
        outcome.map_err(|why| NotRead { at, why: Some(why) })
    }
}
