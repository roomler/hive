//! The one way to the disk. It is asked by a path that a walk built (`world/disk.rs`), and the walk judges each link on the
//! way (`world/way.rs`), whoever asks. What a walk met counts for [`WITHIN`] in its reading, and so a link that somebody puts
//! there in that time, or while a question is out, is followed by the questions of that reading, as a scan of the disk itself
//! follows it.
//!
//! **Once a way went through a link of a repository, nothing is asked that the folder of that link may not ask for, whatever
//! link or name comes after.** One function says so ([`Steps::may_be_asked`]), and each name, the end of a walk and where a link
//! leads go through it.
//!
//! # What nobody knows
//!
//! What a walk, a question or a search came to becomes an answer in one place (`world/known.rs`), which says what makes it
//! known.
//!
//! The system says "not found" also of a folder on a share whose server is away, and of one on a drive that is taken
//! out. So a walk that ends at nothing says which folder stands above it, and the reading asks for that one again at its
//! end. An error by which the system gives up is no answer ([`is_an_answer`]). A question that fails so is asked once more
//! at once, since a connection to a share may be made anew by the first.
//!
//! - A volume that is mounted in a folder may be away while the folder stands, and so may the end of a link that the system
//!   follows. So such a one is asked for its canonical path too ([`Steps::is_there`]).
//! - The ingest finds no checkout for a worktree whose repository is not there. So the folders that its files of git name are
//!   walked to as well, behind the search, and nobody knows of its checkout while one gives no answer
//!   ([`Steps::names_of_git`]). On macOS and Linux a volume that is out leaves the folder above it, and the repository is gone
//!   then, as any other folder there.
//! - A drive, or a volume that is mounted in a folder, may be away in a reading and back before its end. The system says "not
//!   found" of what lies there, by no error of its own, so that may be told as gone until the next reading, a checkout as the
//!   one around it, and a link of a repository as one of the person, which is followed wherever it leads. Of a server that is
//!   away an error tells. Only the search of the ingest, which has none, may find another checkout then.

use std::collections::HashMap;
use std::io;
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicBool, AtomicUsize};
use std::sync::{Arc, Mutex};

use hive_core::clock::Clock;
use hive_core::place::links::Stands;
use hive_core::place::{Folder, Spelling, System};
use hive_core::time::Timestamp;
use hive_registry::file::{Files, Item, MARKS, NotAFile, Stamp, Standing, Whose};
use hive_store::ingest::places::{Resolution, Resolve};

use super::asked::{Answer, Question, Refused, Way, Why};
use super::{WITHIN, lock};
pub(super) use disk::Here;
use disk::{Disk, When};
use known::Came;
pub(super) use known::{End, Known};
pub(super) use way::Tells;
use way::{Asks, Names};

mod disk;
mod known;
mod way;

/// The kinds of errors by which the system answers: what is asked for is not there, may not be read, or is none.
const ANSWERS: [io::ErrorKind; 9] = [
    io::ErrorKind::NotFound,
    io::ErrorKind::PermissionDenied,
    io::ErrorKind::NotADirectory,
    io::ErrorKind::IsADirectory,
    io::ErrorKind::InvalidInput,
    io::ErrorKind::InvalidData,
    io::ErrorKind::InvalidFilename,
    io::ErrorKind::Unsupported,
    io::ErrorKind::FileTooLarge,
];

/// The kinds by which nobody knows, of an error that carries no number of the system.
const NO_ANSWERS: [io::ErrorKind; 13] = [
    io::ErrorKind::TimedOut,
    io::ErrorKind::NotConnected,
    io::ErrorKind::HostUnreachable,
    io::ErrorKind::NetworkUnreachable,
    io::ErrorKind::NetworkDown,
    io::ErrorKind::StaleNetworkFileHandle,
    io::ErrorKind::ConnectionReset,
    io::ErrorKind::ConnectionAborted,
    io::ErrorKind::ConnectionRefused,
    io::ErrorKind::BrokenPipe,
    io::ErrorKind::Interrupted,
    io::ErrorKind::WouldBlock,
    io::ErrorKind::ResourceBusy,
];

/// The errors of Windows that Rust gives as "not found", and that say that the drive (15), the server (53) or the share
/// (67) is not there.
#[cfg(windows)]
const AWAY: [i32; 3] = [15, 53, 67];

/// Whether an error is an answer, or says that nobody knows.
pub(super) fn is_an_answer(error: &io::Error) -> bool {
    if NotAFile::is(error) {
        return true;
    }
    let Some(raw) = error.raw_os_error() else {
        return !NO_ANSWERS.contains(&error.kind());
    };
    #[cfg(windows)]
    if AWAY.contains(&raw) {
        return false;
    }
    #[cfg(unix)]
    if raw == libc::ELOOP {
        return true;
    }
    let _ = raw;
    ANSWERS.contains(&error.kind())
}

/// Whether an error says that nobody answered. One of which no rule here knows anything says neither that nor an answer.
pub(super) fn is_silence(error: &io::Error) -> bool {
    #[cfg(windows)]
    if error.raw_os_error().is_some_and(|raw| AWAY.contains(&raw)) {
        return true;
    }
    NO_ANSWERS.contains(&error.kind())
}

/// Why nobody knows of something that is not there.
pub(super) const NO_WAY: Way = Way::IsNotThere;

/// Why nobody knows where a folder lies that is there, and of which the driver gives no final path. No waiting brings one.
const NAMELESS: &str = "it is there, and its driver gives no final path for it";

/// Why nobody knows what lies behind a link whose end is not there.
pub(super) const NOWHERE: Way = Way::LeadsToNothing;

/// What the files say of a path to which a link leads that is not followed.
const ELSEWHERE: &str = "a link that lies in a repository leads the way to it elsewhere";

/// Whose the node is: what lies there is theirs, also where they keep it as a repository.
#[derive(Clone, Default, Debug)]
pub struct Person {
    /// The homes, of Hive and of the harnesses, each by every path that it has.
    pub homes: Vec<PathBuf>,
    /// Whose the links elsewhere are, as the registry says it (`hive_registry::registry::Registry::whose`).
    pub whose: Whose,
}

/// From whom a path came, which says what may be asked of it.
#[derive(Clone, PartialEq, Eq, Hash, Debug)]
pub(super) enum By {
    /// The person or a harness: the folder of a session, or one that somebody has made canonical.
    Given,
    /// Whoever reads the files of a checkout or of a home.
    Checkout,
    /// A file in this folder.
    File(Folder),
    /// The last link of a repository on the way.
    Linked(Linked),
}

/// A link that is followed on the machine where it stands alone.
#[derive(Clone, PartialEq, Eq, Hash, Debug)]
pub(super) struct Linked {
    /// The folder in which it lies.
    beside: Spelling,
    /// Whether a repository keeps it or the first one before it that was followed so. Of any other nobody knows whose it is.
    is_kept: bool,
    /// The names that nobody may look at and through which the way went before it. It goes through them again.
    closed: Vec<PathBuf>,
}

impl Linked {
    /// One that a repository keeps in the folder `beside`.
    pub(super) fn beside(beside: Spelling) -> Self {
        Self {
            beside,
            is_kept: true,
            closed: Vec::new(),
        }
    }
}

/// The disk of the node.
pub(super) struct World {
    disk: Disk,
    person: Person,
    /// The homes, as they are spelled.
    homes: Vec<Spelling>,
    clock: Arc<dyn Clock>,
}

impl World {
    pub(super) fn new(
        files: Arc<dyn Files>,
        places: Arc<dyn Resolve>,
        person: Person,
        clock: Arc<dyn Clock>,
    ) -> Self {
        let mut world = Self {
            disk: Disk::new(files, places),
            person,
            homes: Vec::new(),
            clock,
        };
        let homes = world.person.homes.iter();
        world.homes = homes.filter_map(|home| world.spelt(home)).collect();
        world
    }

    pub(super) fn system(&self) -> System {
        self.disk.system()
    }

    /// The home in which a path lies.
    pub(super) fn home_of(&self, path: &Path) -> Option<&Path> {
        let mut homes = self.person.homes.iter();
        homes
            .find(|home| path.starts_with(home))
            .map(PathBuf::as_path)
    }

    /// From whom the path of a question came.
    pub(super) fn by(&self, question: &Question) -> By {
        match question {
            Question::Named(_, beside) => By::File(beside.clone()),
            // Whoever walks by himself judged it beside the file. From there on it is asked for beside itself.
            Question::Stands(path) => Folder::new(path).map_or(By::Checkout, By::File),
            Question::Reported(folder) => {
                (folder.file()).map_or(By::Given, |file| By::File(file.clone()))
            }
            Question::Search(search) => {
                (search.beside()).map_or(By::Given, |beside| By::File(beside.clone()))
            }
            Question::Resolve(_) | Question::Canonical(_) => By::Given,
            Question::Items(_)
            | Question::Entries(_)
            | Question::Stamp(_)
            | Question::Standing(_)
            | Question::Read(_)
            | Question::ReadHere(_) => By::Checkout,
        }
    }

    /// A path as it is spelled, where it has a text.
    fn spelt(&self, path: &Path) -> Option<Spelling> {
        let folder = Folder::new(self.joined(path).to_str()?).ok()?;
        Some(Spelling::of(self.system(), &folder))
    }

    /// A path of the walk as the files are asked for it. A test on Windows plays the disk of another system, whose paths
    /// have no drive.
    fn joined(&self, path: &Path) -> PathBuf {
        if cfg!(all(test, windows))
            && self.system() != System::Windows
            && let Some(text) = path.to_str()
        {
            let text = text.replace('\\', "/");
            return text.strip_prefix("C:").unwrap_or(&text).into();
        }
        path.to_owned()
    }

    /// A path as the walk takes it, which on Windows begins with a drive or a share.
    fn whole(&self, path: &Path) -> PathBuf {
        if cfg!(all(test, windows)) && self.system() != System::Windows {
            return Path::new("C:").join(path);
        }
        path.to_owned()
    }
}

/// What stands at a name on a way.
#[derive(Clone, PartialEq, Eq, Debug)]
enum Stood {
    Nothing,
    Link(PathBuf),
    Folder,
    File(Stamp),
    /// The system does not say what stands there.
    Closed(Refused),
}

/// What stands at a path itself.
enum Itself {
    /// This stands there.
    Is(Here, Stood),
    /// The way does not come there, or nothing does.
    Not(End),
}

/// The disk during one reading, with what its walks met.
pub(super) struct Steps<'a> {
    world: &'a World,
    /// Each with the time at which it was asked.
    met: Mutex<HashMap<PathBuf, (Stood, Timestamp)>>,
    /// Whether each question takes so long here that no walk is quick enough ([`Steps::walk`]).
    is_slow: AtomicBool,
    /// How many names were looked at.
    looked: AtomicUsize,
}

impl<'a> Steps<'a> {
    pub(super) fn new(world: &'a World) -> Self {
        Self {
            world,
            met: Mutex::default(),
            is_slow: AtomicBool::new(false),
            looked: AtomicUsize::new(0),
        }
    }

    pub(super) fn system(&self) -> System {
        self.world.system()
    }

    pub(super) fn by(&self, question: &Question) -> By {
        self.world.by(question)
    }

    pub(super) fn now(&self) -> Timestamp {
        self.world.clock.now()
    }

    /// Forgets what was met, so that it is asked anew.
    pub(super) fn forgets(&self) {
        lock(&self.met).clear();
    }

    /// Whether a folder stands there now, by which the system knows what is not in it, and each link on the way to it leads to
    /// something. A volume that went may leave the folder above it, and what lay there is known no more by then.
    pub(super) fn is_there(&self, folder: &Here) -> Result<(), Why> {
        self.stands_by_itself(folder)?;
        for (link, by) in folder.links() {
            self.forgets();
            match self.walk(link, by, None)? {
                // Held twice: where its drive went, a link before it leads nowhere, or the way to the place ends at that
                // drive (`Reading::ends`).
                End::Nothing(_) => return Err(NO_WAY.into()),
                end => end.rests().map(drop)?,
            }
        }
        Ok(())
    }

    /// Whether a folder stands there now, whatever leads to it. A drive that is out has none, and nor has a share whose server
    /// is away. The root of a system without drives stands.
    fn stands_by_itself(&self, folder: &Here) -> Result<(), Why> {
        let at = folder.at();
        if at.parent().is_none() && !has_a_drive(at) {
            return Ok(());
        }
        match self.stands_now(folder, When::Behind)? {
            Stood::Nothing => return Err(NO_WAY.into()),
            Stood::Folder | Stood::File(_) => return Ok(()),
            // A volume that is mounted there, or what a link leads to that the system follows, may be away.
            Stood::Link(_) | Stood::Closed(_) => self.forgets(),
        }
        match self.walk(at, folder.by(), None)? {
            End::At(end, _) => match self
                .asks(&end, When::Behind, |files, at| files.canonical(at))?
            {
                Err(error) if error.kind() != io::ErrorKind::PermissionDenied => Err(NO_WAY.into()),
                _ => Ok(()),
            },
            End::Nothing(_) => Err(NO_WAY.into()),
            // Something is there still, to which this way leads no more.
            end => end.rests().map(drop),
        }
    }

    /// What stands at a path, as the file system of the ingest says it.
    fn as_the_ingest(&self, here: &Here, stood: &Stood, when: When) -> Result<Stands, Why> {
        Ok(match stood {
            Stood::Nothing => Stands::Nothing,
            Stood::Folder => Stands::Folder,
            Stood::Closed(_) => Stands::Other,
            Stood::Link(to) => to
                .to_str()
                .map_or(Stands::Other, |to| Stands::Link(to.to_owned())),
            // A pipe is none, and has no stamp. A file that went a moment ago has none either.
            Stood::File(_) => match self.asks(here, when, |files, at| files.stamp(at))? {
                Ok(Some(_)) => Stands::File,
                _ if self.stands_now(here, when)? == Stood::Nothing => return Err(NO_WAY.into()),
                _ => Stands::Other,
            },
        })
    }

    /// The answer of the disk to a question whose path came from `by`.
    ///
    /// # Errors
    ///
    /// Where it gives none.
    pub(super) fn answers(&self, question: &Question, by: &By) -> Result<Known, Why> {
        Known::of(question, self.comes(question, by)?)
    }

    /// To what a question comes whose path came from `by`.
    fn comes(&self, question: &Question, by: &By) -> Result<Came, Why> {
        let said = |answer| Came::Said(answer, None);
        match question {
            Question::Resolve(folder) | Question::Named(folder, _) => self.resolves(folder, by),
            Question::Reported(folder) => self.resolves(folder.folder(), by),
            // It is made behind the reading (`Reading::ends`), and not here.
            Question::Search(_) => Err("a search is no question of a walk".into()),
            Question::Stands(path) => Ok(match self.itself(Path::new(path), by)? {
                Itself::Not(end) => Came::Ended(end),
                Itself::Is(at, stood) => said(Answer::Stands(self.as_the_ingest(
                    &at,
                    &stood,
                    When::Behind,
                )?)),
            }),
            Question::Standing(path) => Ok(match self.itself(path, by)? {
                Itself::Not(end) => Came::Ended(end),
                Itself::Is(_, stood) => said(standing(stood)),
            }),
            Question::ReadHere(path) => match self.itself(path, by)? {
                Itself::Not(end) => Ok(Came::Ended(end)),
                Itself::Is(at, _) => self.of_the_end(question, (path, by), &at),
            },
            Question::Items(path)
            | Question::Entries(path)
            | Question::Stamp(path)
            | Question::Read(path)
            | Question::Canonical(path) => match self.walk(path, by, None)? {
                End::At(here, _) => self.of_the_end(question, (path, by), &here),
                end => Ok(Came::Ended(end)),
            },
        }
    }

    /// What stands at a path itself, a link too.
    fn itself(&self, path: &Path, by: &By) -> Result<Itself, Why> {
        if !self.is_as_written(path) {
            return Ok(Itself::Not(self.barred(path, by)));
        }
        // A path that ends in no name, as one with a `..`, is no link.
        let (way, name) = match (path.parent(), path.file_name()) {
            (Some(above), Some(name)) => (above, Some(name)),
            _ => (path, None),
        };
        let at = match self.walk_through(way, by)? {
            End::At(here, _) => here,
            end => return Ok(Itself::Not(end)),
        };
        let itself = name.map_or(at.at().to_owned(), |name| at.at().join(name));
        Ok(match self.looks(&itself, at.by())? {
            Some((_, Stood::Nothing)) => Itself::Not(End::Nothing(at)),
            Some((at, stood)) => Itself::Is(at, stood),
            None => Itself::Not(self.barred(&itself, at.by())),
        })
    }

    /// The answer about the end of a walk from `way`.
    fn of_the_end(&self, question: &Question, way: (&Path, &By), here: &Here) -> Result<Came, Why> {
        let given = if matches!(question, Question::ReadHere(_)) {
            let read = |files: &dyn Files, at: &Path| files.read_here(at);
            let bytes = self.asks_itself(here, When::Behind, read)?;
            bytes.map(|bytes| Answer::Bytes(bytes.into()))
        } else {
            self.asks(here, When::Behind, |files, at| match question {
                Question::Items(_) | Question::Entries(_) => files.entries(at).map(Answer::Items),
                Question::Stamp(_) => files.stamp(at).map(Answer::Stamp),
                Question::Read(_) => files.read(at).map(|bytes| Answer::Bytes(bytes.into())),
                _ => files.canonical(at).map(Answer::Path),
            })?
        };
        Ok(match given {
            Ok(Answer::Items(items)) => {
                // The files say the same of a folder that went a moment ago.
                let is_empty = items.is_empty();
                let is_followed = matches!(question, Question::Items(_));
                let (items, is_lost) = if is_followed {
                    self.behind(question, items, here)?
                } else {
                    (items, false)
                };
                let rests = (is_empty || is_lost).then(|| here.clone());
                Came::Said(Answer::Items(items), rests)
            }
            Ok(Answer::Stamp(None)) => self.nothing_at(question, way, Answer::Stamp(None))?,
            Err(error) if is_nothing(&error) => {
                self.nothing_at(question, way, Answer::Refused(Refused::of(&error)))?
            }
            Ok(given) => Came::Said(given, None),
            Err(error) => Came::Said(Answer::Refused(Refused::of(&error)), None),
        })
    }

    /// What is known where the disk says at the end of a walk that nothing is there. It went a moment ago, and where a link led
    /// there that one leads nowhere now. So the way is walked anew, and what is known is what that says. Where something stands
    /// there still, as a folder that has no stamp, or a volume that may be away, that must stand still.
    fn nothing_at(
        &self,
        question: &Question,
        (path, by): (&Path, &By),
        answer: Answer,
    ) -> Result<Came, Why> {
        let anew = Self::new(self.world);
        // Held twice: where nothing stands there a walk through it ends so too. This follows no link that came meanwhile.
        let end = if matches!(question, Question::ReadHere(_)) {
            match anew.itself(path, by)? {
                Itself::Not(end) => end,
                Itself::Is(at, _) => End::At(at, false),
            }
        } else {
            anew.walk(path, by, None)?
        };
        Ok(match end {
            End::At(at, _) => Came::Said(answer, Some(at)),
            end => Came::Ended(end),
        })
    }

    /// The items of a folder, a link as what it leads to, and whether nothing is behind one. That is a file without a stamp.
    fn behind(
        &self,
        question: &Question,
        items: Vec<Item>,
        here: &Here,
    ) -> Result<(Vec<Item>, bool), Why> {
        let mut is_lost = false;
        let mut of_a_link = |item: Item| {
            // No path can be made of a name that is no text.
            let link = here.at().join(&item.name);
            let end = (!item.lossy).then(|| self.walk(&link, here.by(), None));
            let stood = match end.transpose() {
                Ok(Some(End::At(end, _))) => {
                    let looked = self.looks(end.at(), end.by())?;
                    looked.map_or(Stood::Nothing, |(_, stood)| stood)
                }
                Ok(Some(end)) => {
                    Known::of(question, Came::Ended(end))?;
                    Stood::Nothing
                }
                // Nothing is known of what it leads to but that nothing is there now.
                Err(why) if !why.is_behind_a_link() => return Err(why),
                _ => Stood::Nothing,
            };
            is_lost |= stood == Stood::Nothing;
            let stamp = match &stood {
                Stood::File(stamp) => Some(*stamp),
                _ => None,
            };
            Ok(Item {
                link: false,
                folder: stood == Stood::Folder,
                stamp,
                ..item
            })
        };
        let items = items.into_iter();
        let items = items.map(|item| if item.link { of_a_link(item) } else { Ok(item) });
        let items = items.collect::<Result<_, Why>>()?;
        Ok((items, is_lost))
    }

    /// Where a folder of the ingest lies.
    fn resolves(&self, folder: &Folder, by: &By) -> Result<Came, Why> {
        let nothing = |above| Ok(Came::Said(Answer::Resolution(Resolution::default()), above));
        let spelt = Spelling::of(self.system(), folder);
        if !spelt.is_absolute() {
            return nothing(None);
        }
        let way = (Path::new(spelt.text()), by);
        let here = match self.walk(way.0, by, None)? {
            End::At(here, _) => here,
            end => return Ok(Came::Ended(end)),
        };
        if let Some((_, Stood::File(_))) = self.looks(here.at(), here.by())? {
            return nothing(None);
        }
        // The search reads the files of git by itself, and below a distribution of WSL it follows a link of which Windows says
        // nothing. So they are walked to before it does.
        self.names_of_git(&here)?;
        let given = self.resolved(&here)?;
        let came = self.searched(way, &here, given)?;
        // It may have met a share that was away for a moment.
        let again = match &came {
            Came::Without(..) => self.resolved(&here)?,
            Came::Said(Answer::Resolution(given), _) if given.resolved.is_none() => {
                self.resolved(&here)?
            }
            _ => return Ok(came),
        };
        if again.checkout.is_none() && matches!(came, Came::Without(..)) {
            return Ok(came);
        }
        self.searched(way, &here, again)
    }

    /// To what a search of the ingest came. It asks many questions and has no error. So what it found and what it did not is
    /// known where a walk behind it still ends at `here`, and one by the files of git where it found no checkout.
    fn searched(
        &self,
        (path, by): (&Path, &By),
        here: &Here,
        given: Resolution,
    ) -> Result<Came, Why> {
        let anew = Self::new(self.world);
        match anew.walk(path, by, None)? {
            End::At(at, _) if at.at() == here.at() => {}
            End::At(..) => return Err(NO_WAY.into()),
            end => return Ok(Came::Ended(end)),
        }
        let Some(resolved) = &given.resolved else {
            // The files are asked why it gave nothing.
            let _ = anew.final_path(here, When::Behind)?;
            return Ok(Came::Said(Answer::Resolution(given), Some(here.clone())));
        };
        // Another program could be asked in another way for a folder that a file names, by what it resolves to.
        let resolved = Spelling::of(self.system(), resolved);
        if matches!(by, By::File(_)) && !resolved.may_be_asked(&resolved) {
            return Ok(Came::Ended(End::Elsewhere));
        }
        Ok(if given.checkout.is_none() {
            Came::Without(given, anew.names_of_git(here)?)
        } else {
            Came::Said(Answer::Resolution(given), None)
        })
    }

    /// Where the files of git above `here` end by which the ingest finds a checkout: at the folder of the repository, at the
    /// last thing that they name and that is there, or where the walk to the next one ended. Without such files it is `here`.
    ///
    /// # Errors
    ///
    /// Where nobody knows whether what they name is there.
    fn names_of_git(&self, here: &Here) -> Result<End, Why> {
        // Held twice: whoever calls walked there a moment ago. Where that took long, what it met counts anew from here.
        self.ends_at(here)?;
        let marks = Names {
            steps: self,
            asks: Asks::Marks(here.at()),
        };
        let mut top = None;
        for above in here.at().ancestors() {
            match marks.standing(&above.join(MARKS[0])) {
                Err(error) if error.kind() == io::ErrorKind::NotFound => {}
                Err(error) if !is_an_answer(&error) => return Err(Why::of(&error)),
                _ => {
                    top = self.world.spelt(above);
                    break;
                }
            }
        }
        let Some(top) = top else {
            return Ok(End::At(here.clone(), false));
        };
        let mut last = here.clone();
        let mut beside = top.clone();
        let mut file = top.from_here(MARKS[0]);
        // The first file names the folder of the worktree, and one in there the folder that all worktrees have.
        for (starts, next) in [("gitdir: ", Some("commondir")), ("", None)] {
            let Some((named, by)) = file.as_ref().zip(top.folder().ok()) else {
                break;
            };
            let at = match self.walk(Path::new(named.text()), &By::File(by), None)? {
                End::At(at, _) => at,
                end => return Ok(end),
            };
            let line = match self.line_of(&at)? {
                Ok(line) => line,
                // Held twice: what this file named was asked for before, and the last folder must stand still too.
                Err(end) => return Ok(end),
            };
            last = at;
            let line = line.as_deref().and_then(|line| line.strip_prefix(starts));
            let named = line.and_then(|line| beside.from_here(line));
            let Some((named, by)) = named.zip(beside.folder().ok()) else {
                break;
            };
            let at = match self.walk(Path::new(named.text()), &By::File(by), None)? {
                End::At(at, _) => at,
                end => return Ok(end),
            };
            last = at;
            let Some(at) = self.world.spelt(last.at()) else {
                break;
            };
            file = next.and_then(|next| at.from_here(next));
            beside = at;
        }
        // Held twice: the walk came there a moment ago, behind the search.
        Ok(End::At(last, false))
    }

    /// The first line of a file of git, and nothing where it has no text or what stands there is no file.
    ///
    /// # Errors
    ///
    /// The outer one where nobody knows, and the inner one where the way by the files of git ends at this one.
    fn line_of(&self, at: &Here) -> Result<Result<Option<String>, End>, Why> {
        let Some((_, Stood::File(_))) = self.looks(at.at(), at.by())? else {
            return Ok(Ok(None));
        };
        let bytes = match self.asks_itself(at, When::Behind, |files, at| files.read_here(at))? {
            Ok(bytes) => bytes,
            Err(error) if is_nothing(&error) => return Ok(Err(End::Nothing(at.above()))),
            Err(error) => return Ok(Err(End::Refused(Refused::of(&error)))),
        };
        let line = bytes.split(|byte| *byte == b'\n').next();
        let line = line.and_then(|line| std::str::from_utf8(line).ok());
        Ok(Ok(line.map(|line| line.trim_end().to_owned())))
    }
}

/// Whether what was asked at `asked` still counts. Where the clock was set back since, nobody knows how old it is.
fn is_fresh(asked: Timestamp, now: Timestamp) -> bool {
    let within = u64::try_from(WITHIN.as_millis()).unwrap_or(u64::MAX);
    now.since(asked)
        .is_some_and(|gone| gone.as_millis() < within)
}

/// Whether an error says that nothing is there.
fn is_nothing(error: &io::Error) -> bool {
    matches!(
        error.kind(),
        io::ErrorKind::NotFound | io::ErrorKind::NotADirectory
    )
}

/// Whether the disk gave up. An error that is an answer is one.
fn gave_up<T>(given: &io::Result<T>) -> bool {
    given.as_ref().is_err_and(|error| !is_an_answer(error))
}

fn has_a_drive(path: &Path) -> bool {
    matches!(
        path.components().next(),
        Some(std::path::Component::Prefix(_))
    )
}

fn standing(stood: Stood) -> Answer {
    match stood {
        Stood::Link(to) => Answer::Standing(Standing::Link(to)),
        Stood::File(stamp) => Answer::Standing(Standing::File(stamp)),
        Stood::Folder => Answer::Standing(Standing::Folder),
        Stood::Closed(refused) => Answer::Refused(refused),
        Stood::Nothing => Answer::Refused(Refused::of(&io::ErrorKind::NotFound.into())),
    }
}

/// What the files say of a path whose way is not followed.
fn elsewhere() -> Refused {
    Refused::of(&io::Error::other(ELSEWHERE))
}
