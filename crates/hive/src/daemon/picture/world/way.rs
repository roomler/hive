//! The walk to a path, before anything of it is asked.
//!
//! It is that of the registry (`hive_registry::file::walk_to`): each name on the way is asked for by itself, and a link gives
//! its text and is not followed by the system. A link that lies in a repository came with a pull, and every other one is the
//! person's. The registry says which ([`Whose`](hive_registry::file::Whose)), so that both judge a checkout by one rule. What
//! may be followed goes by whom the path came from ([`By`]):
//!
//! | The path is | A link of the person | A link of a repository |
//! |---|---|---|
//! | the folder of a session, or one that somebody has made canonical | is followed wherever it leads | is followed on the machine where it stands |
//! | in a checkout or in a home | is followed wherever it leads | is not followed |
//! | named by a file | as the ingest follows it, beside that file (`hive_core::place::links`) | the same |
//! | one with a name that Windows reads in two ways, whoever gave it | nobody knows where it leads, while the ingest takes one reading of it | the same |
//!
//! A link of a repository is followed in those two rows alone. A session may start in a folder that its repository links to
//! another one of it, as a package of a workspace, and its project is found by where that one lies. And the log says where a
//! folder lies that a file names by the rule of the ingest, so the picture may say nothing else.
//!
//! A pull puts links into repositories, and so has no other machine asked. The person moved their folder where their own
//! link leads. The way to a home, of Hive or of a harness, and what lies in it are the person's, also where they keep it as
//! a repository, but for a checkout below it ([`Person`](super::Person)).
//!
//! - **Behind a link of a repository** each name is held against the folder of that link before it is asked, and so is what is
//!   asked at the end and below it: below `/net` each name is a machine, and a link of the person may lead to one. A link that
//!   is met there counts as one of the repository.
//! - **No link of a repository is left to the system.** Of some links no path of this node can be made, as of one whose text
//!   names a device, or of one on a share that Windows has its server read. The system follows such a link of the person, or
//!   refuses to, and each name behind it is asked for through it. From where the text of a link leads there nobody knows, and
//!   so none is followed.
//! - **A name that the system does not tell of** is passed where no repository keeps its folder, as that of a share through
//!   which one may only go. Whether a repository begins there nobody knows, so a link behind it counts as one of a repository,
//!   but on the way to a home. It may lead back through that name, as the links in a home on such a share do. Below a
//!   distribution of WSL no such name is passed, and nobody knows what lies there: Windows says as little of a link in it.
//! - **A path that is not written whole** is not walked. On Windows so is one with a dot or a blank at the end of a name on the
//!   way, but for one in the form of a canonical path: Windows reads that name in two ways, and a link may bear the other.
//!
//! Where a walk ends at a link of a repository or at a name of a file, by this rule, it is known that the way leads elsewhere.
//! Wherever else it does not go on and the system might, nobody knows what lies there ([`End::Unseen`], `world/known.rs`): behind
//! a link whose text nobody reads, at a link of which nobody knows whether a repository keeps it, at a name in a repository
//! that nobody may look at, and at one that Windows reads in two ways. Whether a repository keeps a link is known where the
//! link still stands as it did once the marks were asked for, as on a drive that went no mark is there either.
//!
//! What a walk met is kept for one reading of one place, and counts for [`WITHIN`]: a walk before each question alone would
//! make a pass about twice as long. A link that somebody puts there within that time, or while a question is out, is followed
//! by the questions of that reading, as a scan of the disk itself follows it. A way that takes longer is walked again, until it
//! ends where it ended before, and what comes during that walk is followed too.
//!
//! What the registry does not see is not seen here either (`hive_registry::file`): a repository that no mark tells, one that
//! holds the end of a link which the system follows, a drive of Windows whose letter names a share, that a link to a whole
//! volume is none that was mounted, and that a link on a mounted volume goes by the top of that volume.

use std::cell::{Cell, RefCell};
use std::io;
use std::path::{Component, Path, PathBuf, Prefix};
use std::sync::atomic::Ordering;
use std::sync::{Mutex, PoisonError};

use hive_core::place::links::{Stands, Way as Named};
use hive_core::place::{Folder, Spelling, System};
use hive_registry::file::{End as Ended, Files, Item, Met, Says, Stamp, Standing, What, walk_to};

use super::super::asked::{Refused, Why};
use super::super::lock;
use super::disk::{Here, When};
use super::{By, End, Linked, NO_WAY, NOWHERE, Steps, Stood, has_a_drive, is_an_answer, is_fresh};

/// Why a link is not followed whose text leads to where no answer comes from.
const DEAD: &str = "nothing answers where the link leads";

/// Why nobody knows where a way leads whose names come one by one, and other ones each time.
pub(super) const TOO_SLOW: &str = "the way to it changes, and its names come too slowly";

/// Why nobody knows where a path leads that has another reading, or of which no walk is made.
pub(super) const TWICE: &str = "a name on the way to it may be read in another way";

/// Why nobody knows what lies behind a link whose text another machine or the system reads.
const UNREAD: &str = "it lies behind a link whose text nobody can read";

/// Why nobody knows where a link leads.
pub(super) const WHOSE: &str = "nobody can see whether a repository keeps a link on the way to it";

/// Why nobody knows what lies below a name.
const CLOSED: &str = "nobody may look at a name on the way to it, which a repository may keep";

/// How many times a way is walked that takes longer than an answer counts.
const MOST_WALKS: usize = 3;

/// Who hears where a link leads before anything there is asked, and says whether that may be asked now.
pub(in super::super) type Tells<'a> = &'a (dyn Fn(&Path) -> bool + Sync);

impl Steps<'_> {
    /// Where the path leads that came from `by`. `tells` hears of each link that is followed.
    ///
    /// # Errors
    ///
    /// Where nobody knows, since no answer came on the way or a link leads to nothing.
    pub(in super::super) fn walk(
        &self,
        path: &Path,
        by: &By,
        tells: Option<Tells<'_>>,
    ) -> Result<End, Why> {
        self.walks(path, by, tells, false)
    }

    /// The same to a folder through which the way goes on. So it may be one at which nobody may look, where such a name is
    /// passed.
    pub(super) fn walk_through(&self, path: &Path, by: &By) -> Result<End, Why> {
        self.walks(path, by, None, true)
    }

    fn walks(
        &self,
        path: &Path,
        by: &By,
        tells: Option<Tells<'_>>,
        goes_on: bool,
    ) -> Result<End, Why> {
        if !self.is_as_written(path) {
            return Ok(self.barred(path, by));
        }
        let was_slow = self.is_slow.load(Ordering::SeqCst);
        let mut before = None;
        for _ in 0..MOST_WALKS {
            let began = self.now();
            let end = match by {
                By::File(beside) => self.walk_beside(path, beside, tells),
                _ => self.walk_once(path, by, tells, goes_on),
            };
            let is_quick = is_fresh(began, self.now());
            if is_quick {
                self.is_slow.store(was_slow, Ordering::SeqCst);
            }
            // Where it ends so late where it ended before, each question here takes long, and those that follow do too.
            if is_quick || was_slow || end.is_ok() && before.as_ref() == Some(&end) {
                return end;
            }
            // It begins anew, and goes to its end from now on however long that takes.
            self.forgets();
            self.is_slow.store(true, Ordering::SeqCst);
            before = Some(end);
        }
        self.is_slow.store(was_slow, Ordering::SeqCst);
        before
            .and_then(Result::err)
            .map_or_else(|| Err(TOO_SLOW.into()), Err)
    }

    fn walk_once(
        &self,
        path: &Path,
        by: &By,
        tells: Option<Tells<'_>>,
        goes_on: bool,
    ) -> Result<End, Why> {
        let path = self.world.whole(path);
        if !is_whole(&path) {
            return Ok(End::Unseen(TWICE));
        }
        let mut is_led = false;
        let mut lost = None;
        let closed = match by {
            By::Linked(link) => link.closed.clone(),
            By::Given | By::Checkout | By::File(_) => Vec::new(),
        };
        let went = Mutex::new(Went {
            by: by.clone(),
            left: Vec::new(),
            closed,
            links: Vec::new(),
        });
        let names = Names {
            steps: self,
            asks: Asks::Walk(&went),
        };
        let ended = walk_to(&names, &path, &mut |met: Met<'_>| {
            let goes_on = self.follows(&met, &went);
            if let (Ok(()), What::Text(text)) = (&goes_on, &met.what) {
                is_led = true;
                let to = self.leads_to(met.folder, text);
                if tells.is_some_and(|tells| to.is_some_and(|to| !tells(Path::new(to.text())))) {
                    lost = Some(Why::from(DEAD));
                    return Says::Stop;
                }
            }
            match (goes_on, met.what) {
                (_, What::Refused(error)) if !is_an_answer(&error) || is_barred(&error) => {
                    Says::Unknown(error)
                }
                (Ok(()), _) => Says::Follow,
                (Err(error), _) => Says::Unknown(error),
            }
        });
        if let Some(why) = lost {
            return Err(why);
        }
        let ended = match ended {
            Ended::Unknown { at, error } if goes_on && is_refused(&error) => {
                let met = Met {
                    link: &at,
                    folder: at.parent().unwrap_or(&at),
                    what: What::Refused(error),
                };
                match self.follows(&met, &went) {
                    Ok(()) => Ended::Lies {
                        at,
                        stands: None,
                        unseen: None,
                    },
                    Err(error) => Ended::Unknown { at, error },
                }
            }
            ended => ended,
        };
        let went = went.into_inner();
        let went = went.unwrap_or_else(PoisonError::into_inner);
        let Went {
            by, left, links, ..
        } = went;
        let ends = |at: &Path, ends: &dyn Fn(Here) -> End| {
            let at = self.world.joined(at);
            let here = self.built(&at, &by, &links);
            Ok(here.map_or_else(|| self.barred(&at, &by), ends))
        };
        match ended {
            Ended::Lies { at, .. } => ends(&at, &|at| End::At(at, is_led)),
            // Nobody knows what its drive holds, which may be away.
            Ended::Nothing { led: true, .. } => Err(NOWHERE.into()),
            Ended::Nothing { at, .. } => ends(&at, &|at| End::Nothing(at.above())),
            Ended::Stopped(_) => Err(DEAD.into()),
            Ended::Unknown { at, error } => Ok(match end_of(&error)? {
                // Behind a link of the person it may be one that the system does not read there. A link that leads round is
                // refused itself, and lies behind none.
                End::Refused(_) if left.iter().any(|one| *one != at && at.starts_with(one)) => {
                    End::Unseen(UNREAD)
                }
                end => end,
            }),
        }
    }

    /// Goes on over what a walk met (the module doc), and notes it.
    ///
    /// # Errors
    ///
    /// Where the walk ends there: how it does ([`end_of`]).
    fn follows(&self, met: &Met<'_>, went: &Mutex<Went>) -> io::Result<()> {
        let Went {
            by, left, closed, ..
        } = lock(went).clone();
        let is_behind = |one: &PathBuf| met.folder.starts_with(one);
        let What::Text(text) = met.what else {
            // The way went through it before, and by nobody's link.
            if closed.iter().any(|one| self.is_one(one, met.link)) {
                return Ok(());
            }
            if matches!(by, By::Linked(_)) || self.keeps(met, false)? != Keeps::Person {
                return Err(ends_as(End::Unseen(CLOSED)));
            }
            lock(went).closed.push(met.link.to_owned());
            return Ok(());
        };
        // Nobody knows from where the text of a link leads there, nor by which path its folder is known elsewhere.
        if left.iter().any(is_behind) {
            return Err(ends_as(End::Unseen(UNREAD)));
        }
        let keeps = match &by {
            By::Linked(link) if link.is_kept => Keeps::Repository,
            By::Linked(_) => Keeps::Unseen,
            _ => self.keeps(met, closed.iter().any(is_behind))?,
        };
        let link = (self.world.joined(met.link), by.clone());
        if keeps == Keeps::Person {
            let mut went = lock(went);
            went.left.push(met.link.to_owned());
            went.links.push(link);
            return Ok(());
        }
        let ends = || {
            ends_as(match keeps {
                Keeps::Repository => End::Elsewhere,
                _ => End::Unseen(WHOSE),
            })
        };
        let to = match by {
            By::Given | By::Linked(_) => self.leads_to(met.folder, text),
            By::Checkout | By::File(_) => None,
        };
        let (to, beside) = (to.zip(self.world.spelt(met.folder))).ok_or_else(ends)?;
        let by = By::Linked(Linked {
            is_kept: keeps == Keeps::Repository,
            closed,
            ..Linked::beside(beside)
        });
        if !self.may_be_asked(Path::new(to.text()), &by) {
            return Err(ends());
        }
        let mut went = lock(went);
        went.by = by;
        went.links.push(link);
        Ok(())
    }

    /// Whether two paths are names of one thing.
    fn is_one(&self, one: &Path, other: &Path) -> bool {
        let [one, other] = [one, other].map(|path| self.world.spelt(path));
        one.zip(other)
            .is_some_and(|(one, other)| one.key() == other.key())
    }

    /// Who keeps what a walk met. Where it `is_hidden` a repository may begin above it that nobody can see.
    ///
    /// # Errors
    ///
    /// Where no answer came.
    fn keeps(&self, met: &Met<'_>, is_hidden: bool) -> io::Result<Keeps> {
        let (link, folder) = (self.world.spelt(met.link), self.world.spelt(met.folder));
        let homes = &self.world.homes;
        // The person says where their home is.
        if link.is_some_and(|link| homes.iter().any(|home| home.is_within(&link))) {
            return Ok(Keeps::Person);
        }
        let is_a_home = |top: &Path| {
            let top = self.world.spelt(top);
            let is_within = |home: &Spelling| {
                folder.as_ref().is_some_and(|one| one.is_within(home))
                    && top.as_ref().is_some_and(|top| home.is_within(top))
            };
            homes.iter().any(is_within)
        };
        let marks = Names {
            steps: self,
            asks: Asks::Marks(met.folder),
        };
        let of_nobody = if is_hidden {
            Keeps::Unseen
        } else {
            Keeps::Person
        };
        let looked = self.looked.load(Ordering::SeqCst);
        let keeper = self.world.person.whose.keeper(&marks, met.folder);
        if keeper.is_ok() && self.looked.load(Ordering::SeqCst) != looked {
            self.stands_as_met(met)?;
        }
        match (keeper, &met.what) {
            (Ok(None), _) => Ok(of_nobody),
            (Ok(Some(top)), _) if is_a_home(&top) => Ok(of_nobody),
            (Ok(Some(_)), _) => Ok(Keeps::Repository),
            // Who may not look at the mark of a repository may not look at the folder either.
            (Err(error), What::Refused(_)) if is_refused(&error) => Ok(Keeps::Person),
            (Err(error), _) if is_an_answer(&error) => Ok(Keeps::Unseen),
            (Err(error), _) => Err(error),
        }
    }

    /// Holds that what a walk met stands there as it did, where the marks above it were asked for since. What lay on a drive or
    /// a volume that went has no mark either, and a volume leaves an empty folder.
    fn stands_as_met(&self, met: &Met<'_>) -> io::Result<()> {
        match (&met.what, self.stands_there(met.link)?) {
            (What::Text(text), Stood::Link(to)) if to == *text => Ok(()),
            // Held twice: a walk that finds nothing below a name that it passed asks for that one too (`walk_to`).
            (What::Refused(_), Stood::Closed(_)) => Ok(()),
            _ => Err(gave_up(NO_WAY.into())),
        }
    }

    /// What stands now where a walk came.
    fn stands_there(&self, at: &Path) -> io::Result<Stood> {
        let at = self.world.joined(at);
        let here = self.built(&at, &By::Given, &[]);
        let here = here.ok_or_else(|| ends_as(self.barred(&at, &By::Given)))?;
        self.stands_now(&here, When::Within).map_err(gave_up)
    }

    /// Where a link in `folder` leads by its text, where that is a path of this node that the walk reads too. It reads none by the
    /// name of a device or of a volume, nor one with a `/` in the form of a canonical path, by which Windows opens nothing. And
    /// the server of a share reads one there that does not begin at its own folder.
    fn leads_to(&self, folder: &Path, text: &Path) -> Option<Spelling> {
        let is_from_here = !text.has_root() && !has_a_drive(text);
        let text = text.to_str()?;
        let as_it_is = (text.strip_prefix(r"\\?\")).or_else(|| text.strip_prefix(r"\??\"));
        let is_a_path = match as_it_is.filter(|_| self.system() == System::Windows) {
            Some(below) => !below.contains('/') && is_whole(Path::new(&format!(r"\\?\{below}"))),
            None => !is_of_a_device(Path::new(text)),
        };
        let is_read = is_a_path && (is_from_here || !is_on_a_share(folder));
        self.world
            .spelt(folder)?
            .from_here(is_read.then_some(text)?)
    }

    /// The walk of the ingest to a path that a file in `beside` names, over the same steps.
    fn walk_beside(
        &self,
        path: &Path,
        beside: &Folder,
        tells: Option<Tells<'_>>,
    ) -> Result<End, Why> {
        let system = self.system();
        let by = By::File(beside.clone());
        let Some(path) = self.world.spelt(path) else {
            return Ok(self.barred(path, &by));
        };
        let beside = Spelling::of(system, beside);
        let lost = Cell::new(None);
        // How the walk ends where it may not ask for a name.
        let barred = Cell::new(None);
        // What was asked last, and whether nothing stands there.
        let last = RefCell::new((PathBuf::new(), false));
        let links = RefCell::new(Vec::new());
        let ways = RefCell::new(Vec::new());
        let named = path.way(&beside, &|at| {
            let is_lost = |why: Why| {
                lost.set(Some(why));
                Stands::Other
            };
            let (name, stood) = match self.looks(Path::new(at), &by) {
                Ok(Some(looked)) => looked,
                Ok(None) => {
                    barred.set(Some(self.barred(Path::new(at), &by)));
                    return Stands::Other;
                }
                Err(why) => return is_lost(why),
            };
            let to = match (&stood, name.at().parent()) {
                (Stood::Link(to), Some(folder)) => {
                    let folder = self.world.spelt(folder);
                    folder
                        .zip(to.to_str())
                        .and_then(|(folder, to)| folder.from_here(to))
                }
                _ => None,
            };
            last.replace((name.at().to_owned(), stood == Stood::Nothing));
            if let Some(to) = to.filter(|to| self.may_be_asked(Path::new(to.text()), &by)) {
                if tells.is_some_and(|tells| !tells(Path::new(to.text()))) {
                    return is_lost(DEAD.into());
                }
                links.borrow_mut().push(to);
                ways.borrow_mut().push((name.at().to_owned(), by.clone()));
            }
            self.as_the_ingest(&name, &stood, When::Within)
                .unwrap_or_else(is_lost)
        });
        if let Some(why) = lost.take() {
            return Err(why);
        }
        let (links, ways, (last, is_nothing)) = (links.take(), ways.take(), last.take());
        let ends = |at: &Path, ends: &dyn Fn(Here) -> End| {
            let here = self.built(at, &by, &ways);
            here.map_or_else(|| self.barred(at, &by), ends)
        };
        Ok(match named {
            Named::To(at, _) => ends(Path::new(at.text()), &|at| End::At(at, !links.is_empty())),
            Named::Nothing => {
                let gone = self.world.spelt(&last).filter(|_| is_nothing);
                let is_lost = |to: &Spelling| gone.as_ref().is_some_and(|gone| to.is_within(gone));
                if links.iter().any(is_lost) {
                    return Err(NOWHERE.into());
                }
                ends(&last, &|at| End::Nothing(at.above()))
            }
            Named::Elsewhere => barred.take().unwrap_or(End::Elsewhere),
        })
    }
}

/// Who keeps the folder in which something lies.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
enum Keeps {
    Person,
    Repository,
    /// Nobody can see whether a repository does.
    Unseen,
}

/// An end of a walk as an error, by which the walk of the registry hears of it.
#[derive(Debug)]
struct Ends(End);

impl std::fmt::Display for Ends {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        write!(f, "the walk ends here: {:?}", self.0)
    }
}

impl std::error::Error for Ends {}

fn ends_as(end: End) -> io::Error {
    io::Error::other(Ends(end))
}

/// Whether an error says that nobody may look.
fn is_refused(error: &io::Error) -> bool {
    error.kind() == io::ErrorKind::PermissionDenied
}

fn is_barred(error: &io::Error) -> bool {
    error.get_ref().is_some_and(|error| error.is::<Ends>())
}

/// The end of a walk that stopped with this error.
///
/// # Errors
///
/// Where the error is that no answer came.
fn end_of(error: &io::Error) -> Result<End, Why> {
    let end = error.get_ref().and_then(|error| error.downcast_ref());
    match end {
        Some(Ends(end)) => Ok(end.clone()),
        None if is_an_answer(error) => Ok(End::Refused(Refused::of(error))),
        None => Err(error.to_string().into()),
    }
}

/// What a walk went through.
#[derive(Clone)]
pub(super) struct Went {
    /// From whom the path comes that is left.
    by: By,
    /// The links of the person on it. The system follows one of which no walk reads the text.
    left: Vec<PathBuf>,
    /// The names on it that the system says nothing of.
    closed: Vec<PathBuf>,
    /// The links that were followed.
    links: Vec<(PathBuf, By)>,
}

/// The names on a way, and the marks of the repositories that keep them, as the walk of the registry asks for them.
pub(super) struct Names<'a> {
    pub(super) steps: &'a Steps<'a>,
    pub(super) asks: Asks<'a>,
}

/// Who asks for names.
#[derive(Clone, Copy)]
pub(super) enum Asks<'a> {
    /// A walk, which went through this so far.
    Walk(&'a Mutex<Went>),
    /// The search for the repository that keeps this folder, to which a walk came.
    Marks(&'a Path),
    /// The walk to the folder of the person, who says where that is, and to one that is held against it.
    Person,
}

impl Files for Names<'_> {
    fn standing(&self, path: &Path) -> io::Result<Standing> {
        let at = self.steps.world.joined(path);
        let by = match self.asks {
            Asks::Walk(went) => lock(went).by.clone(),
            // Below an automounted folder every name is a machine, a mark too. A walk came to the folder itself, also where
            // its text would name something else.
            Asks::Marks(_) => {
                let folder = at.parent().and_then(|at| self.steps.world.spelt(at));
                let is_one = |folder: &Spelling| folder.may_be_asked(folder);
                let folder = folder.filter(is_one).map(Linked::beside);
                folder.map_or(By::Given, By::Linked)
            }
            Asks::Person => By::Given,
        };
        match self.steps.looks(&at, &by).map_err(gave_up)? {
            None if matches!(self.asks, Asks::Marks(_)) => Err(io::ErrorKind::NotFound.into()),
            None => Err(ends_as(self.steps.barred(&at, &by))),
            Some((_, Stood::Nothing)) => Err(io::ErrorKind::NotFound.into()),
            Some((_, Stood::Link(to))) => Ok(Standing::Link(to)),
            Some((_, Stood::File(stamp))) => Ok(Standing::File(stamp)),
            Some((_, Stood::Folder)) => Ok(Standing::Folder),
            Some((_, Stood::Closed(refused))) => Err(refused.error()),
        }
    }

    fn items(&self, _: &Path) -> io::Result<Vec<Item>> {
        Err(io::ErrorKind::Unsupported.into())
    }

    fn stamp(&self, _: &Path) -> io::Result<Option<Stamp>> {
        Err(io::ErrorKind::Unsupported.into())
    }

    fn read(&self, _: &Path) -> io::Result<Vec<u8>> {
        Err(io::ErrorKind::Unsupported.into())
    }

    /// It is asked of the folder of the person and of the one that a mark lies in, to hold them against each other, and of what
    /// a walk passed that may be away. The first alone is walked to here, by the rule that the person says where it is.
    fn canonical(&self, path: &Path) -> io::Result<PathBuf> {
        let world = self.steps.world;
        let canonical = |at: &Path| {
            let at = world.joined(at);
            let here = self.steps.built(&at, &By::Given, &[]);
            let here = here.ok_or_else(|| ends_as(self.steps.barred(&at, &By::Given)))?;
            let given = self
                .steps
                .asks(&here, When::Within, |files, at| files.canonical(at));
            given.map_err(gave_up)?
        };
        // A walk came through what it passed and through the folder that a mark lies in. A link that stands there by now is
        // none of the person's.
        let is_on_the_way = match self.asks {
            Asks::Walk(_) => true,
            Asks::Marks(folder) => folder.starts_with(path),
            Asks::Person => false,
        };
        if is_on_the_way {
            return canonical(path);
        }
        let names = Self {
            asks: Asks::Person,
            ..*self
        };
        let ended = walk_to(
            &names,
            &world.whole(path),
            &mut |met: Met<'_>| match met.what {
                What::Refused(error) if !is_an_answer(&error) => Says::Unknown(error),
                _ => Says::Follow,
            },
        );
        match ended {
            Ended::Lies { at, .. } => canonical(&at),
            Ended::Nothing { at, led: false } => {
                // A drive that went has no such folder either.
                match self.steps.stands_there(at.parent().unwrap_or(&at))? {
                    Stood::Nothing => Err(gave_up(NO_WAY.into())),
                    _ => Err(io::ErrorKind::NotFound.into()),
                }
            }
            Ended::Nothing { .. } | Ended::Stopped(_) => Err(gave_up(NOWHERE.into())),
            Ended::Unknown { error, .. } => Err(error),
        }
    }
}

/// An error for the walk of the registry by which nobody knows.
fn gave_up(why: Why) -> io::Error {
    io::Error::new(io::ErrorKind::TimedOut, why.to_string())
}

/// Whether the walk of the registry takes a path: it is written whole, and begins at a drive or a share where there are such.
fn is_whole(path: &Path) -> bool {
    path.is_absolute() && !is_of_a_device(path)
}

/// Whether a path of Windows is that of a device, or of a volume by its own name.
fn is_of_a_device(path: &Path) -> bool {
    let Some(Component::Prefix(prefix)) = path.components().next() else {
        return false;
    };
    matches!(prefix.kind(), Prefix::DeviceNS(_) | Prefix::Verbatim(_))
}

/// Whether a path lies on a share of Windows.
fn is_on_a_share(path: &Path) -> bool {
    let Some(Component::Prefix(prefix)) = path.components().next() else {
        return false;
    };
    matches!(prefix.kind(), Prefix::UNC(..) | Prefix::VerbatimUNC(..))
}
