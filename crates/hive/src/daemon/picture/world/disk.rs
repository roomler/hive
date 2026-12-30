//! What is asked of the disk, and by which path. This file holds the files and the places of the node, and nothing else does.
//!
//! **A question goes out only with a path that a walk built**, name by name, each looked at by it: a [`Here`]. None is made
//! but here, of a path whose every name was asked for by itself, and never of the text that somebody gave, that a file names
//! or that a link leads to. A name is looked at where the folder above it was, and where it may be ([`Steps::may_be_asked`]).
//!
//! **It goes out in the form that the system reads as it is written**, on Windows that of a canonical path. In the plain form
//! Windows drops a dot and a blank at the end of a name, or opens a device, so that the walk and the question might mean two
//! things. A path with such a name is refused where a walk begins ([`Steps::is_as_written`]), but for one that came in the
//! form of a canonical path.
//!
//! **What was looked at counts for [`WITHIN`]**. The way to a path is walked again before each question about it, which asks the
//! disk for nothing that still counts, and a walk that meets a name so late begins anew ([`Steps::walk`]). So a link that
//! somebody puts there within that time, or while a question is out, is followed by the questions of that reading, as a scan
//! of the disk itself follows it, and one that is older is seen. Where each question takes as long as that, no walk is quick
//! enough: then what comes meanwhile is followed.
//!
//! The ingest alone is asked by a text ([`Steps::resolved`]), as its search for a checkout is its own and makes its own texts,
//! each beside the file that names it. For the folder that a session reports, and for no other, it is asked so also where no
//! walk ends ([`Steps::searched_by_its_text`]): of a name that nobody may look at, or a link that nobody reads, only the system
//! says where it leads. What it says of a folder that is there counts as well where its driver gives no final path, or where a
//! file of git in it leads to nothing or does not read, as on a broken disk.
//!
//! The folder that a session has in its transcript is one of those, and no other path in that file is. The ingest asks for it
//! beside the file, and also where the system gave up on the way, as for a worktree whose repository lies on a share that is
//! away. It asks so today for each line of a transcript, so nobody is asked who was not asked before.
//!
//! A search ([`Search`](super::super::tape::Search)) is asked by its own texts as well ([`Steps::disk`]), since it is that of
//! the scan, by whose rules it asks. It is made for a folder that is asked for here before it.

use std::ffi::OsStr;
use std::io;
use std::path::{Component, Path, PathBuf, Prefix};
use std::sync::Arc;
use std::sync::atomic::Ordering;

use hive_core::place::{Folder, Spelling, System};
use hive_core::time::Timestamp;
use hive_registry::file::{Files, MARKS, Standing};
use hive_store::ingest::places::{Resolution, Resolve};

use super::super::asked::{Refused, Reported, Why};
use super::super::lock;
use super::way::{TOO_SLOW, TWICE, WHOSE};
use super::{
    By, End, Linked, NAMELESS, NO_WAY, Steps, Stood, gave_up, is_an_answer, is_fresh, is_nothing,
    is_silence,
};

/// The names of the server by which Windows reads a distribution of WSL.
const WSL: [&str; 2] = ["wsl.localhost", "wsl$"];

/// The files and the places of the node.
pub(super) struct Disk {
    files: Arc<dyn Files>,
    places: Arc<dyn Resolve>,
}

impl Disk {
    pub(super) fn new(files: Arc<dyn Files>, places: Arc<dyn Resolve>) -> Self {
        Self { files, places }
    }

    pub(super) fn system(&self) -> System {
        self.places.system()
    }
}

/// A path that a walk built (the module doc), with from whom it came, which is so for all that is asked below it.
#[derive(Clone, PartialEq, Eq, Hash, Debug)]
pub(in super::super) struct Here {
    at: PathBuf,
    by: By,
    /// The links by which the way leads there, each with from whom its path came.
    links: Vec<(PathBuf, By)>,
}

impl Here {
    pub(in super::super) fn at(&self) -> &Path {
        &self.at
    }

    pub(super) fn by(&self) -> &By {
        &self.by
    }

    pub(super) fn links(&self) -> &[(PathBuf, By)] {
        &self.links
    }

    /// The folder above it, which the walk looked at before.
    pub(super) fn above(&self) -> Self {
        Self {
            at: self.at.parent().unwrap_or(&self.at).to_owned(),
            ..self.clone()
        }
    }
}

/// When a question goes out.
#[derive(Clone, Copy)]
pub(super) enum When {
    /// In the middle of the walk that built the path. That walk begins anew where it is too slow.
    Within,
    /// Behind it. The way is walked again.
    Behind,
}

impl Steps<'_> {
    /// Looks at a name on the way of a path that came from `by`, asked once while it counts. Nothing where it may not be
    /// asked for.
    ///
    /// # Errors
    ///
    /// Where no answer came, or the folder above it was looked at too long ago or never.
    pub(super) fn looks(&self, at: &Path, by: &By) -> Result<Option<(Here, Stood)>, Why> {
        let Some(asked) = self.form(at).filter(|_| self.may_be_asked(at, by)) else {
            return Ok(None);
        };
        let looked = |stood| {
            let (at, by, links) = (at.to_owned(), by.clone(), Vec::new());
            Ok(Some((Here { at, by, links }, stood)))
        };
        let now = self.now();
        if let Some((stood, asked)) = lock(&self.met).get(at)
            && is_fresh(*asked, now)
        {
            return looked(stood.clone());
        }
        if let Some(above) = at.parent()
            && !self.was_met(above, now)
        {
            // A walk goes name by name. What it never looked at is a part of a name for it, and a name for the path.
            let is_late = lock(&self.met).contains_key(above);
            return Err(if is_late {
                TOO_SLOW.into()
            } else {
                Why::unjudged(TWICE)
            });
        }
        self.looked.fetch_add(1, Ordering::SeqCst);
        let stands = || self.world.disk.files.standing(&asked);
        let mut given = stands();
        if gave_up(&given) && is_fresh(now, self.now()) {
            given = stands();
        }
        let stood = self.stood(at, given)?;
        lock(&self.met).insert(at.to_owned(), (stood.clone(), now));
        looked(stood)
    }

    /// The end of a walk of `by` over `links`, where it looked at each name of `at` and may ask for it.
    pub(in super::super) fn built(
        &self,
        at: &Path,
        by: &By,
        links: &[(PathBuf, By)],
    ) -> Option<Here> {
        let was_met = at.parent().is_none() || lock(&self.met).contains_key(at);
        let is_right = was_met && self.form(at).is_some() && self.may_be_asked(at, by);
        is_right.then(|| Here {
            at: at.to_owned(),
            by: by.clone(),
            links: links.to_vec(),
        })
    }

    /// How a walk of `by` ends at a path that is not asked for: it is elsewhere where the rule says so, and else nobody knows.
    pub(super) fn barred(&self, at: &Path, by: &By) -> End {
        if self.may_be_asked(at, by) {
            return End::Unseen(TWICE);
        }
        match by {
            By::Linked(Linked { is_kept: false, .. }) => End::Unseen(WHOSE),
            _ => End::Elsewhere,
        }
    }

    /// Asks the files for a path that a walk built, once more at once where they give up.
    ///
    /// # Errors
    ///
    /// Where they gave up both times, or the way there is another one by now.
    pub(super) fn asks<T>(
        &self,
        here: &Here,
        when: When,
        ask: impl Fn(&dyn Files, &Path) -> io::Result<T>,
    ) -> Result<io::Result<T>, Why> {
        self.asks_behind(here, here, when, ask)
    }

    /// The same for a question that follows no link at the path itself, so that one may stand there.
    pub(super) fn asks_itself<T>(
        &self,
        here: &Here,
        when: When,
        ask: impl Fn(&dyn Files, &Path) -> io::Result<T>,
    ) -> Result<io::Result<T>, Why> {
        self.asks_behind(here, &here.above(), when, ask)
    }

    /// Asks for a path to which no link leads from `way` on.
    fn asks_behind<T>(
        &self,
        here: &Here,
        way: &Here,
        when: When,
        ask: impl Fn(&dyn Files, &Path) -> io::Result<T>,
    ) -> Result<io::Result<T>, Why> {
        let at = self.form(&here.at).ok_or(NO_WAY)?;
        let once = || {
            match when {
                When::Behind if self.is_slow.load(Ordering::SeqCst) => {}
                When::Behind if way == here => self.ends_at(way)?,
                When::Behind => self.goes_through(way)?,
                When::Within if self.was_met(&way.at, self.now()) => {}
                When::Within => return Err(TOO_SLOW.into()),
            }
            Ok::<_, Why>(ask(&*self.world.disk.files, &at))
        };
        let mut given = once()?;
        if gave_up(&given) {
            given = once()?;
        }
        match given {
            Err(error) if !is_an_answer(&error) => Err(Why::of(&error)),
            given => Ok(given),
        }
    }

    /// Where the system says that something lies. An error of which no rule knows anything is an answer of the driver, which gives
    /// no final path for what is there, and nobody can judge by it. A folder that went meanwhile is none of these: the end of a
    /// reading walks there again.
    ///
    /// # Errors
    ///
    /// Where nobody knows, or nobody can judge.
    pub(super) fn final_path(&self, here: &Here, when: When) -> Result<io::Result<PathBuf>, Why> {
        let given = self.asks(here, when, |files, at| files.canonical(at));
        given.map_err(|why| {
            if why.is_unruled() {
                Why::unjudged(NAMELESS)
            } else {
                why
            }
        })
    }

    /// What stands there now, whatever was met before.
    ///
    /// # Errors
    ///
    /// Where nobody knows.
    pub(super) fn stands_now(&self, here: &Here, when: When) -> Result<Stood, Why> {
        let given = self.asks_itself(here, when, |files, at| files.standing(at))?;
        self.stood(&here.at, given)
    }

    /// Where the ingest says that a folder lies, and in which checkout.
    ///
    /// # Errors
    ///
    /// Where a text of it names something else, or the way there is another one by now.
    pub(super) fn resolved(&self, here: &Here) -> Result<Resolution, Why> {
        let spelt = self.world.spelt(&here.at);
        let is_one = |text: &Spelling| self.form(Path::new(text.text())).is_some();
        let folder = spelt.filter(is_one).and_then(|at| at.folder().ok());
        let folder = folder.ok_or_else(|| Why::unjudged(TWICE))?;
        // It asks for another text of the folder, where a drive is seen through WSL. That one is walked to as well, and a
        // link on it leads elsewhere.
        let may = |other: &Folder| {
            let led = self.walk(Path::new(other.as_str()), &here.by, None);
            matches!(led, Ok(End::At(_, false)))
        };
        if !self.is_slow.load(Ordering::SeqCst) {
            self.ends_at(here)?;
        }
        Ok(self.world.disk.places.resolve_where(&folder, &may))
    }

    /// The files and the places themselves, for a search, which judges by itself for what it asks (the module doc).
    pub(in super::super) fn disk(&self) -> (&dyn Files, &dyn Resolve) {
        let Disk { files, places } = &self.world.disk;
        (&**files, &**places)
    }

    /// Where the search of the ingest finds a folder that a session reports, whatever lies on the way there, once `why` nobody
    /// knows it by a walk. It is not made where no answer came, but for a folder out of a transcript of which the system gave up
    /// something ([`Reported`]). It has no error, so where it finds nothing the files are asked
    /// why. Where the disk gives up between the folder and its checkout, it gives the folder alone, as it does for the ingest.
    ///
    /// # Errors
    ///
    /// Where they give no answer, and where the way to the folder leads to nothing and the search finds no checkout either.
    pub(in super::super) fn searched_by_its_text(
        &self,
        folder: &Reported,
        why: &Why,
    ) -> Result<Resolution, Why> {
        let Disk { files, places } = &self.world.disk;
        if let Some(file) = folder.file() {
            // Nobody asks why it finds nothing: so it is for the ingest at this moment too.
            let given = why.is_of_the_disk().then(|| {
                let given = places.resolve_named(folder.folder(), file);
                let is_found = given != Resolution::default();
                (is_found || why.is_unjudged()).then_some(given)
            });
            return given.flatten().ok_or_else(|| why.clone());
        }
        let is_nowhere = why.is_behind_a_link();
        if !(is_nowhere || why.is_unjudged() || why.is_unruled()) {
            return Err(why.clone());
        }
        let given = places.resolve(folder.folder());
        if given.resolved.is_some() {
            return Ok(given);
        }
        if is_nowhere {
            // The drive to which the way leads may come back.
            let is_there = given.checkout.is_some();
            return is_there.then_some(given).ok_or_else(|| why.clone());
        }
        let spelt = Spelling::of(self.system(), folder.folder());
        let at = Path::new(spelt.text());
        // One question more, which the driver of the folder has to answer: for a mark of a repository. Where the text of the
        // folder says that its name would be that of another machine, as below an automounted folder, nobody is asked. A folder
        // that leads there by a link has a text of this node, so a machine of that name is asked for behind it.
        let mark = self.world.spelt(&at.join(MARKS[0]));
        let mark = mark.filter(|mark| mark.may_be_asked(&spelt));
        let is_away = |mark: &Spelling| gave_up(&files.standing(Path::new(mark.text())));
        // Twice, since a driver may fail for a moment.
        for _ in 0..2 {
            let error = match files.canonical(at) {
                Err(error) if is_an_answer(&error) => return Ok(given),
                Err(error) => error,
                // It was away for a moment, or it is no folder.
                Ok(_) => return Ok(places.resolve(folder.folder())),
            };
            if is_silence(&error) || mark.as_ref().is_some_and(is_away) {
                return Err(Why::of(&error));
            }
        }
        // It gives no final path.
        Ok(given)
    }

    /// Holds that the way to a path still ends there.
    pub(super) fn ends_at(&self, here: &Here) -> Result<(), Why> {
        match self.walk(&here.at, &here.by, None)? {
            End::At(end, _) if end.at == here.at => Ok(()),
            _ => Err(NO_WAY.into()),
        }
    }

    /// Holds that the way to what lies in a folder still goes through there.
    fn goes_through(&self, folder: &Here) -> Result<(), Why> {
        match self.walk_through(&folder.at, &folder.by)? {
            End::At(end, _) if end.at == folder.at => Ok(()),
            _ => Err(NO_WAY.into()),
        }
    }

    /// Whether a walk looked at this, and not too long ago but where each question takes that long. The top of a drive or of a
    /// system is no name.
    fn was_met(&self, at: &Path, now: Timestamp) -> bool {
        let is_slow = self.is_slow.load(Ordering::SeqCst);
        let is_met = |asked| is_slow || is_fresh(asked, now);
        at.parent().is_none() || (lock(&self.met).get(at)).is_some_and(|(_, asked)| is_met(*asked))
    }

    /// Whether anything may be asked for this path (the module doc of [`world`](super)). It is held against the folder in
    /// which a repository or a file names it, name by name: below a folder of this node other machines may stand.
    pub(super) fn may_be_asked(&self, at: &Path, by: &By) -> bool {
        let beside = match by {
            By::Given | By::Checkout => return true,
            By::File(beside) => &Spelling::of(self.system(), beside),
            By::Linked(link) => &link.beside,
        };
        let at = self.world.spelt(at);
        at.is_some_and(|at| at.may_be_asked(beside))
    }

    /// What an answer of the files says of a name. Below a distribution of WSL Windows does not say of a link that it is one,
    /// so nobody knows what stands at a name there of which it says nothing.
    fn stood(&self, at: &Path, given: io::Result<Standing>) -> Result<Stood, Why> {
        Ok(match given {
            Ok(Standing::Link(to)) => Stood::Link(to),
            Ok(Standing::Folder) => Stood::Folder,
            Ok(Standing::File(stamp)) => Stood::File(stamp),
            // That a drive or a server is not there comes as "not found" too, and is no answer.
            Err(error) if is_nothing(&error) && is_an_answer(&error) => Stood::Nothing,
            Err(error) if !is_an_answer(&error) => return Err(Why::of(&error)),
            Err(error) if self.is_below_wsl(at) => {
                return Err(Why::unjudged(&error.to_string()));
            }
            Err(error) => Stood::Closed(Refused::of(&error)),
        })
    }

    fn is_below_wsl(&self, at: &Path) -> bool {
        let Some(Component::Prefix(prefix)) = at.components().next() else {
            return false;
        };
        let (Prefix::UNC(server, _) | Prefix::VerbatimUNC(server, _)) = prefix.kind() else {
            return false;
        };
        self.system() == System::Windows && WSL.iter().any(|wsl| server.eq_ignore_ascii_case(wsl))
    }

    /// Whether a path names one thing, as it is written: it has the form of a canonical path, or no name that Windows reads in
    /// two ways or as a device.
    pub(super) fn is_as_written(&self, at: &Path) -> bool {
        let mut names = at.components();
        let is_plain = match names.next() {
            Some(Component::Prefix(prefix)) => !prefix.kind().is_verbatim(),
            _ => true,
        };
        if self.system() != System::Windows || !is_plain {
            return true;
        }
        let ends_so = |name: &OsStr| matches!(name.as_encoded_bytes().last(), Some(b'.' | b' '));
        let is_twofold = |name| matches!(name, Component::Normal(name) if ends_so(name));
        let spelt = self.world.spelt(at);
        spelt.is_some_and(|at| at.may_be_asked(&at)) && !names.any(is_twofold)
    }

    /// The path in the form in which the system reads it as it is written. Nothing where the plain form of Windows names
    /// something else.
    fn form(&self, at: &Path) -> Option<PathBuf> {
        if self.system() != System::Windows {
            return Some(at.to_owned());
        }
        let mut names = at.components();
        let Some(Component::Prefix(prefix)) = names.next() else {
            return None;
        };
        let start = match prefix.kind() {
            Prefix::Disk(letter) => format!(r"\\?\{}:\", char::from(letter)),
            Prefix::UNC(server, share) => {
                format!(r"\\?\UNC\{}\{}\", server.to_str()?, share.to_str()?)
            }
            kind => return kind.is_verbatim().then(|| at.to_owned()),
        };
        let is_whole = names.next() == Some(Component::RootDir) && self.is_as_written(at);
        let is_a_name = |name: &Component<'_>| matches!(name, Component::Normal(_));
        let is_whole = is_whole && names.clone().all(|name| is_a_name(&name));
        is_whole.then(|| PathBuf::from(start).join(names.as_path()))
    }
}
