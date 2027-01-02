//! The part that holds the sessions that Hive launched (`launched/part.rs`, block B32), as the daemon
//! makes it.
//!
//! The part is made at the start of the daemon, since it is given what the daemon knows only then:
//! the context in which it observes a line of a stream, the intake that takes what its control made
//! of one, and the way by which the hub gets its commands, all three through the writer of the store
//! (`served.rs`, A part that controls sessions). Its keepers are this program under `hive daemon keep`
//! (`command.rs`).
//!
//! The hub keeps the commands and the launches of the part, and they reach the writer, which holds
//! the hub. So the part alone holds the writer, and what it gives the hub holds it weakly: the stop
//! lets the writer go and takes nothing back from the hub, whose lock a long call may hold past the
//! grace of the stop. A command that comes after the stop finds a part that does not run.
//!
//! # The sessions that this home launched
//!
//! The hub asks the rules for the hooks of these sessions alone (`ruled.rs`), by the version with
//! which each was launched ([`OfThisHome`]). A session outlives a restart of the daemon, and its
//! next hook may come before the part took it up again, or lie in the spool while the session has
//! ended. So the start reads the sessions that the home holds before the hub serves its first hook.
//! From its start on the part says which sessions it holds, and what the start read counts for the
//! hooks of the spool alone.
//!
//! A record that was cut, or that another build wrote, names no version. The folder of the session is named
//! by the harness's id of it, so the daemon still knows that it launched that session, and asks the rules for
//! its hooks as those of the newest version that Hive was tested with: a rule refuses and holds, and never
//! grants, so to ask it of a session too many gives nobody a right. That holds for as long as the folder is
//! there, also where the person took the session up by hand, since nothing tells the daemon so. The start
//! reads in the log under which run and which agent such a session stands, where the log holds its launch. A
//! folder that holds neither a record nor the reach of a keeper is that of a session that the part let go once
//! it had ended, so it is none of these. A session counts as one whose record does not read too where the start
//! knew it and the part did not take it over, and where the record in its folder names another.
//!
//! Where the folder of the sessions does not list, the daemon knows of no session that this home did not launch
//! it. The part stays off then, and the rules are asked of every session of the harness. The folder is asked again
//! every [`LIST_AGAIN`], and once it lists, the part starts and the rules are asked of its sessions alone. Whatever
//! else stops that start is said, and is left to the next start of the daemon. A folder that is not there is a home
//! that launched nothing. The stop of the daemon waits for that thread as for the part, by its grace, and nothing
//! starts after it.
//!
//! The hub asks for the tree of such a session too, so that what its hooks say stands under the run
//! and the agent of its launch, as what its stream says does. Once the log holds the starts of the
//! session and of its agent the log answers that (`hub.rs`).
//!
//! # The answers to their permissions
//!
//! The hub hands the part each answer that goes into a session of it (`inbox/send.rs`), and the part gives a
//! yes only to a call that has the input which the person was shown. An answer or a prompt may wait in the part
//! for a session whose keeper does not answer, so the part asks the hub again before each try ([`Still`]). A part that is off takes none: the daemon
//! says so of each answer in its log, and the next start gives those whose request waits still.
//!
//! # What stays off
//!
//! The door refuses the four commands of a session while the setting steer of the installation is off, as it is
//! until the person turns it on (`steered.rs`). The part holds nothing then, and its start reads one folder of the home that is
//! not there. With the setting on, the part is told what the definition files say and gives the commands the seams
//! of a first launch (`launching/first.rs`).
//!
//! # Where the part does not start
//!
//! The daemon serves on without it, and says so in its log, in its answer to each command of a session and
//! in a file of the home (`launching/off.rs`). The hub keeps what the start read of the launches, so a
//! hook of a launched session is asked of the rules and filed under its launch as before. What a command
//! left to do in the home waits there for the next start.

use std::cell::RefCell;
use std::collections::{BTreeMap, BTreeSet};
use std::io;
use std::num::NonZeroUsize;
use std::path::{Path, PathBuf};
use std::sync::atomic::AtomicBool;
use std::sync::mpsc::{self, Receiver, Sender};
use std::sync::{Arc, Mutex, PoisonError, Weak};

use hive_adapter::{Cx, HarnessVersion, Observed, Tree};
use hive_claude::adapter::{HARNESS, declaration, harness};
use hive_claude::launch::control::{Judged, Observing};
use hive_claude::launch::is_uuid;
use hive_claude::launch::spawn::Held as Reached;
use hive_claude::steer::capabilities;
use hive_claude::versions::TESTED;
use hive_core::event::{Data, EventId, ReadEvent};
use hive_core::id::{ExternalId, SessionId};
use hive_core::name::HarnessName;
use hive_store::contract::{Entry, Reader, Scope};

use super::defined::OfFiles;
use super::inbox::send::{HeldSessions, Says, ToSession, Told};
use super::launched;
use super::launched::acts::Acting;
use super::launched::commands::{Commands, LaunchSeams};
use super::launched::keeper::{ERRORS, REACH, TREE};
use super::launched::part::{
    Answers, Begins, Given, Intake, KEPT, Keeper, Launched, Lets, NotHeld, SESSIONS, Versions,
    folders_in, paused, unlisted,
};
use super::live::Watch;
use super::parts::{Known, Log, Part, Stands, With};
use super::ruled::Launches;
use super::served::Write;
use super::sources::SystemEntropy;
use super::through::LineRead;
use crate::rotation::join::join;
use crate::rotation::part::Rotations;
use crate::sanitizer::HomeSanitizer;

mod first;
pub mod named;
pub mod off;
mod texts;

/// The words of this program before the word of the mode `keep`.
const DAEMON: &str = "daemon";

/// How long, in milliseconds by the daemon's clock, the daemon waits before it asks the folder of the sessions
/// again where it did not list.
const LIST_AGAIN: u64 = 30_000;

/// The part, made at its start.
#[derive(Default)]
pub struct Launching {
    /// The part while it runs, which a start that is tried again puts here too.
    held: Arc<Mutex<Place>>,
    /// What it was told of its home ([`Part::home_stands`]).
    stands: Option<Stands>,
    /// The definition files and the sanitizer of the home that it was told of ([`Part::may_launch_by`]).
    by: Option<(OfFiles, Option<HomeSanitizer>)>,
    /// The sanitizer of the home that it was told of ([`Part::masks_by`]).
    masks: Option<HomeSanitizer>,
    /// The thread that tries the start again, where one does.
    again: Option<Again>,
}

/// The thread that asks the folder of the sessions again ([`Launching::once_it_lists`]).
struct Again {
    /// Dropped at the stop, which ends the pause of the thread.
    awake: Sender<()>,
    /// Ends as the thread does.
    ended: Receiver<()>,
    /// How long the stop waits for that at most.
    grace: std::time::Duration,
}

/// Where the part stands while it runs.
#[derive(Default)]
struct Place {
    held: Option<Held>,
    /// Whether the daemon stopped the part, after which none is put here.
    stopped: bool,
}

/// The part while it runs.
struct Held {
    /// What carries the work from session to session, where it runs (`rotation/part.rs`). It stops first.
    rotations: Option<Rotations>,
    launched: Launched,
    /// Held for the context and the intake, which reach it only while the part runs.
    _writer: Arc<dyn Write>,
}

thread_local! {
    /// How the last line was read that this thread read ([`Context::read`]), until the store holds what it
    /// said: the thread that reads a line gives it to the sink next ([`Kept::take`]).
    static READ: RefCell<Option<LineRead>> = const { RefCell::new(None) };
}

/// The way of an answer into a session that the part holds.
struct IntoTheSession(Answers);

impl HeldSessions for IntoTheSession {
    fn give(&self, answer: ToSession, told: Told) -> Result<(), NotHeld> {
        let judged = match answer.says {
            Says::Allow { shown } => match answer.words {
                Some(text) => Judged::Words { shown, text },
                None => Judged::Yes { shown },
            },
            Says::Deny => Judged::No,
        };
        (self.0).answer(answer.record, answer.session, answer.call, judged, told)
    }
}

/// What the daemon lets the part give to a session still, through the writer of the store. Once that is
/// gone nothing goes in.
struct Still(Weak<dyn Write>);

impl Lets for Still {
    fn answer(&self, record: EventId) -> Option<bool> {
        self.0.upgrade()?.gives_still(record)
    }

    fn command(&self) -> bool {
        self.0.upgrade().is_some_and(|writer| writer.steers())
    }

    fn acts(&self, session: SessionId) -> Option<Acting> {
        self.0.upgrade()?.acts(session).map(Acting::with)
    }
}

/// The daemon's context of an observation, through the writer of the store.
struct Context(Weak<dyn Write>);

impl Observing for Context {
    fn with(&self, observe: &mut dyn FnMut(&Cx<'_>)) {
        if let Some(writer) = self.0.upgrade() {
            writer.observing(observe);
        }
    }

    fn read(
        &self,
        line: &[u8],
        observe: &mut dyn FnMut(&Cx<'_>, &[u8]) -> Observed,
    ) -> Option<Observed> {
        let (observed, read) = self.0.upgrade()?.reading(line, observe)?;
        READ.set(Some(read));
        Some(observed)
    }

    fn masked(&self, text: &str) -> String {
        let writer = self.0.upgrade();
        writer.map_or_else(String::new, |writer| writer.masked(text))
    }
}

/// The daemon's intake of the streams of the launched sessions.
struct Kept {
    writer: Weak<dyn Write>,
    harness: HarnessName,
}

impl Intake for Kept {
    /// Returns once the store holds what the line gave. An error where it does not: the part then
    /// says it, and gives the line again.
    fn take(&self, _: SessionId, observed: Observed) -> io::Result<()> {
        let withheld = READ.with_borrow(|read| read.as_ref().is_some_and(LineRead::withholds));
        // Of a line with nothing for the log it is said all the same what was withheld: that may be all of it.
        if observed.events.is_empty() && observed.seen.is_empty() && !withheld {
            READ.set(None);
            return Ok(());
        }
        let writer = self
            .writer
            .upgrade()
            .ok_or_else(|| io::Error::other("the part that holds the launched sessions stopped"))?;
        let read = READ.with_borrow_mut(|read| read.as_mut().map(LineRead::once));
        writer
            .take(&self.harness, observed, read)
            .map_err(|not| io::Error::other(not.to_string()))?;
        READ.set(None);
        Ok(())
    }
}

/// The sessions that this home launched, each with the version of its harness and its tree (the
/// module doc).
#[derive(Clone)]
pub struct OfThisHome {
    /// Those that the home held as the daemon started, by the harness's id of the session.
    kept: BTreeMap<String, (HarnessVersion, Tree)>,
    /// The harness's ids of those whose record did not read then, by the names of their folders.
    unread: BTreeSet<String>,
    /// The trees of those of them whose launch the log held then.
    placed: BTreeMap<String, Tree>,
    /// Whether the folder of the sessions listed then. Where it did not, each session may be one of them.
    listed: bool,
    /// Those that the part holds, once it runs.
    held: Option<Versions>,
    /// Where the part stands while it runs, which says the ids of those that it holds. The part holds the hub, and
    /// the hub holds this.
    place: Weak<Mutex<Place>>,
    /// The folder of the sessions, once the part runs.
    sessions: PathBuf,
}

impl OfThisHome {
    /// Those that `home` holds now. The part says of a record that does not read, and of a folder that does not
    /// list, which it does not start over.
    pub fn kept_in(home: &Path) -> Self {
        Self::listed_in(home).unwrap_or_else(|_| Self::none(false))
    }

    /// Those that `home` holds now.
    ///
    /// # Errors
    ///
    /// Where the folder of the sessions does not list.
    fn listed_in(home: &Path) -> io::Result<Self> {
        let mut known = Self::none(true);
        for folder in folders_in(&home.join(SESSIONS))? {
            known.look(&folder);
        }
        Ok(known)
    }

    /// None that is known, of a folder of the sessions that `listed`, or did not.
    fn none(listed: bool) -> Self {
        Self {
            kept: BTreeMap::new(),
            unread: BTreeSet::new(),
            placed: BTreeMap::new(),
            listed,
            held: None,
            place: Weak::new(),
            sessions: PathBuf::new(),
        }
    }

    /// Takes the session of `folder`, unless the part let it go: it is one of these where that is not sure.
    fn look(&mut self, folder: &Path) {
        let record = match std::fs::read(folder.join(KEPT)) {
            Ok(bytes) => launched_by(&bytes),
            Err(error) if error.kind() == io::ErrorKind::NotFound && gone(&folder.join(REACH)) => {
                return;
            }
            Err(_) => None,
        };
        let name = folder.file_name().and_then(|name| name.to_str());
        if let Some(name) = name
            && is_uuid(name)
            && record.as_ref().is_none_or(|(session, _)| session != name)
        {
            self.unread.insert(name.to_owned());
        }
        if let Some((session, launched)) = record {
            self.kept.insert(session, launched);
        }
    }

    /// Reads in the log under which run and which agent each session stands whose record did not read, where the
    /// log holds its launch: its hooks open no run of their own then.
    #[must_use]
    pub fn placed_by(mut self, log: &dyn Reader) -> Self {
        for name in &self.unread {
            let Ok(id) = ExternalId::from_reported(name) else {
                continue;
            };
            let session = SessionId::derived(&harness(), None, &id);
            if let Some(tree) = placed_in(log, session) {
                self.placed.insert(name.clone(), tree);
            }
        }
        self
    }

    /// Counts each session that the start knew and that the part neither holds nor let go as one whose record did
    /// not read, as where the record read the first time and not the second.
    fn not_taken_over(&mut self, home: &Path, held: &Versions) {
        for session in self.kept.keys() {
            // The part removes the record before it lets a session go, so this order sees which it was.
            if held.of(HARNESS, session).is_none()
                && !gone(&home.join(SESSIONS).join(session).join(KEPT))
            {
                self.unread.insert(session.clone());
            }
        }
    }

    /// The version under which the rules are asked of a session whose record did not read (the module doc).
    fn unread(&self, harness: &str, session: &str) -> Option<HarnessVersion> {
        let (_, newest) = TESTED.last()?;
        if harness != HARNESS || (self.listed && !self.unread.contains(session)) {
            return None;
        }
        let kept = self
            .kept(harness, session)
            .map(|(version, _)| version.clone());
        kept.or_else(|| HarnessVersion::from_reported(newest).ok())
    }

    /// What the home held of the session that `harness` names `session` as the daemon started.
    fn kept(&self, harness: &str, session: &str) -> Option<&(HarnessVersion, Tree)> {
        self.kept.get(session).filter(|_| harness == HARNESS)
    }
}

/// How many events of a session one read of the log takes, where the start looks for its launch.
const LAUNCH_PAGE: NonZeroUsize = NonZeroUsize::new(1_000).expect("not zero");

/// The run and the agent of the launch of `session` that `log` holds. A log that does not read gives none, and
/// takes no event of its hooks either.
fn placed_in(log: &dyn Reader, session: SessionId) -> Option<Tree> {
    let scope = Scope::Session(session);
    let mut after = None;
    loop {
        let page = log.read(&scope, after.as_ref(), LAUNCH_PAGE).ok()?;
        for stored in page.entries.iter().filter_map(Entry::event) {
            if let ReadEvent::Read(event) = &stored.event
                && let (Data::SessionLaunched(_), Some(run), Some(agent)) =
                    (&event.data, event.run, event.agent)
            {
                return Some(Tree::new(run, agent, session));
            }
        }
        if !page.more || page.until.is_none() || page.until == after {
            return None;
        }
        after = page.until;
    }
}

/// Whether nothing is at `path`, surely: an error of another kind says that something may be there.
fn gone(path: &Path) -> bool {
    std::fs::symlink_metadata(path).is_err_and(|error| error.kind() == io::ErrorKind::NotFound)
}

/// Hive's id of the session whose folder has the name `name`, the harness's id of it.
fn session_named(name: &str) -> Option<SessionId> {
    let id = ExternalId::from_reported(name).ok()?;
    Some(SessionId::derived(&harness(), None, &id))
}

/// Hive's id of the session whose folder is `folder`.
fn session_in(folder: &Path) -> Option<SessionId> {
    session_named(folder.file_name()?.to_str()?)
}

/// Whether nothing runs any more of the session in `folder`, whose keeper held it: as it ends, the keeper takes away
/// the record of the tree once no process of the tree runs, and then its own reach. The file for the errors of the
/// harness stands behind the reach and before the harness starts, so where it is missing the keeper did not come to
/// that yet, or somebody took the folder away.
fn is_over(folder: &Path) -> bool {
    !gone(&folder.join(ERRORS)) && gone(&folder.join(TREE)) && gone(&folder.join(REACH))
}

/// The harness's id, the version and the tree of the session whose record holds `bytes`. A record that does
/// not read gives none: the part says so as it starts.
fn launched_by(bytes: &[u8]) -> Option<(String, (HarnessVersion, Tree))> {
    let kept: launched::part::Kept = serde_json::from_slice(bytes).ok()?;
    let held: Reached = serde_json::from_str(&kept.reach).ok()?;
    let version = HarnessVersion::from_reported(&held.version).ok()?;
    let tree = Tree::new(kept.run, kept.agent, kept.session);
    Some((held.session, (version, tree)))
}

impl Launches for OfThisHome {
    /// A session whose record did not read counts, whatever the part holds, and so does any where the folder of
    /// the sessions did not list: the rules are asked of it.
    fn any(&self) -> bool {
        let known = match &self.held {
            Some(held) => held.any(),
            None => !self.kept.is_empty(),
        };
        known || !self.listed || !self.unread.is_empty()
    }

    /// Once the part runs it alone answers: a session that it let go and that goes on again was
    /// taken up by hand. Of a session whose record does not read it knows nothing, and the start does.
    fn version(&self, harness: &str, session: &str) -> Option<HarnessVersion> {
        let known = match &self.held {
            Some(held) => held.of(harness, session),
            None => self.launched_once(harness, session),
        };
        known.or_else(|| self.unread(harness, session))
    }

    fn launched_once(&self, harness: &str, session: &str) -> Option<HarnessVersion> {
        let held = self.held.as_ref();
        held.and_then(|held| held.of(harness, session))
            .or_else(|| Some(self.kept(harness, session)?.0.clone()))
    }

    fn tree(&self, harness: &str, session: &str) -> Option<Tree> {
        let held = self.held.as_ref();
        held.and_then(|held| held.tree(harness, session))
            .or_else(|| Some(self.kept(harness, session)?.1))
            .or_else(|| {
                let placed = self.placed.get(session).copied();
                placed.filter(|_| harness == HARNESS)
            })
    }

    /// One whose record did not read may run, and nobody holds it, so it counts as held. The part holds a session that
    /// ended by itself until its next start, so the folder of each is asked whether anything runs of it
    /// ([`is_over`]): where that does not say so, something may. Where the folder of the sessions did not list, or the
    /// part does not run, nobody knows which run.
    fn held(&self) -> Option<BTreeSet<SessionId>> {
        let mut held = self.holds()?;
        for folder in folders_in(&self.sessions).unwrap_or_default() {
            if let Some(session) = session_in(&folder)
                && held.contains(&session)
                && is_over(&folder)
            {
                held.remove(&session);
            }
        }
        Some(held)
    }

    fn holds(&self) -> Option<BTreeSet<SessionId>> {
        let place = self.place.upgrade().filter(|_| self.listed)?;
        let place = place.lock().unwrap_or_else(PoisonError::into_inner);
        let held = place.held.as_ref()?.launched.held().into_iter();
        let unread = self.unread.iter().filter_map(|name| session_named(name));
        Some(held.chain(unread).collect())
    }

    fn beginning(&self) -> BTreeMap<SessionId, Begins> {
        let Some(place) = self.place.upgrade() else {
            return BTreeMap::new();
        };
        let place = place.lock().unwrap_or_else(PoisonError::into_inner);
        let held = place.held.as_ref();
        held.map_or_else(BTreeMap::new, |held| held.launched.beginning())
    }

    fn are_kept(&self) -> bool {
        !gone(&self.sessions)
    }

    /// The part takes the record away last, so a folder that holds it is that of a session that it did not let go. The
    /// folder itself is asked for at the end: in one that is away, as behind a link to a drive that went, nothing is
    /// found either.
    fn nothing_kept_of(&self, sessions: &BTreeSet<SessionId>) -> BTreeSet<SessionId> {
        let keeps_nothing = |folder: &Path| {
            let is_gone = |name: &&str| gone(&folder.join(name));
            [REACH, TREE, KEPT].iter().all(is_gone) && folder.is_dir()
        };
        let folders = folders_in(&self.sessions).unwrap_or_default();
        (folders.iter())
            .filter_map(|folder| Some((session_in(folder)?, folder)))
            .filter(|(session, folder)| sessions.contains(session) && keeps_nothing(folder))
            .map(|(session, _)| session)
            .collect()
    }
}

impl Part for Launching {
    fn name(&self) -> &'static str {
        "launched"
    }

    fn home_stands(&mut self, stands: &Stands) {
        self.stands = Some(Arc::clone(stands));
    }

    fn masks_by(&mut self, guard: &HomeSanitizer) {
        self.masks = Some(guard.clone());
    }

    fn may_launch_by(&mut self, files: &OfFiles, guard: Option<&HomeSanitizer>) {
        self.by = Some((files.clone(), guard.cloned()));
    }

    /// Where another home is at the path, or none, it holds nothing: the sessions there are another
    /// daemon's, and this one stops. A part that does not start, as over a store that does not read, says so
    /// and holds nothing until the next start (`launching/off.rs`): the daemon serves without it, as without
    /// the importer, so that the person can still ask it and the doctor what is wrong.
    fn start(&mut self, with: &With<'_>) -> io::Result<()> {
        if self.stands.as_ref().is_some_and(|stands| !stands()) {
            let another = io::Error::other("the home of this daemon is another's now");
            (with.writer).steered_by(Box::new(off::Off::of(&another, false)));
            (with.writer).answers_into(Arc::new(off::HoldsNone));
            return Ok(());
        }
        self.held = Arc::default();
        if self.started(with) {
            return Ok(());
        }
        let again = Self {
            held: Arc::clone(&self.held),
            stands: self.stands.clone(),
            by: self.by.clone(),
            masks: self.masks.clone(),
            again: None,
        };
        match again.once_it_lists(with) {
            Ok(thread) => self.again = Some(thread),
            Err(error) => with.diagnostics.say(format!(
                "hive daemon: the folder {SESSIONS} of the home is not asked again before the next start: {error}"
            )),
        }
        Ok(())
    }

    fn stop(&mut self) {
        let again = self.again.take();
        let held = {
            let mut place = self.held.lock().unwrap_or_else(PoisonError::into_inner);
            place.stopped = true;
            place.held.take()
        };
        if let Some(mut held) = held {
            drop(held.rotations.take());
            held.launched.stop();
        }
        if let Some(Again {
            awake,
            ended,
            grace,
        }) = again
        {
            drop(awake);
            // It says nothing: it is dropped as the thread ends.
            let _ = ended.recv_timeout(grace);
        }
    }
}

/// The log of the daemon for a start that comes later, which takes its readers of the writer of the store.
struct Later {
    writer: Arc<dyn Write>,
    watch: Watch,
    known: Known,
}

impl Log for Later {
    fn reader(&self) -> io::Result<Box<dyn Reader>> {
        self.writer.reader()
    }

    fn watch(&self) -> Watch {
        self.watch.clone()
    }

    fn known(&self) -> Known {
        self.known.clone()
    }
}

impl Launching {
    /// Starts the part, and says so in the log, to the hub and in the home where it does not start. False where
    /// it did not since the folder of the sessions does not list, so that a later try may find it listed.
    fn started(&self, with: &With<'_>) -> bool {
        let (word, again) = match self.begin(with) {
            Ok(true) => (off::over(with.home), false),
            // The daemon stops, and what it said of its part stays said.
            Ok(false) => return true,
            Err(error) => {
                let again = unlisted(&error);
                let off = off::Off::of(&error, again);
                with.diagnostics.say(format!("hive daemon: {off}"));
                let word = off.say(with.home);
                with.writer.steered_by(Box::new(off));
                with.writer.answers_into(Arc::new(off::HoldsNone));
                (word, again)
            }
        };
        if let Err(error) = word {
            with.diagnostics.say(format!(
                "hive daemon: the file {} of the home was not brought up to date: {error}",
                off::OFF_FILE
            ));
        }
        !again
    }

    /// Asks the folder of the sessions again after each pause, on a thread of its own, until it lists or
    /// [`Again::awake`] is dropped, and starts the part then. From then on the rules are asked of the launched
    /// sessions alone, whatever else becomes of that start. The thread holds the writer only while it starts
    /// the part.
    fn once_it_lists(self, with: &With<'_>) -> io::Result<Again> {
        let (awake, pauses) = mpsc::channel();
        let (ends, ended) = mpsc::channel::<()>();
        let (watch, known) = (with.log.watch(), with.log.known());
        let (home, diagnostics) = (with.home.to_owned(), with.diagnostics.clone());
        let (writer, clock) = (Arc::downgrade(with.writer), Arc::clone(with.clock));
        let (port, grace) = (with.port, with.grace);
        std::thread::Builder::new()
            .name("hive-launched-again".into())
            .spawn(move || {
                // Dropped as the thread ends, by a panic as well.
                let _ends = ends;
                let open = AtomicBool::new(true);
                while paused(&*clock, LIST_AGAIN, &pauses, &open) {
                    if self.stands.as_ref().is_some_and(|stands| !stands()) {
                        return;
                    }
                    let Ok(launches) = OfThisHome::listed_in(&home) else {
                        continue;
                    };
                    let Some(writer) = writer.upgrade() else {
                        return;
                    };
                    writer.launched_by(Arc::new(launches));
                    let log = Later {
                        writer: Arc::clone(&writer),
                        watch: watch.clone(),
                        known: known.clone(),
                    };
                    let with = With {
                        home: &home,
                        diagnostics: &diagnostics,
                        writer: &writer,
                        clock: &clock,
                        port,
                        log: &log,
                        grace,
                    };
                    if self.started(&with) {
                        return;
                    }
                    // It listed and lists no more. No session was launched since, so what it listed holds.
                }
            })?;
        Ok(Again {
            awake,
            ended,
            grace,
        })
    }

    /// The seams of a launch while steer is on. While it is off there is the sanitizer alone, for the sessions that
    /// run from before: the door refuses a launch then. Each is named, so that a later one is asked about here too.
    fn seams(&self) -> LaunchSeams {
        match self.by.clone() {
            Some((files, guard)) => first::seams(files, guard),
            None => LaunchSeams {
                placement: None,
                workspace: None,
                profile: None,
                logins: None,
                definitions: None,
                runs: None,
                program: None,
                managed: Vec::new(),
                bodies: None,
                sanitizer: self.masks.clone(),
            },
        }
    }

    /// Whether the daemon stopped the part.
    fn stopped(&self) -> bool {
        self.held
            .lock()
            .unwrap_or_else(PoisonError::into_inner)
            .stopped
    }

    /// Starts the part, and tells the hub of its launches and its commands once it runs. False where the daemon
    /// stopped meanwhile: no part runs then.
    fn begin(&self, with: &With<'_>) -> io::Result<bool> {
        let mut keeper = Keeper::this_program()?;
        keeper.words.insert(0, DAEMON.into());
        let mut declaration = declaration();
        declaration.capabilities.extend(capabilities());
        let mut launched = Launched::new(Given {
            keeper,
            observing: Arc::new(Context(Arc::downgrade(with.writer))),
            intake: Arc::new(Kept {
                writer: Arc::downgrade(with.writer),
                harness: declaration.harness.clone(),
            }),
            entropy: Arc::new(SystemEntropy),
            declaration,
            seams: self.seams(),
        });
        // Named before the start, which sends the prompts that an earlier daemon kept.
        launched.asks(Arc::new(Still(Arc::downgrade(with.writer))));
        // Read before the part lets go of those that ended, and before the log, so that the reason that is
        // said is the folder where both fail.
        let known = OfThisHome::listed_in(with.home)?;
        let mut known = known.placed_by(&*with.log.reader()?);
        if self.stopped() {
            return Ok(false);
        }
        // Also where the part does not start: what the folder lists now is what this home launched.
        with.writer.launched_by(Arc::new(known.clone()));
        launched.start(with)?;
        known.not_taken_over(with.home, &launched.versions());
        known.held = Some(launched.versions());
        known.place = Arc::downgrade(&self.held);
        known.sessions = with.home.join(SESSIONS);
        let (commands, answers) = (launched.commands(), launched.answers());
        let held = Held {
            rotations: None,
            launched,
            _writer: Arc::clone(with.writer),
        };
        let stopped = {
            let mut place = self.held.lock().unwrap_or_else(PoisonError::into_inner);
            if place.stopped {
                Some(held)
            } else {
                place.held = Some(held);
                None
            }
        };
        if let Some(mut held) = stopped {
            // The daemon stopped while a later try started it.
            held.launched.stop();
            return Ok(false);
        }
        with.writer.launched_by(Arc::new(known));
        if let Some((files, _)) = &self.by {
            let clock = Arc::clone(with.clock);
            (with.writer).looked_at_by(first::looks(files.clone(), clock));
        }
        self.steers(with, commands);
        (with.writer).answers_into(Arc::new(IntoTheSession(answers)));
        Ok(true)
    }

    /// Gives the hub what answers the commands of the sessions, with those of a rotation among them where that
    /// starts. Where it does not, the log says so, and the other commands stand.
    fn steers(&self, with: &With<'_>, commands: Commands) {
        let (rotations, steered) = match join(with, commands.clone()) {
            Ok(joined) => joined,
            Err(error) => {
                with.diagnostics.say(format!(
                    "hive daemon: no agent rotates and no session that ended goes on before the next start: {error}"
                ));
                return with.writer.steered_by(Box::new(commands));
            }
        };
        with.writer.steered_by(Box::new(steered));
        let mut place = self.held.lock().unwrap_or_else(PoisonError::into_inner);
        // Where the daemon stopped meanwhile they stop here.
        if let Some(held) = place.held.as_mut() {
            held.rotations = Some(rotations);
        }
    }
}

#[cfg(test)]
mod tests {
    use hive_adapter::{Control as _, Input, Reach, Sink};
    use hive_api::server::read::World;
    use hive_claude::launch::args::Definition;
    use hive_claude::launch::control::{ClaudeControl, Definitions, Logins, Seams};
    use hive_claude::launch::env::{EnvPlan, Login};
    use hive_claude::launch::rules::Hook;
    use hive_claude::launch::spawn::{Lines, Plan, Spawn};
    use hive_claude::launch::stream;
    use hive_core::clock::{Clock, Draw, SimulatedClock};
    use hive_core::event::{Event, Source};
    use hive_core::id::{AgentId, RANDOM_BYTES, RunId};
    use hive_core::placement::AccountRef;
    use hive_core::time::Timestamp;
    use hive_store::contract::{MemoryStore, Store as _, StoreId};
    use hive_testkit::runner::home::Home;
    use serde_json::{Value, json};

    use super::super::diagnostics::{Diagnostics, Queue};
    use super::super::hub::testing::{Hubbed, hub_with};
    use super::super::hub::{self, Hub, NotWritten};
    use super::super::launched::part::{PENDING, Pending};
    use super::super::live::Growth;
    use super::super::parts::Serve;
    use super::super::ruled::known;
    use super::super::served::{Flight, Handing, PartJob, Through};
    use crate::sanitizer::tests::{HANDLE, VALUE, guarding};
    use crate::sanitizer::{self, HomeSanitizer};
    use std::sync::atomic::Ordering;

    use super::*;

    /// A second value, which reads as the name of a tool.
    const TOOL: &str = "planted_tool_02";

    /// A third, with what an id stores in another spelling and what a text of JSON writes with an escape. So
    /// does [`VALUE`], which has a blank and quotes.
    const SPELT: &str = "planted%40\\key 03";

    /// What the vault of the tests guards.
    const GUARDED: [(&str, &str); 3] = [
        (HANDLE, VALUE),
        ("vault:acme/tool", TOOL),
        ("vault:acme/spelt", SPELT),
    ];

    /// The harness's id of the session of the tests, invented.
    const SESSION: &str = "5b2d7e90-61c4-4f3a-b8e2-0c9a1d4f7e36";

    /// Keeps in `home` the record of the session of the tests, launched with `version`, in the
    /// folder `folder`, which it gives.
    fn kept(home: &Home, folder: &str, version: &str) -> PathBuf {
        let reach = serde_json::json!({
            "session": SESSION, "version": version, "process": "one",
        });
        let id = "019af463-8f9b-7001-8203-04050607080a";
        let kept = serde_json::json!({
            "session": id, "run": id, "agent": id, "reach": reach.to_string(),
        });
        let folder = home.folder().join(SESSIONS).join(folder);
        std::fs::create_dir_all(&folder).expect("the folder of a session");
        std::fs::write(folder.join(KEPT), kept.to_string()).expect("its record");
        folder
    }

    /// The text of a version.
    fn text(version: Option<HarnessVersion>) -> Option<String> {
        version.map(|version| version.as_str().to_owned())
    }

    /// The part has a guard of the daemon over each act toward a session, and none is given once steer is off, nor by a
    /// daemon that is gone. The turn off waits for those that are out (`steered.rs`).
    #[test]
    fn the_part_acts_under_a_guard_that_a_turn_off_waits_for() {
        let Hubbed { hub, .. } = hub_with(7, |mut parts, token| {
            parts.door.steer = true;
            let given = hub::Given {
                token: Some(token),
                ..hub::Given::default()
            };
            Hub::with(parts, given)
        });
        let steer = hub.lets_act().expect("steer is on");
        let writer: Arc<dyn Write> = Arc::new(Through(Arc::new(Mutex::new(hub))));
        let still = Still(Arc::downgrade(&writer));
        let session = SessionId::new(Timestamp::MIN, [7; RANDOM_BYTES]);
        let acting = still.acts(session).expect("it may act");
        assert_eq!(steer.sessions(), BTreeSet::from([session]));
        drop(acting);
        assert!(steer.sessions().is_empty(), "it is over with its guard");
        steer.says();
        assert!(still.acts(session).is_none(), "steer is off");
        drop(writer);
        assert!(still.acts(session).is_none(), "the daemon is gone");
    }

    /// A session that the home held as the daemon started is one that this home launched, before
    /// the part runs. A record that does not read is none, and neither is the session of another
    /// harness.
    #[test]
    fn a_session_that_the_home_held_at_the_start_is_known_with_the_version_of_its_launch() {
        let home = Home::new("launching-kept").expect("a folder");
        let folder = kept(&home, "one", "2.1.4");
        std::fs::write(kept(&home, "two", "2.1.5").join(KEPT), "{").expect("a record that was cut");
        assert!(!OfThisHome::kept_in(&home.folder().join("another")).any());
        let known = OfThisHome::kept_in(home.folder());
        assert!(known.any());
        std::fs::remove_dir_all(folder).expect("the session is let go");
        let version = |harness, session| text(known.version(harness, session));
        assert_eq!(version(HARNESS, SESSION), Some("2.1.4".to_owned()));
        assert_eq!(version("hive-fake", SESSION), None, "of another harness");
        assert_eq!(version(HARNESS, "another"), None, "another session");
        let id = "019af463-8f9b-7001-8203-04050607080a";
        let tree = known
            .tree(HARNESS, SESSION)
            .expect("the tree of its launch");
        assert_eq!(tree.run.to_string(), id);
        assert_eq!(tree.agent.to_string(), id);
        assert_eq!(tree.session.to_string(), id);
        assert_eq!(known.tree("hive-fake", SESSION), None, "of another harness");
        let now = OfThisHome::kept_in(home.folder());
        assert_eq!(now.version(HARNESS, SESSION), None, "it was let go before");
    }

    /// A session that the part let go keeps its folder and no record. After a restart it is no launched session,
    /// so the rules are not asked of one that the person took up by hand. One whose keeper is not surely gone is.
    #[test]
    fn a_session_that_ended_is_no_launched_one_after_a_restart() {
        let home = Home::new("launching-ended").expect("a folder");
        let folder = kept(&home, SESSION, "2.1.4");
        std::fs::remove_file(folder.join(KEPT)).expect("it is let go");
        std::fs::write(folder.join(REACH), "{}").expect("the reach of a keeper");
        let kept_by = OfThisHome::kept_in(home.folder());
        assert!(
            kept_by.version(HARNESS, SESSION).is_some(),
            "its keeper may run"
        );
        std::fs::remove_file(folder.join(REACH)).expect("the keeper ends");
        // Looked at before the part starts, which takes the record of a session that ended away.
        let before: Arc<dyn Launches> = Arc::new(OfThisHome::kept_in(home.folder()));
        let started = told_of(&home, true).expect("the hub is told of the launches of the part");
        for (launches, when) in [(before, "no part runs"), (started, "the part runs")] {
            assert_eq!(launches.version(HARNESS, SESSION), None, "{when}");
            assert!(!launches.any(), "{when}");
        }
    }

    /// The home keeps nothing of a session that Hive let go: its folder is there, with neither the record of its launch, nor a
    /// reach, nor the record of a tree. A folder that is away says nothing of it, and neither does one that no longer lists.
    #[test]
    fn a_home_keeps_nothing_of_a_session_whose_folder_is_there_and_holds_no_record_of_it() {
        const LOOK: &str = "look at nothing_kept_of in launching.rs";
        let session = SessionId::derived(
            &harness(),
            None,
            &ExternalId::from_reported(SESSION).expect("an id"),
        );
        let home = Home::new("launching-keeps-nothing").expect("a folder");
        let mut of_home = OfThisHome::kept_in(home.folder());
        // As the part tells it once it runs.
        of_home.sessions = home.folder().join(SESSIONS);
        let of = |session| of_home.nothing_kept_of(&BTreeSet::from([session]));
        let nothing = || of(session) == BTreeSet::from([session]);
        assert!(!nothing(), "no folder of the sessions: {LOOK}");
        let folder = kept(&home, SESSION, "2.1.4");
        for name in [KEPT, REACH, TREE] {
            std::fs::write(folder.join(name), "{").expect("a file of the session");
            assert!(!nothing(), "{name} is there: {LOOK}");
            std::fs::remove_file(folder.join(name)).expect("it goes");
        }
        std::fs::write(folder.join(ERRORS), "").expect("what stays in the folder");
        assert!(nothing(), "Hive let it go: {LOOK}");
        let another = SessionId::new(Timestamp::MIN, [3; RANDOM_BYTES]);
        assert_eq!(of(another), BTreeSet::new(), "no folder of it: {LOOK}");
        let (sessions, aside) = (home.folder().join(SESSIONS), home.folder().join("aside"));
        std::fs::rename(&sessions, &aside).expect("the folder of the sessions goes");
        assert!(!nothing(), "the folder of the sessions is away: {LOOK}");
        a_file_in_its_place(&home);
        assert!(!nothing(), "it does not list: {LOOK}");
    }

    /// The folder of a session is a link, as to another drive. Where that is away nothing is found behind it, and that says
    /// nothing of the session.
    #[test]
    fn a_home_says_nothing_of_a_session_whose_folder_is_a_link_to_one_that_is_away() {
        const LOOK: &str = "look at nothing_kept_of in launching.rs";
        let id = ExternalId::from_reported(SESSION).expect("an id");
        let sessions = BTreeSet::from([SessionId::derived(&harness(), None, &id)]);
        let home = Home::new("launching-link-away").expect("a folder");
        let mut of_home = OfThisHome::kept_in(home.folder());
        of_home.sessions = home.folder().join(SESSIONS);
        std::fs::create_dir(&of_home.sessions).expect("the folder of the sessions");
        let (there, away) = (home.folder().join("drive"), home.folder().join("away"));
        std::fs::create_dir(&there).expect("the folder on the other drive");
        crate::daemon::placing::world::links(&there, &of_home.sessions.join(SESSION));
        let nothing = || of_home.nothing_kept_of(&sessions);
        assert_eq!(nothing(), sessions, "the drive is there: {LOOK}");
        std::fs::rename(&there, &away).expect("the drive goes");
        let listed = folders_in(&of_home.sessions).expect("the folder lists");
        assert_eq!(listed.len(), 1, "the premise: the link is there");
        assert_eq!(nothing(), BTreeSet::new(), "the drive is away: {LOOK}");
    }

    /// Where the folder of the sessions does not list, the part stays off and says so, and the rules are asked of
    /// each session of the harness, since the daemon does not know which of them Hive launched.
    #[test]
    fn a_folder_of_sessions_that_does_not_list_holds_the_part_off_and_no_session_is_by_hand() {
        let home = Home::new("launching-not-listed").expect("a folder");
        std::fs::write(home.folder().join(SESSIONS), "no folder").expect("a file in its place");
        let of_home = OfThisHome::kept_in(home.folder());
        let hook = serde_json::json!({"session_id": SESSION}).to_string();
        let asked = |harness| text(known(harness, hook.as_bytes(), None, Some(&of_home)));
        let newest = TESTED.last().map(|(_, newest)| *newest);
        assert_eq!(asked(HARNESS).as_deref(), newest);
        assert_eq!(asked("hive-fake"), None);
        assert!(of_home.any(), "its hooks pass by the rules");
        assert_eq!(of_home.tree(HARNESS, SESSION), None, "it knows no launch");
        let (launches, says) = started_over(&home, true, true);
        assert!(launches.is_none(), "the part runs over no list of sessions");
        let said = off::said(home.folder()).expect("the doctor is told");
        assert!(said.again, "the daemon asks the folder again by itself");
        for words in [&says, &said.why] {
            assert!(
                words.contains("the folder sessions of the home does not list"),
                "{words}"
            );
            assert!(
                words.contains("the rules are asked of every session"),
                "{words}"
            );
            assert!(words.contains("their decisions are recorded"), "{words}");
            assert!(!words.contains("until the next start"), "{words}");
        }
    }

    /// The part started in a test, with what it was given and the clock that the test moves.
    struct Tried<'a> {
        home: &'a Home,
        told: Arc<Told>,
        clock: Arc<SimulatedClock>,
        part: Launching,
        /// Whether the home is still the daemon's.
        stands: Arc<AtomicBool>,
        /// What the part says in the log of the daemon.
        said: Queue,
    }

    impl<'a> Tried<'a> {
        /// The part started over `home` and `told`, with a sanitizer and with this grace of its stop.
        fn over(home: &'a Home, told: Told, grace: std::time::Duration) -> Self {
            let at = Timestamp::from_unix_millis(1_790_000_000_000).expect("a time");
            let (diagnostics, said) = Diagnostics::new();
            let mut tried = Self {
                home,
                told: Arc::new(told),
                clock: Arc::new(SimulatedClock::new(at)),
                part: Launching::default(),
                stands: Arc::new(AtomicBool::new(true)),
                said,
            };
            let stands = Arc::clone(&tried.stands);
            let stands: Stands = Arc::new(move || stands.load(Ordering::SeqCst));
            tried.part.home_stands(&stands);
            tried.part.masks_by(&guarding().0);
            let writer: Arc<dyn Write> = Arc::clone(&tried.told) as Arc<dyn Write>;
            let clock: Arc<dyn Clock> = Arc::clone(&tried.clock) as Arc<dyn Clock>;
            tried
                .part
                .start(&With {
                    home: home.folder(),
                    diagnostics: &diagnostics,
                    writer: &writer,
                    clock: &clock,
                    port: 0,
                    log: tried.told.as_ref(),
                    grace,
                })
                .expect("the daemon starts, with the part or without it");
            tried
        }

        /// What the hub was last told of the launches, since this was asked last.
        fn launches(&self) -> Option<Arc<dyn Launches>> {
            let launches = self.told.launches.lock();
            launches.unwrap_or_else(PoisonError::into_inner).take()
        }

        /// How many things the hub was given by now that take the answers to permissions, and whether the last
        /// one holds the session of the tests.
        fn takes_answers(&self) -> (usize, bool) {
            let answers = self.told.answers.lock();
            let answers = answers.unwrap_or_else(PoisonError::into_inner);
            let at = Timestamp::from_unix_millis(1_790_000_000_000).expect("a time");
            let answer = ToSession {
                record: EventId::new(at, [8; RANDOM_BYTES]),
                session: SessionId::new(at, [9; RANDOM_BYTES]),
                call: ExternalId::from_reported("toolu_01").expect("an id"),
                says: Says::Deny,
                words: None,
            };
            let last = answers.last();
            let held = last.is_some_and(|last| last.give(answer, Box::new(|_| ())).is_ok());
            (answers.len(), held)
        }

        /// What the home says of a part that is off.
        fn off(&self) -> Option<off::Said> {
            off::said(self.home.folder())
        }

        /// Moves the clock on until `done`, and gives whether it was before this much time passed. The thread
        /// counts from where it first read the clock, so the clock moves on until it saw enough.
        fn moves_on(&self, most: std::time::Duration, done: impl Fn() -> bool) -> bool {
            let deadline = hive_testkit::runner::process::Deadline::after(most);
            let (_open, pause) = mpsc::channel::<()>();
            while !done() {
                if deadline.passed() {
                    return false;
                }
                let more = hive_core::time::Duration::from_millis(LIST_AGAIN).expect("a time");
                self.clock.advance(more);
                let _ = pause.recv_timeout(std::time::Duration::from_millis(5));
            }
            true
        }

        /// Whether no thread tries the start again, or it ended.
        fn tries_no_more(&self) -> bool {
            self.part
                .again
                .as_ref()
                .is_none_or(|again| again.ended.try_recv() == Err(mpsc::TryRecvError::Disconnected))
        }
    }

    /// Puts a file in the place of the folder of the sessions of `home`, which then does not list, and gives
    /// its path.
    fn a_file_in_its_place(home: &Home) -> PathBuf {
        let sessions = home.folder().join(SESSIONS);
        std::fs::write(&sessions, "no folder").expect("a file in its place");
        sessions
    }

    /// A folder that lists again ends that without a restart: the part starts, the hub is told of the sessions
    /// that Hive launched, and the word in the home is gone. The answers to permissions go to it from then on,
    /// and until then to one that holds no session, so that each is said to wait. A part that stopped meanwhile
    /// starts no more, and neither does one whose home is another's by then. The one that starts has the sanitizer
    /// that the daemon gave at first.
    #[test]
    fn a_folder_of_sessions_that_lists_again_starts_the_part() {
        #[derive(Clone, Copy, PartialEq, Debug)]
        enum Meanwhile {
            Nothing,
            Stopped,
            AnotherHome,
        }
        for meanwhile in [
            Meanwhile::Nothing,
            Meanwhile::Stopped,
            Meanwhile::AnotherHome,
        ] {
            let home = Home::new("launching-lists-again").expect("a folder");
            let file = a_file_in_its_place(&home);
            let mut tried = Tried::over(&home, told(true), WAIT);
            assert!(tried.launches().is_none(), "the part runs over no list");
            assert_eq!(tried.takes_answers(), (1, false), "the part is off");
            std::fs::remove_file(&file).expect("the file goes");
            kept(&home, "one", "2.1.4");
            match meanwhile {
                Meanwhile::Nothing => {}
                Meanwhile::Stopped => tried.part.stop(),
                Meanwhile::AnotherHome => tried.stands.store(false, Ordering::SeqCst),
            }
            assert!(
                tried.moves_on(WAIT, || tried.tries_no_more()),
                "{meanwhile:?}: the folder is asked on"
            );
            let starts = meanwhile == Meanwhile::Nothing;
            assert_eq!(tried.off().is_none(), starts, "{meanwhile:?}");
            let given = tried.takes_answers().0;
            assert_eq!(given > 1, starts, "{meanwhile:?}");
            let version = tried.launches().map(|launches| {
                assert_eq!(
                    launches.version(HARNESS, "another"),
                    None,
                    "of a session by hand"
                );
                text(launches.launched_once(HARNESS, SESSION))
            });
            assert_eq!(
                version,
                starts.then(|| Some("2.1.4".to_owned())),
                "{meanwhile:?}"
            );
            let said = tried.said.taken();
            assert!(!said.contains("the seam of the sanitizer"), "{said}");
            tried.part.stop();
        }
    }

    /// A folder that lists as a start looks at it first, and no more as its part does, is asked again as one that
    /// never listed: no start leaves the part off over it until the daemon is started again.
    #[test]
    fn a_folder_of_sessions_that_goes_within_a_start_is_asked_again() {
        let home = Home::new("launching-goes-within").expect("a folder");
        kept(&home, "one", "2.1.4");
        let (sessions, aside) = (home.folder().join(SESSIONS), home.folder().join("aside"));
        let told = told(true);
        *told.at_reader.lock().expect("a hook") = Some(Box::new({
            let (sessions, aside) = (sessions.clone(), aside.clone());
            move || {
                std::fs::rename(&sessions, aside).expect("the folder goes");
                std::fs::write(&sessions, "no folder").expect("a file in its place");
            }
        }));
        let mut tried = Tried::over(&home, told, WAIT);
        let off = tried.off().expect("the part is off");
        assert!(off.again, "it is asked again: {}", off.why);
        std::fs::remove_file(&sessions).expect("the file goes");
        std::fs::rename(&aside, &sessions).expect("the folder comes back");
        assert!(tried.moves_on(WAIT, || tried.tries_no_more()));
        assert_eq!(tried.off(), None, "the part runs");
        tried.part.stop();
    }

    /// The later try takes its readers of the log as it starts the part: a store that gave none while the folder
    /// did not list keeps no part off that gives them then. One that gives none then ends the tries, and the
    /// home says that a restart is needed.
    #[test]
    fn a_later_try_asks_the_store_as_it_starts_the_part() {
        for reads in [true, false] {
            let home = Home::new("launching-later-store").expect("a folder");
            let file = a_file_in_its_place(&home);
            let mut tried = Tried::over(&home, told(false), WAIT);
            assert!(tried.off().expect("the part is off").again);
            tried.told.reads.store(reads, Ordering::SeqCst);
            std::fs::remove_file(&file).expect("the file goes");
            assert!(tried.moves_on(WAIT, || tried.tries_no_more()));
            let why = DOES_NOT_READ.to_owned();
            let off = off::Said { why, again: false };
            assert_eq!(tried.off(), (!reads).then_some(off));
            tried.part.stop();
        }
    }

    /// The stop of the daemon waits for a later try that is under way, and that try starts no part: nothing
    /// changes in the home once the stop returned.
    #[test]
    fn a_stop_waits_for_a_later_try_which_starts_nothing_then() {
        let home = Home::new("launching-stop-within").expect("a folder");
        let file = a_file_in_its_place(&home);
        let mut tried = Tried::over(&home, told(true), WAIT);
        std::fs::remove_file(&file).expect("the file goes");
        kept(&home, "one", "2.1.4");
        let (tries, trying) = mpsc::channel();
        let (go, goes_on) = mpsc::channel::<()>();
        *tried.told.at_reader.lock().expect("a hook") = Some(Box::new(move || {
            let _ = tries.send(());
            let _ = goes_on.recv_timeout(WAIT);
        }));
        assert!(
            tried.moves_on(WAIT, || trying.try_recv().is_ok()),
            "a try is under way"
        );
        assert!(
            tried.launches().is_some(),
            "the hub is told what the folder lists"
        );
        let place = Arc::clone(&tried.part.held);
        let (returns, returned) = mpsc::channel();
        std::thread::scope(|scope| {
            scope.spawn(|| {
                tried.part.stop();
                let _ = returns.send(());
            });
            let deadline = hive_testkit::runner::process::Deadline::after(WAIT);
            while !place.lock().expect("the place").stopped {
                assert!(!deadline.passed(), "the stop never came");
                std::thread::yield_now();
            }
            assert!(
                returned
                    .recv_timeout(std::time::Duration::from_millis(100))
                    .is_err(),
                "the stop does not wait for the try: look at Launching::stop"
            );
            let _ = go.send(());
            returned.recv_timeout(WAIT).expect("the stop returns");
        });
        assert!(
            tried.launches().is_none() && tried.off().is_some(),
            "the try starts the part after the stop: look at Launching::begin"
        );
        assert!(place.lock().expect("the place").held.is_none());
    }

    /// A record that read as the start looked at the folder, and does not read as the part takes its session up:
    /// the part does not hold that session, and the rules are asked of it all the same.
    #[test]
    fn a_record_that_goes_bad_within_a_start_leaves_its_session_a_launched_one() {
        let home = Home::new("launching-goes-bad").expect("a folder");
        let record = kept(&home, SESSION, "2.1.4").join(KEPT);
        let told = told(true);
        *told.at_reader.lock().expect("a hook") = Some(Box::new(move || {
            std::fs::write(record, "{").expect("a record that was cut");
        }));
        let mut tried = Tried::over(&home, told, std::time::Duration::ZERO);
        let launches = tried.launches().expect("the part runs");
        assert_eq!(
            text(launches.version(HARNESS, SESSION)).as_deref(),
            Some("2.1.4"),
            "look at not_taken_over in launching.rs"
        );
        tried.part.stop();
    }

    /// A session whose record was cut, or whose reach is of another build, is still one that this home
    /// launched, by the name of its folder: its hooks are asked of the rules under a version that Hive was
    /// tested with, before the part starts, while it is off and while it runs.
    #[test]
    fn the_rules_are_asked_of_a_session_whose_record_does_not_read() {
        let (cut, foreign) = (
            "0b2d7e90-61c4-4f3a-b8e2-0c9a1d4f7e36",
            "1b2d7e90-61c4-4f3a-b8e2-0c9a1d4f7e36",
        );
        let home = Home::new("launching-unread").expect("a folder");
        std::fs::write(kept(&home, cut, "2.1.4").join(KEPT), "{").expect("a record that was cut");
        let record = kept(&home, foreign, "2.1.4").join(KEPT);
        let text = std::fs::read_to_string(&record).expect("its record");
        let mut other: serde_json::Value = serde_json::from_str(&text).expect("JSON");
        other["reach"] = serde_json::json!(r#"{"of":"another build"}"#);
        std::fs::write(&record, other.to_string()).expect("a reach of another build");
        let no_id = kept(&home, "no-id-of-a-session", "2.1.4");
        std::fs::write(no_id.join(KEPT), "{").expect("a record that was cut");
        // The record of the session of the tests in the folder of another.
        let other = "3b2d7e90-61c4-4f3a-b8e2-0c9a1d4f7e36";
        kept(&home, other, "2.1.4");
        // Read before the part starts, which lets that last session go where it comes to it before its stop: the
        // session has no keeper.
        let before: Arc<dyn Launches> = Arc::new(OfThisHome::kept_in(home.folder()));
        let started = told_of(&home, true).expect("the hub is told of the launches of the part");
        for (launches, when) in [(before, "no part runs"), (started, "the part runs")] {
            let asked = |harness: &str, session: &str| {
                let hook = serde_json::json!({"session_id": session}).to_string();
                known(harness, hook.as_bytes(), None, Some(&*launches))
            };
            for session in [cut, foreign, other] {
                let version = asked(HARNESS, session);
                let version = version.unwrap_or_else(|| panic!("{session} is not asked: {when}"));
                assert!(
                    declaration().tested(&version).is_ok(),
                    "{when}: {version:?}"
                );
                assert_eq!(asked("hive-fake", session), None, "of another harness");
            }
            let by_hand = "2b2d7e90-61c4-4f3a-b8e2-0c9a1d4f7e36";
            assert_eq!(
                asked(HARNESS, by_hand),
                None,
                "of a session by hand: {when}"
            );
            assert_eq!(asked(HARNESS, "no-id-of-a-session"), None, "{when}");
        }
    }

    /// A session whose record does not read stands under the run and the agent of its launch, as the log holds
    /// them, also before the log holds the start of the session. One of which the log says nothing has no tree.
    #[test]
    fn a_session_whose_record_does_not_read_stands_where_the_log_says() {
        let home = Home::new("launching-placed").expect("a folder");
        let another = "0b2d7e90-61c4-4f3a-b8e2-0c9a1d4f7e36";
        for session in [SESSION, another] {
            std::fs::write(kept(&home, session, "2.1.4").join(KEPT), "{").expect("a cut record");
        }
        let mut told = told(true);
        let launch = launch_in(&mut told.store);
        let before = OfThisHome::kept_in(home.folder()).placed_by(&told.store.reader());
        let mut tried = Tried::over(&home, told, std::time::Duration::ZERO);
        let started = tried.launches().expect("the part runs");
        tried.part.stop();
        let before: Arc<dyn Launches> = Arc::new(before);
        for (known, when) in [(before, "no part runs"), (started, "the part runs")] {
            let tree = known.tree(HARNESS, SESSION).unwrap_or_else(|| {
                panic!("{when}: no tree of its launch: look at placed_by in launching.rs")
            });
            assert_eq!((tree.run, tree.agent, tree.session), launch, "{when}");
            assert_eq!(known.tree("hive-fake", SESSION), None, "of another harness");
            assert_eq!(known.tree(HARNESS, another), None, "the log holds none");
            assert!(known.version(HARNESS, another).is_some(), "{when}");
        }
    }

    /// Writes into `store` that Hive launched the session of the tests, and gives where it stands.
    fn launch_in(store: &mut MemoryStore) -> (RunId, AgentId, SessionId) {
        use hive_store::contract::Writer as _;

        let (launch, stands) = a_launch();
        let launch = serde_json::to_string(&launch).expect("JSON");
        store.append(vec![launch]).expect("the store takes it");
        stands
    }

    /// The event by which Hive launched the session of the tests, and where the session stands.
    fn a_launch() -> (Event, (RunId, AgentId, SessionId)) {
        use hive_core::event::EventFields;
        use hive_core::event::session::Launched as LaunchedKind;
        use hive_core::id::NodeId;

        let at = Timestamp::from_unix_millis(1_790_000_000_000).expect("a time");
        let id = ExternalId::from_reported(SESSION).expect("an id");
        let (run, agent, session) = (
            RunId::new(at, [5; RANDOM_BYTES]),
            AgentId::new(at, [6; RANDOM_BYTES]),
            SessionId::derived(&harness(), None, &id),
        );
        let launch = Event::new(EventFields {
            id: EventId::new(at, [1; RANDOM_BYTES]),
            at,
            node: NodeId::new(at, [2; RANDOM_BYTES]),
            source: Source::Hive,
            run: Some(run),
            agent: Some(agent),
            session: Some(session),
            turn: None,
            actor: None,
            data: Data::SessionLaunched(LaunchedKind {
                rotation: None,
                carry: None,
                continues: None,
            }),
        });
        (launch.expect("a launch"), (run, agent, session))
    }

    /// With steer off the part launches nothing, and the keepers of the sessions that run from before are handed
    /// what the sanitizer of the daemon goes by all the same.
    #[test]
    fn the_part_masks_by_the_sanitizer_of_the_daemon_also_while_steer_is_off() {
        let (of_the_daemon, ..) = crate::sanitizer::tests::guarding();
        let mut part = Launching::default();
        assert!(part.seams().sanitizer.is_none(), "nobody told it of one");
        part.masks_by(&of_the_daemon);
        let seams = part.seams();
        assert!(seams.placement.is_none() && seams.program.is_none());
        let given = seams.sanitizer.expect("the part is given the sanitizer");
        let stood = given.stands();
        of_the_daemon.adds(hive_registry::kinds::sanitizer::InForce::default());
        assert_ne!(
            given.stands(),
            stood,
            "it is another than that of the daemon"
        );
    }

    /// A session that the start knew and that the part does not hold is still one that this home launched while
    /// its record is there, and is let go once it is not.
    #[test]
    fn a_session_that_the_part_did_not_take_over_is_still_asked_of_the_rules() {
        let home = Home::new("launching-not-taken").expect("a folder");
        let folder = kept(&home, SESSION, "2.1.4");
        for let_go in [false, true] {
            let mut known = OfThisHome::kept_in(home.folder());
            if let_go {
                std::fs::remove_file(folder.join(KEPT)).expect("it is let go");
            }
            // A part that did not start holds nothing.
            let nothing = Launched::new(Given {
                keeper: Keeper::this_program().expect("this program"),
                observing: Arc::new(Context(Weak::<Told>::new())),
                intake: Arc::new(super::Kept {
                    writer: Weak::<Told>::new(),
                    harness: harness(),
                }),
                entropy: Arc::new(SystemEntropy),
                declaration: declaration(),
                seams: super::super::launched::commands::LaunchSeams::default(),
            })
            .versions();
            known.not_taken_over(home.folder(), &nothing);
            known.held = Some(nothing);
            let version = text(known.version(HARNESS, SESSION));
            assert_eq!(version.as_deref(), (!let_go).then_some("2.1.4"));
        }
    }

    /// A home whose one launched session has a record that does not read holds a session that it launched,
    /// with the part and without it, so its hooks are looked at.
    #[test]
    fn a_home_whose_only_record_does_not_read_holds_a_launched_session() {
        let cut = "0b2d7e90-61c4-4f3a-b8e2-0c9a1d4f7e36";
        let home = Home::new("launching-only-unread").expect("a folder");
        std::fs::write(kept(&home, cut, "2.1.4").join(KEPT), "{").expect("a record that was cut");
        // Looked at before the part starts, which takes the record of a session that ended away.
        let before: Arc<dyn Launches> = Arc::new(OfThisHome::kept_in(home.folder()));
        let started = told_of(&home, true).expect("the hub is told of the launches of the part");
        let hook = serde_json::json!({"session_id": cut}).to_string();
        for (launches, when) in [(before, "no part runs"), (started, "the part runs")] {
            assert!(launches.any(), "{when}");
            let version = known(HARNESS, hook.as_bytes(), None, Some(&*launches));
            assert!(version.is_some(), "its hook is asked of no rule: {when}");
        }
    }

    /// While the part runs the hub is told which sessions it holds, one whose record does not read among them, until
    /// the files of the keeper say that nothing of one runs. Before and after that nobody says it.
    #[test]
    fn what_the_part_holds_is_known_while_it_runs() {
        let cut = "0b2d7e90-61c4-4f3a-b8e2-0c9a1d4f7e36";
        let home = Home::new("launching-holds").expect("a folder");
        let (tested, _) = TESTED[0];
        let (folder, other) = (kept(&home, SESSION, tested), kept(&home, cut, tested));
        let of = |name: &str| {
            let id = ExternalId::from_reported(name).expect("an id");
            SessionId::derived(&harness(), None, &id)
        };
        let (ended, unread) = (of(SESSION), of(cut));
        // The record as a launch keeps it, under the id that Hive makes of the harness's own.
        let record = std::fs::read(folder.join(KEPT)).expect("its record");
        let mut record: Value = serde_json::from_slice(&record).expect("a record");
        record["session"] = json!(ended);
        std::fs::write(folder.join(KEPT), record.to_string()).expect("its record");
        std::fs::write(other.join(KEPT), "{").expect("a record that was cut");
        // A keeper that is gone left the record of a tree. The part goes on asking after it, and the clock of the
        // test stands.
        for folder in [&folder, &other] {
            for name in [TREE, ERRORS] {
                std::fs::write(folder.join(name), "{}").expect("a file of the keeper");
            }
        }
        assert_eq!(OfThisHome::kept_in(home.folder()).held(), None, "no part");
        let told = Arc::new(told(true));
        let writer: Arc<dyn Write> = Arc::clone(&told) as Arc<dyn Write>;
        let at = Timestamp::from_unix_millis(1_790_000_000_000).expect("a time");
        let clock: Arc<dyn Clock> = Arc::new(SimulatedClock::new(at));
        let (diagnostics, queue) = Diagnostics::new();
        let (says, said) = mpsc::channel();
        queue.write_to(Said(says)).expect("the log is written");
        let mut part = Launching::default();
        part.start(&With {
            home: home.folder(),
            diagnostics: &diagnostics,
            writer: &writer,
            clock: &clock,
            port: 0,
            log: told.as_ref(),
            grace: std::time::Duration::ZERO,
        })
        .expect("the part starts");
        let launches = told
            .launches
            .lock()
            .unwrap_or_else(PoisonError::into_inner)
            .take();
        let launches = launches.expect("the hub is told");
        assert_eq!(launches.held(), Some(BTreeSet::from([unread, ended])));
        assert!(launches.beginning().is_empty(), "nothing is launched");
        let begins = |session, begins| {
            let place = part.held.lock().unwrap_or_else(PoisonError::into_inner);
            let held = place.held.as_ref().expect("the part runs");
            held.launched.begins(session, begins);
        };
        begins(ended, Begins::NotYet);
        begins(unread, Begins::Under { id: 7, start: 1 });
        let under = BTreeMap::from([
            (ended, Begins::NotYet),
            (unread, Begins::Under { id: 7, start: 1 }),
        ]);
        assert_eq!(launches.beginning(), under, "as far as the part says");
        // The part looks once at the session, beside this test, and then not before the clock moves. A look at files that
        // the test took away already would let the session go.
        let mut said = std::iter::from_fn(|| said.recv_timeout(WAIT).ok());
        let looked = said.any(|line| line.contains("the session is kept"));
        assert!(looked, "the part looks at nothing");
        // What a keeper takes away as it ends, once nothing of the session runs.
        for (folder, stays) in [(&folder, vec![unread]), (&other, vec![])] {
            std::fs::remove_file(folder.join(TREE)).expect("no tree runs");
            assert_eq!(launches.held(), Some(stays.into_iter().collect()));
            // Its memory holds both until its next start, whatever the files say.
            assert_eq!(launches.holds(), Some(BTreeSet::from([unread, ended])));
        }
        // A keeper that is gone took nothing away, and neither did one that did not start the harness yet.
        std::fs::write(folder.join(REACH), "{}").expect("the reach of a keeper");
        assert_eq!(launches.held(), Some(BTreeSet::from([ended])));
        std::fs::remove_file(folder.join(REACH)).expect("it is taken away");
        std::fs::remove_file(folder.join(ERRORS)).expect("it stands no more");
        assert_eq!(launches.held(), Some(BTreeSet::from([ended])));
        let (sessions, aside) = (home.folder().join(SESSIONS), home.folder().join("aside"));
        assert!(launches.are_kept(), "the folder of the sessions is there");
        std::fs::rename(&sessions, &aside).expect("it is taken away");
        assert!(!launches.are_kept(), "it is away");
        std::fs::rename(&aside, &sessions).expect("it is brought back");
        part.stop();
        assert_eq!(launches.held(), None, "the part stopped");
        assert_eq!(launches.holds(), None, "the part stopped");
        assert!(launches.beginning().is_empty(), "nobody says it");
    }

    /// A writer that keeps what the part tells the hub of its launches, and an empty log, or one that does
    /// not read.
    struct Told {
        launches: Mutex<Option<Arc<dyn Launches>>>,
        store: MemoryStore,
        reads: AtomicBool,
        /// Runs once, as the first reader of the log is asked for: after a start listed the folder of the
        /// sessions and before its part does.
        at_reader: Mutex<Option<Box<dyn FnOnce() + Send>>>,
        /// Whether the hub was told who answers the commands.
        steered: AtomicBool,
        /// What takes the answers to permissions, each that the hub was given.
        answers: Mutex<Vec<Arc<dyn HeldSessions>>>,
    }

    /// A sink of the daemon's log that hands each piece to the test.
    struct Said(mpsc::Sender<String>);

    impl io::Write for Said {
        fn write(&mut self, bytes: &[u8]) -> io::Result<usize> {
            let _ = self.0.send(String::from_utf8_lossy(bytes).into_owned());
            Ok(bytes.len())
        }

        fn flush(&mut self) -> io::Result<()> {
            Ok(())
        }
    }

    impl Write for Told {
        fn write(&self, _: PartJob) -> Result<(), NotWritten> {
            Err(NotWritten::Lost)
        }

        fn hand(&self, _: Handing) -> Result<Observed, NotWritten> {
            Err(NotWritten::Lost)
        }

        fn launched_by(&self, launches: Arc<dyn Launches>) {
            *self.launches.lock().unwrap_or_else(PoisonError::into_inner) = Some(launches);
        }

        fn steered_by(&self, _: Box<dyn Serve>) {
            self.steered.store(true, Ordering::SeqCst);
        }

        fn answers_into(&self, sessions: Arc<dyn HeldSessions>) {
            let mut answers = self.answers.lock().unwrap_or_else(PoisonError::into_inner);
            answers.push(sessions);
        }

        fn ask_shadow(&self) {}

        fn flight(&self) -> Arc<Flight> {
            Arc::default()
        }

        fn reader(&self) -> io::Result<Box<dyn Reader>> {
            Log::reader(self)
        }
    }

    impl Log for Told {
        fn reader(&self) -> io::Result<Box<dyn Reader>> {
            let mut at_reader = (self.at_reader.lock()).unwrap_or_else(PoisonError::into_inner);
            let first = at_reader.take();
            drop(at_reader);
            if let Some(first) = first {
                first();
            }
            if !self.reads.load(Ordering::SeqCst) {
                return Err(io::Error::other(DOES_NOT_READ));
            }
            Ok(Box::new(self.store.reader()))
        }

        fn watch(&self) -> Watch {
            Growth::new(None).watch()
        }

        fn known(&self) -> Known {
            Known {
                zone: "UTC".into(),
                prices: hive_testkit::runner::bench::prices(Timestamp::MIN),
                world: World::default(),
            }
        }
    }

    /// Why the store of a test does not read.
    const DOES_NOT_READ: &str = "the store of the test does not read";

    /// A writer and a log of a test, which reads where `reads` says so.
    fn told(reads: bool) -> Told {
        let at = Timestamp::from_unix_millis(1_790_000_000_000).expect("a time");
        Told {
            launches: Mutex::default(),
            store: MemoryStore::new(StoreId::new(Draw::given(at, [7; RANDOM_BYTES]))),
            reads: AtomicBool::new(reads),
            at_reader: Mutex::default(),
            steered: AtomicBool::default(),
            answers: Mutex::default(),
        }
    }

    /// The part started over `home`, which stands as `stands` says, and stopped: what it told the hub
    /// of its launches.
    fn told_of(home: &Home, stands: bool) -> Option<Arc<dyn Launches>> {
        started_over(home, stands, true).0
    }

    /// [`told_of`] over a store that `reads`, and what the part said in the daemon's log.
    fn started_over(home: &Home, stands: bool, reads: bool) -> (Option<Arc<dyn Launches>>, String) {
        let at = Timestamp::from_unix_millis(1_790_000_000_000).expect("a time");
        let told = Arc::new(told(reads));
        let (diagnostics, queue) = Diagnostics::new();
        let (says, said) = mpsc::channel();
        queue.write_to(Said(says)).expect("the log is written");
        let writer: Arc<dyn Write> = Arc::clone(&told) as Arc<dyn Write>;
        let clock: Arc<dyn Clock> = Arc::new(SimulatedClock::new(at));
        let mut part = Launching::default();
        let stands: Stands = Arc::new(move || stands);
        part.home_stands(&stands);
        part.start(&With {
            home: home.folder(),
            diagnostics: &diagnostics,
            writer: &writer,
            clock: &clock,
            port: 0,
            log: told.as_ref(),
            grace: std::time::Duration::ZERO,
        })
        .expect("the part starts");
        part.stop();
        // The log ends with the last who may say anything in it.
        drop((part, diagnostics));
        let said = std::iter::from_fn(|| said.recv_timeout(WAIT).ok()).collect();
        let mut launches = told.launches.lock().unwrap_or_else(PoisonError::into_inner);
        (launches.take(), said)
    }

    /// A prompt that an earlier daemon kept is sent at the start only where steer is on in this one. Its session
    /// runs no more, so that it reaches nobody either way, and the log says which of the two it was.
    #[test]
    fn a_kept_prompt_is_tried_after_a_restart_only_where_steer_is_on() {
        for is_on in [true, false] {
            let home = Home::new("launching-lets").expect("a folder");
            let (tested, _) = TESTED[0];
            let folder = kept(&home, SESSION, tested).join(PENDING);
            let Hubbed { mut hub, .. } = hub_with(7, |mut parts, token| {
                parts.door.steer = is_on;
                let given = hub::Given {
                    token: Some(token),
                    ..hub::Given::default()
                };
                Hub::with(parts, given)
            });
            let at = Timestamp::from_unix_millis(1_790_000_000_000).expect("a time");
            // An event stands for the record of the prompt, which the log has to hold.
            let (launch, _) = a_launch();
            let record = launch.id;
            let launch = serde_json::to_string(&launch).expect("JSON");
            hub.grow(vec![launch]).expect("the log grows");
            let prompt = Pending::Prompt {
                event: record,
                text: "Go on.".to_owned(),
                prompt: ExternalId::from_reported("p-1").expect("an id"),
                person: true,
            };
            std::fs::create_dir_all(&folder).expect("the folder of what is left to do");
            let prompt = serde_json::to_vec(&prompt).expect("JSON");
            std::fs::write(folder.join("1-prompt.json"), prompt).expect("the prompt is kept");

            let (diagnostics, queue) = Diagnostics::new();
            let (says, said) = mpsc::channel();
            queue.write_to(Said(says)).expect("the log is written");
            let hub = Arc::new(Mutex::new(hub));
            let writer: Arc<dyn Write> = Arc::new(Through(Arc::clone(&hub)));
            let clock: Arc<dyn Clock> = Arc::new(SimulatedClock::new(at));
            let mut part = Launching::default();
            part.start(&With {
                home: home.folder(),
                diagnostics: &diagnostics,
                writer: &writer,
                clock: &clock,
                port: 0,
                log: &*hub,
                grace: WAIT,
            })
            .expect("the part starts");
            let mut log = String::new();
            while !log.contains("the prompt") {
                log += &said.recv_timeout(WAIT).expect("the prompt is said");
            }
            part.stop();
            let held_back = log.contains("the daemon lets no prompt into a session now");
            assert_eq!(held_back, !is_on, "{log}");
        }
    }

    /// The most that a test waits for the daemon's log to end, which a test that passes never reaches.
    const WAIT: std::time::Duration = std::time::Duration::from_secs(30);

    /// While the part is off the hub goes on with what the start read of the launches. Each command of a
    /// session is refused with the reason and writes nothing, and the hooks of a launched session are of its
    /// launch: they open no run, as those of a session that the person started by hand do.
    #[test]
    fn while_the_part_is_off_its_commands_are_refused_and_its_sessions_stay_launched() {
        let home = Home::new("launching-off-hub").expect("a folder");
        kept(&home, "one", "2.1.4");
        let launches: Arc<dyn Launches> = Arc::new(OfThisHome::kept_in(home.folder()));
        let Hubbed { hub, token, page } = hub_with(7, |mut parts, token| {
            parts.door.steer = true;
            let given = hub::Given {
                token: Some(token),
                launches: Some(launches),
                ..hub::Given::default()
            };
            Hub::with(parts, given)
        });
        let hub = Arc::new(Mutex::new(hub));
        let writer: Arc<dyn Write> = Arc::new(Through(Arc::clone(&hub)));
        let clock = hub.lock().unwrap_or_else(PoisonError::into_inner).clock();
        let mut part = Launching::default();
        part.start(&With {
            home: home.folder(),
            diagnostics: &Diagnostics::new().0,
            writer: &writer,
            clock: &clock,
            port: 0,
            log: &told(false),
            grace: std::time::Duration::ZERO,
        })
        .expect("the daemon starts without the part");
        drop((part, writer));
        let hub = Arc::try_unwrap(hub).unwrap_or_else(|_| panic!("the part holds the hub"));
        let hub = hub.into_inner().unwrap_or_else(PoisonError::into_inner);
        let mut hubbed = Hubbed { hub, token, page };
        let bearer = hubbed.token.clone();
        let id = "019af463-8f9b-7001-8203-04050607080a";
        for path in [
            "/v1/sessions".to_owned(),
            format!("/v1/sessions/{id}/prompt"),
            format!("/v1/sessions/{id}/interrupt"),
            format!("/v1/sessions/{id}/stop"),
        ] {
            let more = [("Hive-Command", id), ("Content-Type", "application/json")];
            let answer = hubbed.ask("POST", &path, &bearer, &more, b"{}");
            let body = String::from_utf8_lossy(&answer.body).into_owned();
            assert_eq!(answer.status, 422, "{path}: {body}");
            assert!(
                body.contains(DOES_NOT_READ),
                "{path} says no reason: {body}"
            );
        }
        assert!(
            hubbed.texts().is_empty(),
            "a refused command wrote an event"
        );
        for (point, more) in [
            ("SessionStart", r#","source":"startup""#),
            ("UserPromptSubmit", r#","prompt":"Pick the apples.""#),
        ] {
            let input = format!(
                r#"{{"hook_event_name":"{point}","session_id":"{SESSION}","prompt_id":"p1","cwd":"/work/shop"{more}}}"#
            );
            let answer = hubbed.ask("POST", "/hooks/claude-code", &bearer, &[], input.as_bytes());
            assert_eq!(answer.status, 200, "{point}");
        }
        let mut turns = 0;
        for text in &hubbed.texts() {
            let event: serde_json::Value = serde_json::from_str(text).expect("JSON");
            let kind = event["kind"].as_str().expect("a kind");
            // The folder of the hooks is a workspace of the installation, in no run.
            if kind == "workspace.recorded" {
                continue;
            }
            assert_ne!(kind, "run.started", "a run beside that of the launch");
            for of in ["run", "agent", "session"] {
                assert_eq!(event[of], id, "{of} of another than the launch: {text}");
            }
            turns += usize::from(kind == "turn.started");
        }
        assert_eq!(turns, 1, "the prompt of the session is in the log");
    }

    /// A part that does not start, here since the store does not read, ends no start of the daemon: it says
    /// so, and the hub goes on with what it knew of the sessions that the home held. The file of the home
    /// says why for as long as that daemon runs and its part is off.
    #[test]
    fn a_part_that_does_not_start_stays_off_and_says_so() {
        let home = Home::new("launching-off").expect("a folder");
        kept(&home, "one", "2.1.4");
        let (launches, said) = started_over(&home, true, false);
        assert!(launches.is_none(), "the hub is told of a part that is off");
        assert!(
            said.contains(&format!(
                "until the next start of the daemon: {DOES_NOT_READ}"
            )),
            "{said}"
        );
        let why = DOES_NOT_READ.to_owned();
        assert_eq!(
            off::said(home.folder()),
            Some(off::Said { why, again: false })
        );
        let word = home.folder().join(off::OFF_FILE);
        let text = std::fs::read_to_string(&word).expect("the word");
        let mut gone: serde_json::Value = serde_json::from_str(&text).expect("JSON");
        gone["made"] = serde_json::json!(1);
        std::fs::write(&word, gone.to_string()).expect("the word of a daemon that is gone");
        assert_eq!(off::said(home.folder()), None, "of a daemon that is gone");
        std::fs::write(&word, text).expect("the word again");
        assert!(
            started_over(&home, true, true).0.is_some(),
            "the part starts"
        );
        assert!(!word.exists(), "the word stays though the part runs");
    }

    /// A part whose home is another's by its start, or gone, takes up no session there and changes
    /// nothing of one.
    #[test]
    fn the_part_takes_no_session_of_a_home_that_is_another_s() {
        let home = Home::new("launching-another").expect("a folder");
        let folder = kept(&home, "one", "2.1.4");
        let text = std::fs::read_to_string(folder.join(KEPT)).expect("its record");
        let told = Arc::new(self::told(true));
        let writer: Arc<dyn Write> = Arc::clone(&told) as Arc<dyn Write>;
        let clock: Arc<dyn Clock> = Arc::new(SimulatedClock::new(Timestamp::MIN));
        let mut part = Launching::default();
        let gone: Stands = Arc::new(|| false);
        part.home_stands(&gone);
        part.start(&With {
            home: home.folder(),
            diagnostics: &Diagnostics::new().0,
            writer: &writer,
            clock: &clock,
            port: 0,
            log: told.as_ref(),
            grace: std::time::Duration::ZERO,
        })
        .expect("the daemon goes on to its stop");
        let launches = told.launches.lock().unwrap_or_else(PoisonError::into_inner);
        assert!(launches.is_none(), "the hub is told of it");
        assert!(
            told.steered.load(Ordering::SeqCst),
            "its commands get no reason"
        );
        let after = std::fs::read_to_string(folder.join(KEPT)).expect("the record stays");
        assert_eq!(after, text);
    }

    /// The part tells the hub of its launches as it starts. A session that it holds no more is
    /// ruled no more, since the person may have taken it up by hand, and a hook of it in the spool
    /// is still known for one of a session that this home launched.
    #[test]
    fn a_session_that_the_part_let_go_is_known_for_the_hooks_of_the_spool_alone() {
        let home = Home::new("launching-told").expect("a folder");
        kept(&home, "one", "2.1.4");
        let launches = told_of(&home, true).expect("the hub is told of the launches of the part");
        assert_eq!(text(launches.version(HARNESS, SESSION)), None);
        assert_eq!(
            text(launches.launched_once(HARNESS, SESSION)),
            Some("2.1.4".to_owned())
        );
        assert_eq!(text(launches.launched_once("hive-fake", SESSION)), None);
    }

    /// A hub of a home whose vault guards [`GUARDED`] where it is `guarded`, with a turn of the
    /// session of the tests in which the call `t1` of a tool of that name stands open.
    fn with_a_call(guarded: Option<HomeSanitizer>) -> Hubbed {
        let mut hubbed = hub_with(7, |mut parts, token| {
            parts.door.steer = true;
            let given = hub::Given {
                token: Some(token),
                guard: guarded,
                ..hub::Given::default()
            };
            Hub::with(parts, given)
        });
        let bearer = hubbed.token.clone();
        for (point, more) in [
            ("SessionStart", json!({ "source": "startup" })),
            ("UserPromptSubmit", json!({ "prompt": VALUE })),
            (
                "PreToolUse",
                json!({
                    "tool_name": format!("mcp__{TOOL}__read"), "tool_use_id": "t1",
                    "tool_input": { "command": VALUE },
                }),
            ),
        ] {
            let mut input = json!({
                "hook_event_name": point, "session_id": SESSION, "prompt_id": "p1", "cwd": "/srv/shop",
            });
            for (key, value) in more.as_object().expect("an object") {
                input[key] = value.clone();
            }
            let (path, input) = ("/hooks/claude-code", input.to_string());
            let answer = hubbed.ask("POST", path, &bearer, &[], input.as_bytes());
            assert_eq!(answer.status, 200, "{point}");
        }
        hubbed
    }

    /// Gives `does` the daemon's context and intake over the hub of `hubbed`, as the part of the launched
    /// sessions has them.
    fn as_the_part(hubbed: Hubbed, does: impl FnOnce(&Context, &super::Kept)) -> Hubbed {
        let Hubbed { hub, token, page } = hubbed;
        let hub = Arc::new(Mutex::new(hub));
        let writer: Arc<dyn Write> = Arc::new(Through(Arc::clone(&hub)));
        let intake = super::Kept {
            writer: Arc::downgrade(&writer),
            harness: harness(),
        };
        does(&Context(Arc::downgrade(&writer)), &intake);
        drop(writer);
        let hub = Arc::into_inner(hub).expect("no part holds it any more");
        let hub = hub.into_inner().unwrap_or_else(PoisonError::into_inner);
        Hubbed { hub, token, page }
    }

    /// What the control makes of `line`, a line of the stream of the session of the tests.
    fn said_in(context: &Context, line: &Value) -> Observed {
        let (declaration, line) = (declaration(), line.to_string());
        let id = ExternalId::from_reported(SESSION).expect("an id");
        let observed = context.read(line.as_bytes(), &mut |cx, line| {
            let input = Input::new(&Source::LaunchStream, line);
            stream::observe(&declaration, input, &id, cx)
        });
        observed.expect("the daemon observes")
    }

    /// The spawn and the seams of a control that takes one session up again and starts none. It holds what
    /// takes the lines of the session.
    #[derive(Default)]
    struct TakenUp(Mutex<Option<Arc<dyn Lines>>>);

    impl Spawn for TakenUp {
        fn version(&self, _: &Path, _: &EnvPlan) -> io::Result<Option<String>> {
            Ok(None)
        }

        fn start(&self, _: &Plan, _: Arc<dyn Lines>) -> io::Result<String> {
            Err(io::Error::other("it starts no session"))
        }

        fn send(&self, _: &str, _: &str) -> io::Result<()> {
            Ok(())
        }

        fn end(&self, _: &str) -> io::Result<()> {
            Ok(())
        }

        fn written(&self, _: &str) -> io::Result<u64> {
            Ok(0)
        }

        fn attach(&self, _: &str, _: u64, lines: Arc<dyn Lines>) -> io::Result<()> {
            *self.0.lock().expect("no test panicked") = Some(lines);
            Ok(())
        }
    }

    impl Logins for TakenUp {
        fn login(&self, _: Option<&AccountRef>) -> io::Result<Login> {
            Err(io::Error::other("it starts no session"))
        }
    }

    impl Definitions for TakenUp {
        fn definition(&self, _: &hive_adapter::Launch) -> io::Result<Definition> {
            Err(io::Error::other("it starts no session"))
        }
    }

    /// The daemon's intake as the sink of the session of the tests.
    struct OfTheSession(super::Kept);

    impl Sink for OfTheSession {
        fn take(&self, observed: Observed) {
            let id = ExternalId::from_reported(SESSION).expect("an id");
            let session = SessionId::derived(&harness(), None, &id);
            (self.0.take(session, observed)).expect("the line is kept");
        }
    }

    /// Gives `lines` of the session of the tests to the control of the adapter, over the daemon's own context
    /// and intake.
    fn through_the_control(context: &Context, intake: &super::Kept, lines: &[Value]) {
        let spawn = Arc::new(TakenUp::default());
        let control = ClaudeControl::new(
            declaration(),
            Seams {
                spawn: Arc::clone(&spawn) as Arc<dyn Spawn>,
                logins: Arc::clone(&spawn) as Arc<dyn Logins>,
                definitions: Arc::clone(&spawn) as Arc<dyn Definitions>,
                program: PathBuf::new(),
                sessions: PathBuf::new(),
                hook: Hook {
                    binary: PathBuf::new(),
                    home: PathBuf::new(),
                },
                managed: Vec::new(),
                observing: Arc::new(Context(context.0.clone())),
            },
        );
        let reach = json!({ "session": SESSION, "version": TESTED[0].0, "process": "one" });
        let sink = OfTheSession(super::Kept {
            writer: intake.writer.clone(),
            harness: harness(),
        });
        control
            .reattach(&Reach::new(reach.to_string()), Arc::new(sink))
            .expect("the session is taken up");
        let to = spawn.0.lock().expect("no test panicked").clone();
        let (to, mut at) = (to.expect("a reader of the lines"), 0);
        for line in lines {
            let line = line.to_string();
            to.line(at, line.as_bytes());
            at += line.len() as u64 + 1;
        }
    }

    /// The sanitizer of a home whose vault guards [`GUARDED`].
    fn guard() -> (HomeSanitizer, Arc<sanitizer::tests::Told>) {
        let (sanitizer, told, _) = guarding();
        told.guards(&GUARDED);
        sanitizer.ready();
        (sanitizer, told)
    }

    /// The first line of the stream, with `model` as the model.
    fn init(model: &str) -> Value {
        json!({
            "type": "system", "subtype": "init", "session_id": SESSION, "model": model,
            "cwd": format!("/srv/{VALUE}/shop"), "tools": ["Bash", VALUE, SPELT], "skills": [SPELT],
            "claude_code_version": TESTED[0].0,
        })
    }

    /// A prompt, the input of a tool, its answer and a request of the stream of a launched session reach the
    /// log as those of a hook do: with no value of the vault, also where an id is stored in another spelling
    /// than it came, and with nothing lost. The call of the request is found by its name in the log, and its
    /// words, which hold a value, are not kept.
    #[test]
    fn what_the_stream_of_a_session_says_stands_in_the_log_with_no_value_of_the_vault() {
        let tool = format!("mcp__{TOOL}__read");
        let said = |content: Value| json!({ "type": "user", "message": { "role": "user", "content": content } });
        let lines = [
            init(&format!("m-{VALUE}")),
            said(json!(VALUE)),
            json!({ "type": "control_request", "request_id": "r1", "request": {
                "subtype": "can_use_tool", "tool_name": tool, "tool_use_id": "t1",
                "input": { "command": VALUE },
            } }),
            said(json!([{ "type": "tool_result", "tool_use_id": "t1", "content": SPELT }])),
            json!({
                "type": "system", "subtype": "permission_denied", "session_id": SESSION,
                "tool_name": tool, "tool_use_id": "t1", "message": VALUE,
            }),
        ];
        let mut kinds: Vec<Vec<Value>> = Vec::new();
        for guarded in [false, true] {
            let hubbed = with_a_call(guarded.then(|| guard().0));
            let hubbed = as_the_part(hubbed, |context, intake| {
                through_the_control(context, intake, &lines);
            });
            let texts = hubbed.texts();
            let planted = texts.iter().filter(|text| text.contains("planted")).count();
            assert_eq!(planted == 0, guarded, "{texts:#?}");
            // The value in the prompt and in the call is said by events of its own, and raises an item.
            let of_a_secret = |event: &Value| {
                let kind = event["kind"].as_str().expect("a kind");
                kind.starts_with("secret.") || event["data"]["kind"]["kind"] == "secret"
            };
            let events: Vec<Value> = (texts.iter())
                .map(|text| serde_json::from_str(text).expect("an event"))
                .filter(|event| !of_a_secret(event))
                .collect();
            let of = |kind: &str| {
                events
                    .iter()
                    .filter(|event| event["kind"] == kind)
                    .collect::<Vec<_>>()
            };
            assert_eq!(of("permission.requested").len(), 1, "guarded: {guarded}");
            assert_eq!(of("needs_you.raised").len(), 1, "guarded: {guarded}");
            let given = of("session.given");
            let of_the_stream = given
                .iter()
                .find(|event| event["source"] == "launch_stream");
            let given = of_the_stream
                .expect("the stream gives the tools")
                .to_string();
            assert_eq!(given.contains(HANDLE), guarded, "{given}");
            // The words of a call that hold a value are no body and give no report.
            assert_eq!(of("permission.reported").len(), 0, "guarded: {guarded}");
            kinds.push(events.iter().map(|event| event["kind"].clone()).collect());
        }
        assert_eq!(kinds[0], kinds[1], "no event is lost");
    }

    /// A line that was read while the sanitizer was closed is said unchecked, also where it is open once the
    /// line is taken, as that of a hook is. A value that the vault holds only then is masked as well. So is one
    /// that is given again, since it was not kept at first.
    #[test]
    fn a_line_that_was_read_under_a_closed_sanitizer_is_said_unchecked() {
        let (sanitizer, told) = guard();
        let hubbed = with_a_call(Some(sanitizer.clone()));
        told.closes(Some("the key is out of reach"));
        told.guards(&[(HANDLE, VALUE)]);
        sanitizer.ready();
        let hubbed = as_the_part(hubbed, |context, intake| {
            let observed = said_in(context, &init(&format!("m-{TOOL}")));
            told.closes(None);
            told.guards(&GUARDED);
            sanitizer.ready();
            let session = observed.seen[0].session;
            let keeps_nothing: Arc<dyn Write> = Arc::new(self::told(true));
            let first = super::Kept {
                writer: Arc::downgrade(&keeps_nothing),
                harness: harness(),
            };
            let not = first.take(session, observed.clone());
            not.expect_err("a writer that serves no hub keeps no line");
            intake.take(session, observed).expect("the line is kept");
        });
        let texts = hubbed.texts();
        // The prompt of the hook before is a secret that is known, so it is another event of this kind.
        let unchecked =
            |text: &&String| text.contains("secret.passed") && text.contains(r#""secret":null"#);
        assert_eq!(texts.iter().filter(unchecked).count(), 1, "{texts:#?}");
        assert!(
            texts.iter().all(|text| !text.contains("planted")),
            "{texts:#?}"
        );
    }

    /// What was withheld of a line is said once, also where the line is given again, and nothing is said of a
    /// line of which the log takes nothing. A text that the log of the daemon names holds no value.
    #[test]
    fn what_is_withheld_of_a_line_is_said_once() {
        let mut hubbed = with_a_call(Some(guard().0));
        let queue = hubbed.hub.own_queue();
        let deep = format!("\\{}", "x5c".repeat(40));
        as_the_part(hubbed, |context, intake| {
            let agent = json!({ "type": "assistant", "message": { "content": deep } });
            for (line, count) in [(agent, 0), (init(&deep), 1)] {
                let observed = said_in(context, &line);
                let session = observed.seen[0].session;
                let mut again = READ.with_borrow(Clone::clone).expect("the line was read");
                let given = [again.once(), again.once()].map(|read| read.into_parts().1.is_some());
                assert_eq!(given, [count == 1, false]);
                intake.take(session, observed).expect("the line is kept");
                assert!(
                    READ.with_borrow(Option::is_none),
                    "a line that is kept is read no more"
                );
                let said = queue.taken();
                assert_eq!(said.matches("was read in part").count(), count, "{said}");
            }
            assert_eq!(
                context.masked(&format!("call {VALUE}")),
                format!("call {HANDLE}")
            );
            assert_eq!(context.masked("call-1"), "call-1");
            let gone = Context(Weak::<Told>::new());
            assert_eq!(gone.masked("call-1"), "", "nothing says what it holds");
        });
    }

    /// A line of which nothing is left for the log is said to be withheld, as an input of a hook is: here a
    /// value that is a piece of JSON itself takes the marks of the line. The same lines give their events
    /// where the vault guards nothing.
    #[test]
    fn a_line_that_is_withheld_as_a_whole_is_said() {
        const MARKS: &str = "},{},{},{},{},{";
        let filled = json!([{}, {}, {}, {}, {}, {}, {}]);
        let mut starts = init("m-1");
        starts["tools"] = filled.clone();
        let denies = json!({
            "type": "system", "subtype": "permission_denied", "session_id": SESSION,
            "tool_name": format!("mcp__{TOOL}__read"), "tool_use_id": "t1", "more": filled,
        });
        for guarded in [false, true] {
            let (sanitizer, told, _) = guarding();
            told.guards(if guarded { &[(HANDLE, MARKS)] } else { &[] });
            sanitizer.ready();
            let mut hubbed = with_a_call(Some(sanitizer));
            let queue = hubbed.hub.own_queue();
            for line in [&starts, &denies] {
                let had = hubbed.texts().len();
                hubbed = as_the_part(hubbed, |context, intake| {
                    through_the_control(context, intake, std::slice::from_ref(line));
                });
                assert_eq!(hubbed.texts().len() > had, !guarded, "{line}");
                let said = queue.taken().matches("was read in part").count();
                assert_eq!(said, usize::from(guarded), "{line}");
            }
        }
    }
}
