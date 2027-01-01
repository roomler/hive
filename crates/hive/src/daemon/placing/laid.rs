//! What is read of the disk for the call of a worker, or of a script that starts some, before the hub
//! takes its hook ([`Reading`]).
//!
//! The job of a hook runs on the one thread that writes the log, and the hub answers under one lock. So
//! neither reads what the files of a place say: the listener does, on a thread that may block, with
//! nothing held.
//!
//! 1. It asks the input for the few members that say whether it is of such a call ([`Call::of`]). Most
//!    inputs are not, and cost a look at their bytes.
//! 2. The hub says in which place the session runs, where its list holds the rule of the router or one of
//!    the file that can match the call and reads what a worker starts on, and is asked about the session: this
//!    home launched it, in a version that Hive was tested with.
//! 3. The files are read ([`Reading::read`]), and the hub takes the hook with what they say ([`Laid`]). After
//!    them the places of the runs are read that the daemon has not asked yet ([`super::learning`]).
//!
//! The job takes what was read for the place that the session runs in ([`Laid::is_of`]), and reads nothing
//! by itself, whatever was not read: every hook of every session would wait for it. Where the list held no such rule
//! when the hook came, the files are as those that came too late. Where the session moved in the moment between, the
//! router is not asked either, and the call says that its session came to its folder a moment ago. A hook of the spool
//! has them read by the drain, before it hands the hook over.
//!
//! **A read has an end.** The harness waits for the answer, and the person's other rules stand at the same
//! call. So the hook waits for the files for half of the time that its answer has ([`Ahead`]). What was not
//! read by then is late ([`Laid::Late`]): the router is not asked, the other rules answer as ever, and the
//! call says that nothing held its worker, whose price is held for the next one (`super::desk`). The read
//! goes on by itself until it ends, and where [`MOST_UNDER_WAY`] do, the next one is late at once.
//!
//! **A place that nobody can ask is not a place without files.** The log leaves a value of the vault out of the name
//! of a folder, so the files are asked for by the folder as it came (`super::came`), which a hook before said or
//! this one does. Where nobody knows it, where the log holds no folder of the session, and where the folder is gone
//! with all that could say what held it, the router is not asked either, and the answer says which of these it was
//! ([`Laid::Unknown`]).
//!
//! **A launch** is read for in the same way, as its request comes: the folder that the files of its project
//! declare on this node (`super::launch::folder`), and then what the files say there. Where there is no such
//! folder nothing more is read, and the launch says why ([`Laid::Nowhere`]). Nobody else waits for it, so it
//! waits longer ([`LAUNCH_WAITS`]). The folder is the one that a file names, so it is the one that the disk has,
//! in whichever spelling the launch names it (`super::launch::among`).
//! Where it joins a run, a run above that one may have a cap that only a file in its own folder says. So the
//! places of those of whose projects no file was read are read then too ([`Others::above`]).
//!
//! **A launch into a checkout that the daemon has not read** is held by what a session would be that started there now. So
//! once its folder is known, by a file that was read, by the command that sent the launch or by the log ([`ToLaunch::folder`]),
//! the checkouts that hold it are looked for, as a hook has them looked for, and all that is read for the
//! launch is read with them (`defined/tried.rs`). Nothing of that is the daemon's: it takes them up once the launch is in
//! the log, and a launch that is refused leaves none ([`Said::tried`]). A run that the log has in that folder is
//! asked for by itself. Where the look gets no answer, the launch is late.
//!
//! **What the folder and the profile of a launch bring** is asked in the same reading ([`Looks`]), of each profile
//! on which the launch may be placed, since a look may go through thousands of files. The job takes the answer for
//! the profile on which it placed the launch ([`Looked`]).
//!
//! **A confirmation of the standing rules** has its folders asked for in the same way ([`Falls`]): those that it takes from a
//! project, at each of which another rule may answer then. The person waits as long as for a launch, and where a drive gave no
//! answer by then, nothing is confirmed.
//!
//! **The places of the other runs keep no call from its judge.** Where they are not read in that time, or
//! another reading is at them, the router judges the worker by what is known ([`SoFar`]), and the coordinator
//! reads that the budgets may lack what was spent there.

use std::cell::OnceCell;
use std::collections::{BTreeMap, BTreeSet};
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicUsize, Ordering};
use std::sync::{Arc, Mutex, PoisonError, mpsc};
use std::thread;
use std::time::Duration;

use hive_api::contract::inbox::FallingFolder;
use hive_core::id::{AccountId, ExternalId, NodeId, ProjectId, RunId, WorkspaceId};
use hive_core::place::Folder;
use hive_core::placement::Tier;
use hive_registry::registry::Snapshot;
use hive_store::contract::Reader;
use hive_store::ingest::places::Resolve;
use hive_store::projections::tree::places::Place;
use serde::Deserialize;

use super::files::{Grounds, Stands};
use super::launch::{among, folder};
use super::learning::Learning;
use super::step::{ASKED, config_of};
use super::types::Types;
use super::worker::NoFacts;
use crate::daemon::defined::Tried;
use crate::daemon::hub::Checkouts;
use crate::daemon::inbox::confirmed::Falling;
use crate::daemon::picture::Reported;
use crate::daemon::sources::Deadline;
#[cfg(test)]
use crate::daemon::sources::Hand;
use crate::daemon::through::JobDoor;
use crate::enforce::launch::NoLaunch;

/// The point of a harness at which a tool is about to run.
const POINT: &str = "PreToolUse";

/// The members of the input of a hook that are read here, and none of the rest built.
#[derive(Deserialize)]
struct Input {
    hook_event_name: Option<String>,
    tool_name: Option<String>,
    session_id: Option<String>,
    transcript_path: Option<String>,
    cwd: Option<String>,
}

impl Input {
    fn config(&self) -> Option<PathBuf> {
        let transcript = self.transcript_path.as_deref().map(Path::new)?;
        config_of(transcript).map(Path::to_owned)
    }
}

/// The call of a worker, or of a script that starts some, as the input of its hook says it.
#[derive(Clone, PartialEq, Eq, Debug)]
pub struct Call {
    /// The session, as its harness names it.
    pub session: ExternalId,
    /// The tool that is called, one of [`ASKED`].
    pub tool: String,
    /// The configuration folder of the session.
    pub config: Option<PathBuf>,
    /// The folder that the session is in, as it came.
    pub cwd: Option<Folder>,
}

impl Call {
    /// The call that an input is of, or `None` where it is of none that may spawn a worker.
    pub fn of(body: &[u8]) -> Option<Self> {
        // Each call of a tool comes by here, also one that writes a file of megabytes, so the look has to be
        // quick: a search of a text is, and one that compares at each byte is not.
        let text = std::str::from_utf8(body).ok()?;
        let holds = |word: &str| text.contains(word);
        if !holds(POINT) || !ASKED.iter().any(|tool| holds(&format!("\"{tool}\""))) {
            return None;
        }
        let input: Input = serde_json::from_str(text).ok()?;
        let tool = input.tool_name.as_deref()?;
        if input.hook_event_name.as_deref() != Some(POINT) || !ASKED.contains(&tool) {
            return None;
        }
        Some(Self {
            session: ExternalId::from_reported(input.session_id.as_deref()?).ok()?,
            tool: tool.to_owned(),
            config: input.config(),
            cwd: (input.cwd.as_deref()).and_then(|cwd| Folder::new(cwd).ok()),
        })
    }
}

/// The method, the path and the id of the route that launches a session.
pub const LAUNCHES: (&str, &str, &str) = ("POST", "/v1/sessions", "sessions.launch");

/// How long a launch waits for what the files of its project say, and a confirmation of the standing rules for its folders. The
/// person waits for its answer.
pub const LAUNCH_WAITS: Duration = Duration::from_secs(5);

/// The most readings that are under way at once. One that hangs, as on a disk that is away, holds a thread
/// until it ends.
pub const MOST_UNDER_WAY: usize = 32;

/// A reading that is under way, which counts until it ended.
struct UnderWay(Arc<AtomicUsize>);

impl UnderWay {
    fn one_of(count: &Arc<AtomicUsize>) -> (Self, bool) {
        let before = count.fetch_add(1, Ordering::SeqCst);
        (Self(Arc::clone(count)), before < MOST_UNDER_WAY)
    }
}

impl Drop for UnderWay {
    fn drop(&mut self) {
        self.0.fetch_sub(1, Ordering::SeqCst);
    }
}

/// What says before a launch is recorded whether a session may start in a folder (`launching/first.rs`).
pub trait Looks: Send + Sync {
    /// Whether one may on each profile on which a launch into `workspace` may be placed. `tier` is the one that the
    /// person named, and `files` are those by which the launch goes where they are not those of the daemon. It reads the disk.
    fn looks(
        &self,
        workspace: WorkspaceId,
        tier: Option<Tier>,
        files: Option<OtherFiles>,
    ) -> Looked;

    /// The folder whose id on the node `here` is `named`, where the command that sent the launch left it
    /// (`launching/named.rs`). It reads the home.
    fn left(&self, _named: WorkspaceId, _here: NodeId) -> Option<Folder> {
        None
    }

    /// Whether the project files name the folders still that they named at that look. It asks no disk.
    fn is_of_now(&self, looked: &Looked) -> bool;
}

/// Files that are not those of the daemon, since they have the checkout of a launch (`defined/tried.rs`).
#[derive(Clone, Debug)]
pub struct OtherFiles {
    /// What they say.
    pub snapshot: Arc<Snapshot>,
    /// The folders that those of the daemon named, each with its project, as these were made.
    pub before: Vec<(ProjectId, Folder)>,
}

impl PartialEq for OtherFiles {
    fn eq(&self, other: &Self) -> bool {
        Arc::ptr_eq(&self.snapshot, &other.snapshot) && self.before == other.before
    }
}

impl Eq for OtherFiles {}

/// What a look before a launch found.
#[derive(Clone, PartialEq, Eq, Debug)]
pub struct Looked {
    /// The workspace in which it looked.
    pub workspace: WorkspaceId,
    /// The files by which it looked, where they were not those of the daemon.
    pub files: Option<OtherFiles>,
    /// The folders that the project files named as it looked, each with its project. A job that meets files which name others
    /// goes by no such look.
    pub named: Vec<(ProjectId, Folder)>,
    /// Its folder, with the project whose file names it first, or `None` where no file on this node names one.
    pub folder: Option<LaunchedIn>,
    /// The folders that the files name for a profile and that are not there.
    pub gone: BTreeSet<PathBuf>,
    /// Of each profile, by its folder, why no session may start on it there, in words for the person, or `None`
    /// where one may.
    pub on: BTreeMap<PathBuf, Option<String>>,
    /// The listed accounts on which no session can start on this node, whatever the person says to it, each with why, in
    /// words that follow its name. The order passes them over.
    pub cannot: BTreeMap<AccountId, String>,
    /// Why nobody knows which accounts are listed, where a folder stands in the place of the accounts file, in words for
    /// the person.
    pub instead: Option<String>,
}

impl Looked {
    /// One in `workspace` that found nothing.
    pub fn nothing_in(workspace: WorkspaceId) -> Self {
        Self {
            workspace,
            files: None,
            named: Vec::new(),
            folder: None,
            gone: BTreeSet::new(),
            on: BTreeMap::new(),
            cannot: BTreeMap::new(),
            instead: None,
        }
    }
}

/// The folder of a launch, as the look before it found it.
#[derive(Clone, PartialEq, Eq, Debug)]
pub struct LaunchedIn {
    /// The project whose file names it.
    pub project: ProjectId,
    /// Its path.
    pub path: PathBuf,
    /// What stands there now.
    pub stands: LaunchStands,
}

/// What stands now at the path of the folder of a launch, which was asked for when the files were read.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum LaunchStands {
    /// That folder.
    Itself,
    /// Another one, to which a link leads.
    Another,
    /// None.
    Nothing,
}

/// The folders that a confirmation of the standing rules takes from a project, to be asked for.
pub struct Falls {
    falling: Falling,
    /// The disk that is asked.
    pub places: Arc<dyn Resolve>,
    /// `None` where too many readings are under way.
    under_way: Option<UnderWay>,
    /// What ends the wait of a test in the place of the time.
    #[cfg(test)]
    pub hand: Option<Hand>,
}

impl Falls {
    /// Those of `falling` on the disk `places`, as one of the readings that `count` counts.
    pub fn counted(falling: Falling, places: Arc<dyn Resolve>, count: &Arc<AtomicUsize>) -> Self {
        let (one, fits) = UnderWay::one_of(count);
        Self {
            falling,
            places,
            under_way: fits.then_some(one),
            #[cfg(test)]
            hand: None,
        }
    }

    /// The end of the wait for them, from now on.
    pub fn deadline(&self) -> Deadline {
        #[cfg(test)]
        if let Some(hand) = &self.hand {
            return hand.deadline();
        }
        Deadline::after(LAUNCH_WAITS)
    }

    /// Asks the disk for them.
    pub fn read(self) -> Laid {
        match self.under_way {
            Some(_under_way) => Laid::Falls(self.falling.told(self.places.as_ref())),
            None => Laid::Late,
        }
    }
}

/// Where the work runs whose files are to be read.
enum Of {
    /// A session, in this place.
    Session(Option<Place>),
    /// A launch into the project on this node, in the folder that the person named where they named one.
    Launch(ProjectId, NodeId, Option<Named>),
}

/// The folder that the person named for a launch.
pub struct Named {
    /// Its id, which is made of one spelling of it.
    pub workspace: WorkspaceId,
    /// The log, where it holds the record of a folder with this id: one in which a session was.
    pub log: Option<Arc<dyn Reader + Send + Sync>>,
}

/// What is read for a launch beside its own folder, for the budgets that may hold it.
#[derive(Default)]
pub struct Others {
    /// The places of the runs that the daemon has yet to ask, those of [`Self::above`] among them.
    pub learning: Option<Learning>,
    /// The runs above the one that the launch joins of whose projects no file was read before.
    pub above: BTreeSet<RunId>,
}

/// What is to be read for a call or for a launch.
pub struct Reading {
    grounds: Arc<dyn Grounds>,
    /// What knows the folders as they came.
    through: JobDoor,
    learning: Option<Learning>,
    /// [`Others::above`], for a launch.
    above: BTreeSet<RunId>,
    /// Whether the places of the other runs are passed over, since the router asks no budget as this is read.
    passes: bool,
    of: Of,
    config: Option<PathBuf>,
    cwd: Option<Folder>,
    /// What looks at the folder and the profiles of a launch, and the tier that the person named.
    looks: Option<(Arc<dyn Looks>, Option<Tier>)>,
    /// What says what the files would be with the checkout of a launch.
    checkouts: Option<Arc<dyn Checkouts>>,
    under_way: Option<UnderWay>,
}

/// The place of a call or of a launch, and what gives its files.
struct At {
    /// As the log or a file has it.
    place: Option<Place>,
    /// As it came.
    stood: Place,
    grounds: Arc<dyn Grounds>,
    tried: Option<Arc<Tried>>,
}

impl At {
    fn stands(&self) -> Stands {
        self.grounds.stands(Some(&self.stood))
    }

    /// The files that `stands` says, where they are not those of the daemon.
    fn files(&self, stands: &Stands) -> Option<OtherFiles> {
        let tried = self.tried.as_ref()?;
        Some(OtherFiles {
            snapshot: Arc::clone(&stands.snapshot),
            before: tried.named_before().to_vec(),
        })
    }
}

/// A launch whose folder is to be found.
struct ToLaunch<'a> {
    grounds: &'a Arc<dyn Grounds>,
    checkouts: Option<&'a dyn Checkouts>,
    looks: Option<&'a dyn Looks>,
    project: ProjectId,
    here: NodeId,
    named: Option<Named>,
}

impl ToLaunch<'_> {
    /// The folder to which the spelling leads now that the launch names, by the log.
    fn led(&self, named: WorkspaceId) -> Option<(Folder, String)> {
        let log = self.named.as_ref()?.log.as_deref()?;
        self.grounds.led((named, self.here), log)
    }

    /// The folder of the launch as somebody knows it, so that its checkouts can be looked for: one of `declared`, those that a
    /// file which was read declares, or the one that the command left, or one that the log has.
    fn folder(
        &self,
        declared: &[Place],
        led: impl FnOnce(WorkspaceId) -> Option<Folder>,
    ) -> Option<Folder> {
        let there = |one: &Place| one.resolved.then(|| one.folder.clone());
        let Some(named) = self.named.as_ref().map(|named| named.workspace) else {
            return match declared {
                [one] => there(one),
                _ => None,
            };
        };
        let of = (self.project, self.here);
        let id = among(named, declared, |id| self.grounds.spelled(of, id, None));
        if let Some(one) = declared.iter().find(|one| one.workspace == id) {
            return there(one);
        }
        let left = self.looks.and_then(|looks| looks.left(named, self.here));
        left.or_else(|| led(named))
    }

    /// Where it runs, by the files with its checkouts, or what is said of it where that is nowhere.
    fn at(&self) -> Result<At, Box<Laid>> {
        let of = (self.project, self.here);
        let mut declared = self.grounds.folders(self.project, self.here);
        // The log is asked once, and only where nothing else knows the folder.
        let known = OnceCell::new();
        let led = |named| known.get_or_init(|| self.led(named)).clone();
        let mut tried = None;
        if let Some(checkouts) = self.checkouts
            && let Some(folder) = self.folder(&declared, |named| Some(led(named)?.0))
        {
            let found = checkouts.tried(&Reported::by_a_hook(folder));
            tried = found.map_err(|_| Box::new(Laid::Late))?.map(Arc::new);
        }
        let grounds = match &tried {
            Some(tried) => {
                let grounds = tried.grounds();
                declared = grounds.folders(self.project, self.here);
                grounds
            }
            None => Arc::clone(self.grounds),
        };
        let named = self.named.as_ref().map(|named| {
            among(named.workspace, &declared, |id| {
                let spelled = grounds.spelled(of, id, None);
                spelled.or_else(|| Some(led(id)?.1))
            })
        });
        let place = folder(declared, named).map_err(|no| Box::new(Laid::Nowhere(no)))?;
        Ok(At {
            place: Some(place.clone()),
            stood: place,
            grounds,
            tried,
        })
    }
}

impl Reading {
    /// For `call` of a session that the log has in `place`, by what `grounds` gives for the folders as `through`
    /// knows them, after `learning`.
    pub(crate) fn new(
        (grounds, through): (Arc<dyn Grounds>, JobDoor),
        learning: Option<Learning>,
        place: Option<Place>,
        call: Call,
    ) -> Self {
        Self {
            grounds,
            through,
            learning,
            above: BTreeSet::new(),
            passes: false,
            of: Of::Session(place),
            config: call.config,
            cwd: call.cwd,
            looks: None,
            checkouts: None,
            under_way: None,
        }
    }

    /// For a launch into `project` on the node `here`, in the folder `named` where the person named one, with
    /// `others`. That is `None` where the router asks no budget now. Where it does by the time of the job, the
    /// places of the other runs are still to be read.
    pub(crate) fn of_launch(
        (grounds, through): (Arc<dyn Grounds>, JobDoor),
        others: Option<Others>,
        (project, here): (ProjectId, NodeId),
        named: Option<Named>,
    ) -> Self {
        let passes = others.is_none();
        let Others { learning, above } = others.unwrap_or_default();
        Self {
            grounds,
            through,
            learning,
            above,
            passes,
            of: Of::Launch(project, here, named),
            config: None,
            cwd: None,
            looks: None,
            checkouts: None,
            under_way: None,
        }
    }

    /// The reading, which also asks `looks` about the folder of the launch, for which the person named `tier`.
    pub(crate) fn looked_at_by(self, looks: Option<Arc<dyn Looks>>, tier: Option<Tier>) -> Self {
        let looks = looks.map(|looks| (looks, tier));
        Self { looks, ..self }
    }

    /// The reading, which goes by the files with the checkout of the launch as `checkouts` finds it.
    pub(crate) fn tried_by(self, checkouts: Option<Arc<dyn Checkouts>>) -> Self {
        Self { checkouts, ..self }
    }

    /// The reading as one of those that `count` counts from now until it ended, or `None` where
    /// [`MOST_UNDER_WAY`] are under way.
    pub fn counted(self, count: &Arc<AtomicUsize>) -> Option<Self> {
        let (one, fits) = UnderWay::one_of(count);
        fits.then_some(Self {
            under_way: Some(one),
            ..self
        })
    }

    /// Reads the files of the place, and then the places of the runs that nobody asked yet, meanwhile
    /// `so_far` gives what was read by then.
    pub fn read(self, so_far: &SoFar) -> Laid {
        let _under_way = self.under_way;
        let (looks, tier) = self.looks.unzip();
        let mut launch = None;
        let mut at = match self.of {
            Of::Session(place) => {
                let unknown = |why| Laid::Unknown {
                    place: place.clone(),
                    why,
                };
                let Some(logged) = place.as_ref() else {
                    return unknown(NoFacts::NoPlace);
                };
                let Some(stood) = self.through.stood(logged, self.cwd.as_ref()) else {
                    return unknown(NoFacts::Masked);
                };
                At {
                    place,
                    stood,
                    grounds: Arc::clone(&self.grounds),
                    tried: None,
                }
            }
            Of::Launch(project, here, named) => {
                let launch = launch.insert(ToLaunch {
                    grounds: &self.grounds,
                    checkouts: self.checkouts.as_deref(),
                    looks: looks.as_deref(),
                    project,
                    here,
                    named,
                });
                match launch.at() {
                    Ok(at) => at,
                    Err(laid) => return *laid,
                }
            }
        };
        let stands = at.stands();
        if stands.is_nowhere {
            let (place, why) = (at.place, NoFacts::Gone);
            return Laid::Unknown { place, why };
        }
        let look = |at: &At, stands: &Stands| {
            let (looks, place) = (looks.as_ref()?, at.place.as_ref()?);
            let tier = tier.flatten();
            Some(Arc::new(looks.looks(
                place.workspace,
                tier,
                at.files(stands),
            )))
        };
        let looked = look(&at, &stands);
        // What the files of a launch say of a run that was in its folder is learned from those of the daemon alone.
        let others = self.learning.and_then(|learning| match &at.tried {
            Some(_) => Some(learning),
            None => learning.but_for(at.place.as_ref(), &stands),
        });
        let mut files = Said {
            stands,
            types: if launch.is_none() {
                (at.grounds).types(Some(&at.stood), self.config.as_deref())
            } else {
                Types::default()
            },
            all: others.is_none() && !self.passes,
            late: others.is_some() || self.passes,
            above: self.above,
            looked,
            tried: at.tried.clone(),
        };
        if let Some(others) = others {
            so_far.keeps(Laid::Read {
                place: at.place.clone(),
                files: Box::new(files.clone()),
            });
            let learnt = others.learns();
            files.all = learnt == Some(true);
            files.late = learnt.is_none();
            // Files that are not those of the daemon do not know what was read for them.
            if learnt.is_some()
                && at.tried.is_some()
                && let Some(launch) = &launch
            {
                at = match launch.at() {
                    Ok(at) => at,
                    Err(laid) => return *laid,
                };
                files.tried.clone_from(&at.tried);
                files.looked = None;
            }
            if learnt.is_some() {
                // What stands for the place knows the checkouts of every other one that was read then.
                files.stands = at.stands();
            }
            // A checkout that was read for them may hold a project file, which names folders that the look did not know. The job
            // would refuse the launch for that, though nobody changed a file.
            let is_of_now = |looked: &Looked| looks.as_ref().is_none_or(|of| of.is_of_now(looked));
            if !files.looked.as_deref().is_some_and(is_of_now) {
                files.looked = look(&at, &files.stands);
            }
        }
        Laid::Read {
            place: at.place,
            files: Box::new(files),
        }
    }
}

/// What a reading that is under way has read, for whoever waits for its end no longer.
#[derive(Clone, Default)]
pub struct SoFar(Arc<Mutex<Option<Laid>>>);

impl SoFar {
    fn keeps(&self, laid: Laid) {
        *self.0.lock().unwrap_or_else(PoisonError::into_inner) = Some(laid);
    }

    /// What was read by now, and what came too late where that is nothing.
    pub fn taken(&self) -> Laid {
        let mut laid = self.0.lock().unwrap_or_else(PoisonError::into_inner);
        laid.take().unwrap_or(Laid::Late)
    }
}

/// A reading ahead that the hook of a call waits for.
pub struct Ahead {
    /// What is to be read, or `None` where too many readings are under way.
    pub reading: Option<Reading>,
    /// How long the hook waits for it.
    pub within: Duration,
    /// What ends the wait of a test in the place of the time.
    #[cfg(test)]
    pub hand: Option<Hand>,
}

impl Ahead {
    /// The end of the wait, from now on.
    pub fn deadline(&self) -> Deadline {
        #[cfg(test)]
        if let Some(hand) = &self.hand {
            return hand.deadline();
        }
        Deadline::after(self.within)
    }
}

/// What `ahead` reads, or what it has by the end of its wait, for a part that waits on a thread of its own. The
/// read goes on by itself where that end comes first, as one for the socket does.
pub fn read_here(ahead: Ahead) -> Arc<Laid> {
    #[cfg(test)]
    let hand = ahead.hand.clone();
    let (Some(reading), within) = (ahead.reading, ahead.within) else {
        return Arc::new(Laid::Late);
    };
    let (so_far, (ends, ended)) = (SoFar::default(), mpsc::channel());
    let told = so_far.clone();
    let reads = move || {
        let _ = ends.send(reading.read(&told));
    };
    if thread::Builder::new().spawn(reads).is_err() {
        return Arc::new(Laid::Late);
    }
    #[cfg(test)]
    if hand.is_some() {
        // No time ends a wait that a test ends by its hand.
        return Arc::new(ended.recv().unwrap_or(Laid::Late));
    }
    Arc::new(by_its_end(ended.recv_timeout(within), &so_far))
}

/// What a wait for a reading gives by how it `ended`: a reading that is still under way gives what it has by then,
/// and one that broke off nothing.
fn by_its_end(ended: Result<Laid, mpsc::RecvTimeoutError>, so_far: &SoFar) -> Laid {
    match ended {
        Ok(laid) => laid,
        Err(mpsc::RecvTimeoutError::Timeout) => so_far.taken(),
        Err(mpsc::RecvTimeoutError::Disconnected) => Laid::Late,
    }
}

/// What the files of a place say.
#[derive(Clone, Debug)]
pub struct Said {
    /// The definition files that stand for the place.
    pub stands: Stands,
    /// The types of workers that the session can call.
    pub types: Types,
    /// Whether the place of each run that may count in a budget was asked by then.
    pub all: bool,
    /// Whether those places were still being read, so that more of them are known in a while.
    pub late: bool,
    /// [`Others::above`]: the runs above a launch whose places were read for it, or are being read.
    pub above: BTreeSet<RunId>,
    /// What was looked at for a launch, where anybody was given who looks.
    pub looked: Option<Arc<Looked>>,
    /// The files by which a launch goes, where they have a checkout that the daemon does not have.
    pub tried: Option<Arc<Tried>>,
}

/// What was read for a call.
#[derive(Clone, Debug)]
pub enum Laid {
    /// The files of this place were read.
    Read {
        /// The place.
        place: Option<Place>,
        /// What they say.
        files: Box<Said>,
    },
    /// Nobody can say which files hold the work in this place (the module doc).
    Unknown {
        /// The place as the log holds it.
        place: Option<Place>,
        /// Why not.
        why: NoFacts,
    },
    /// They were not read in time (the module doc).
    Late,
    /// No folder is one to launch in, and why.
    Nowhere(NoLaunch),
    /// The folders that a confirmation of the standing rules takes from a project ([`Falls`]).
    Falls(Vec<FallingFolder>),
}

impl Laid {
    /// Whether the call of a session in `place` goes by it. What came too late is read by no job.
    pub fn is_of(&self, place: Option<&Place>) -> bool {
        match self {
            Self::Read { place: of, .. } | Self::Unknown { place: of, .. } => of.as_ref() == place,
            Self::Late => true,
            Self::Nowhere(_) | Self::Falls(_) => false,
        }
    }

    /// What the files say.
    ///
    /// # Errors
    ///
    /// Why nobody knows it.
    pub fn files(&self) -> Result<&Said, NoFacts> {
        match self {
            Self::Read { files, .. } => Ok(files.as_ref()),
            Self::Unknown { why, .. } => Err(why.clone()),
            Self::Late | Self::Nowhere(_) | Self::Falls(_) => Err(NoFacts::Late),
        }
    }

    /// The files with a checkout that the daemon takes up once the launch is in the log.
    pub fn tried(&self) -> Option<&Arc<Tried>> {
        self.files().ok()?.tried.as_ref()
    }

    /// The folders that a confirmation takes from a project, where they were asked for.
    pub fn falls(&self) -> Option<&[FallingFolder]> {
        match self {
            Self::Falls(falls) => Some(falls),
            _ => None,
        }
    }
}

#[cfg(test)]
mod tests {
    use hive_core::clock::{Clock, Entropy, SeededEntropy, SimulatedClock};
    use hive_core::place::links::Stands as At;
    use hive_core::place::{Spelling, System};
    use hive_rules::sanitizer::Finder as _;
    use hive_store::ingest::places::{Resolution, Resolve};
    use hive_testkit::runner::home::Home as TestHome;
    use serde_json::{Value, json};

    use super::super::door::testing::by_the_files;
    use super::super::world::{self, World};
    use super::*;
    use crate::daemon::diagnostics::Diagnostics;
    use crate::daemon::through::Says;
    use crate::sanitizer::tests::{HANDLE, guarding};
    use crate::sanitizer::{HomeSanitizer, Known};

    /// Where the rules are stated.
    const RULES: &str = "the module doc of crates/hive/src/daemon/placing/laid.rs";

    /// A part that waits is given what a reading has by the end of its wait, and never what one left that broke off.
    #[test]
    fn a_part_is_given_what_was_read_by_the_end_of_its_wait() {
        let part = || Laid::Falls(Vec::new());
        let holds = |laid: &Laid| matches!(laid, Laid::Falls(_));
        let (late, gone) = (
            mpsc::RecvTimeoutError::Timeout,
            mpsc::RecvTimeoutError::Disconnected,
        );
        let so_far = SoFar::default();
        assert!(matches!(by_its_end(Err(late), &so_far), Laid::Late));
        assert!(holds(&by_its_end(Ok(part()), &so_far)));
        so_far.keeps(part());
        assert!(matches!(by_its_end(Err(gone), &so_far), Laid::Late));
        assert!(holds(&by_its_end(Err(late), &so_far)));
    }

    #[test]
    fn a_reading_past_the_most_that_are_under_way_is_not_begun() {
        struct Nothing;
        impl Grounds for Nothing {
            fn stands(&self, _: Option<&Place>) -> Stands {
                unreachable!("nothing is read here")
            }
            fn types(&self, _: Option<&Place>, _: Option<&Path>) -> Types {
                unreachable!("nothing is read here")
            }
        }
        let count = Arc::default();
        let call = Call::of(input("Agent").to_string().as_bytes()).expect("the call of a worker");
        let one = || {
            let grounds = (Arc::new(Nothing) as Arc<dyn Grounds>, JobDoor::of(None));
            Reading::new(grounds, None, None, call.clone()).counted(&count)
        };
        let mut under_way: Vec<_> = (0..MOST_UNDER_WAY).map(|_| one()).collect();
        assert!(under_way.iter().all(Option::is_some), "{RULES}");
        for _ in 0..2 {
            assert!(one().is_none(), "{RULES}");
        }
        under_way.pop();
        let next = one();
        assert!(next.is_some(), "one ended: {RULES}");
        assert!(one().is_none(), "{RULES}");
        drop((under_way, next));
        assert_eq!(count.load(Ordering::SeqCst), 0, "{RULES}");
    }

    /// The files of a test, which say for which places they were read.
    struct Told {
        stands: Stands,
        places: Mutex<Vec<Place>>,
    }

    impl Told {
        fn of(&self, place: Option<&Place>) {
            self.places
                .lock()
                .expect("the places of a test")
                .extend(place.cloned());
        }
    }

    impl Grounds for Told {
        fn stands(&self, place: Option<&Place>) -> Stands {
            self.of(place);
            self.stands.clone()
        }

        fn types(&self, place: Option<&Place>, _: Option<&Path>) -> Types {
            self.of(place);
            Types::default()
        }
    }

    /// The log shows the folder of a session without a value of the vault. Its files are read by the folder as a
    /// hook named it, and where nobody knows that one, or it is gone, nobody can say what holds the work.
    #[test]
    fn the_files_of_a_place_are_read_by_its_folder_as_it_came() {
        let (sanitizer, told, _) = guarding();
        told.guards(&[(HANDLE, "planted-value-02")]);
        sanitizer.ready();
        let world = World::new("laid-came");
        let at = |value: &str| {
            let folder = |below: &str| {
                let text = format!("/srv/{value}/till{below}");
                let folder = Folder::new(text).expect("a folder");
                // As the tree has it on this node.
                let spelled = Spelling::of(System::here(), &folder).folder();
                spelled.expect("it spells as a folder")
            };
            Place {
                folder: folder("/src"),
                checkout: Some(folder("")),
                repository: Some(folder("/.git")),
                ..world.place()
            }
        };
        let (logged, came) = (at(&format!("[{HANDLE}]")), at("planted-value-02"));
        let named = Some(came.folder.clone());
        for (place, cwd, is_nowhere, known) in [
            (Some(&logged), &named, false, Ok(())),
            (Some(&logged), &None, false, Err(NoFacts::Masked)),
            (Some(&logged), &named, true, Err(NoFacts::Gone)),
            (None, &named, false, Err(NoFacts::NoPlace)),
        ] {
            let grounds = Arc::new(Told {
                stands: Stands {
                    snapshot: world.registry().current(),
                    own: None,
                    roots: Vec::new(),
                    mains: Vec::new(),
                    alone: true,
                    is_nowhere,
                    door: by_the_files(&world.registry().current()),
                },
                places: Mutex::default(),
            });
            let clock: Arc<dyn Clock> = Arc::new(SimulatedClock::new(world::at(0)));
            let entropy: Arc<dyn Entropy> = Arc::new(SeededEntropy::new(1));
            let says = Says::new(&Diagnostics::new().0, logged.node, &clock, &entropy);
            let through = JobDoor::of(Some(&sanitizer)).saying(&says);
            let call = Call {
                cwd: cwd.clone(),
                ..Call::of(input("Agent").to_string().as_bytes()).expect("the call of a worker")
            };
            let of = (Arc::clone(&grounds) as Arc<dyn Grounds>, through);
            let laid = Reading::new(of, None, place.cloned(), call).read(&SoFar::default());
            assert_eq!(laid.files().map(|_| ()), known, "{RULES}");
            assert!(laid.is_of(place), "{known:?}: {RULES}");
            let asked = grounds.places.lock().expect("the places of a test").clone();
            let count = match known {
                Ok(()) => 2,
                Err(NoFacts::Gone) => 1,
                Err(_) => 0,
            };
            assert_eq!(asked, vec![came.clone(); count], "{known:?}: {RULES}");
        }
    }

    /// A node on which these folders are links, with what it was asked to resolve.
    #[derive(Default)]
    struct Linked(Mutex<Vec<String>>);

    /// Its links, each with where it leads: to a folder that holds a value, to one above such a folder, and to
    /// another machine.
    const LINKS: [(&str, &str); 3] = if cfg!(windows) {
        [
            (r"C:\ln", r"C:\srv\planted-value-02\till"),
            (r"C:\up", r"C:\srv"),
            (r"C:\away", r"\\cedar\work\planted-value-02\till"),
        ]
    } else {
        [
            ("/ln", "/srv/planted-value-02/till"),
            ("/up", "/srv"),
            ("/away", "/net/cedar/planted-value-02/till"),
        ]
    };

    impl Resolve for Linked {
        fn system(&self) -> System {
            if cfg!(windows) {
                System::Windows
            } else {
                System::Linux
            }
        }

        fn resolve(&self, folder: &Folder) -> Resolution {
            let is_near = !folder.as_str().contains("cedar");
            assert!(is_near, "another machine is asked: {RULES}");
            let mut asked = self.0.lock().expect("what the node was asked");
            asked.push(folder.as_str().to_owned());
            Resolution {
                resolved: Some(folder.clone()),
                ..Resolution::default()
            }
        }

        fn stands(&self, path: &str) -> At {
            let link = LINKS.iter().find(|(at, _)| *at == path);
            link.map_or(At::Folder, |(_, to)| At::Link((*to).to_owned()))
        }
    }

    /// `text` as the tree has it on this node.
    fn spelled(text: String) -> Folder {
        let folder = Folder::new(text).expect("a folder");
        let spelled = Spelling::of(System::here(), &folder).folder();
        spelled.expect("it spells as a folder")
    }

    /// The door of a new job of the daemon of `says`, on the node `places`.
    fn door_of(sanitizer: &HomeSanitizer, says: &Says, places: &Arc<Linked>) -> JobDoor {
        let places: Arc<dyn Resolve> = Arc::clone(places) as _;
        JobDoor::of(Some(sanitizer)).saying(says).resolving(&places)
    }

    /// A session may be in its folder by a link whose text holds no value. The log has the folder to which it leads,
    /// so that is learnt as well, but not where it is on another machine.
    #[test]
    fn a_folder_that_a_link_leads_to_is_known_as_it_came() {
        let (sanitizer, told, _) = guarding();
        told.guards(&[(HANDLE, "planted-value-02")]);
        sanitizer.ready();
        let world = World::new("laid-linked");
        for ((link, to), is_known) in [(LINKS[0], true), (LINKS[2], false)] {
            let at = |value: &str| {
                let to = to.replace("planted-value-02", value);
                Place {
                    folder: spelled(format!("{to}/src")),
                    checkout: Some(spelled(to.clone())),
                    repository: Some(spelled(format!("{to}/.git"))),
                    ..world.place()
                }
            };
            let cwd = spelled(format!("{link}/src"));
            let logged = at(&format!("[{HANDLE}]"));
            let clock: Arc<dyn Clock> = Arc::new(SimulatedClock::new(world::at(0)));
            let entropy: Arc<dyn Entropy> = Arc::new(SeededEntropy::new(1));
            let says = Says::new(&Diagnostics::new().0, logged.node, &clock, &entropy);
            let door = door_of(&sanitizer, &says, &Arc::default());
            let stood = door.stood(&logged, Some(&cwd));
            let known = is_known.then(|| at("planted-value-02"));
            assert_eq!(stood, known, "{cwd:?}: {RULES}");
        }
    }

    /// The hook of another session tells where a folder is as well, by a link above it. The disk is asked once in the
    /// life of the daemon for each folder that hooks named, also for one that tells nothing, so one on a share that is
    /// away holds one reading alone. One that a file names is not asked for by itself.
    #[test]
    fn the_folders_that_other_hooks_named_are_asked_for_once_where_they_lead() {
        let (sanitizer, told, _) = guarding();
        told.guards(&[(HANDLE, "planted-value-02")]);
        sanitizer.ready();
        let world = World::new("laid-others");
        let (_, srv) = LINKS[1];
        let place = |value: &str| Place {
            folder: spelled(format!("{srv}/{value}/till")),
            checkout: None,
            repository: None,
            ..world.place()
        };
        let logged = place(&format!("[{HANDLE}]"));
        let clock: Arc<dyn Clock> = Arc::new(SimulatedClock::new(world::at(0)));
        let entropy: Arc<dyn Entropy> = Arc::new(SeededEntropy::new(1));
        let says = Says::new(&Diagnostics::new().0, logged.node, &clock, &entropy);
        let node = Arc::new(Linked::default());
        let door = || door_of(&sanitizer, &says, &node);
        let asked = || node.0.lock().expect("what the node was asked").len();
        let named = |link: usize| spelled(format!("{}/planted-value-02/other", LINKS[link].0));

        door()
            .beside(Some(spelled(srv.to_owned())))
            .names(&named(1));
        assert_eq!(door().stood(&logged, None), None, "of a file: {RULES}");
        assert_eq!(asked(), 0, "of a file: {RULES}");

        door().names(&named(0));
        for _ in 0..3 {
            assert_eq!(door().stood(&logged, None), None, "it leads away: {RULES}");
            assert_eq!(asked(), 1, "{RULES}");
            door().names(&named(0));
        }
        door().names(&named(1));
        let stood = door().stood(&logged, None);
        assert_eq!(stood, Some(place("planted-value-02")), "{RULES}");
        let count = asked();
        assert_eq!(door().stood(&logged, None), stood, "{RULES}");
        assert_eq!(asked(), count, "it is known: {RULES}");
    }

    /// The door that asks ahead of any call has the vault read first, and asks for no folder while nobody knows the
    /// value that it holds: what the disk says could not be kept. Neither does the door of a call. The folder waits on,
    /// and is asked for once the vault can be. So it is where another value of the vault is known, and where the one of
    /// the folder is known the folder is asked for while the vault is closed.
    #[test]
    fn a_named_folder_waits_while_the_vault_is_closed_and_is_asked_for_as_it_opens() {
        const OF_THE_FOLDER: (&str, &str) = (HANDLE, "planted-value-02");
        waits_while_closed(&[], false);
        waits_while_closed(&[("vault:acme/other", "planted-value-03")], false);
        waits_while_closed(&[OF_THE_FOLDER], true);
    }

    /// What the test above says of a vault that held `before` as it closed, among them the value of the folder where
    /// `is_known` says so.
    fn waits_while_closed(before: &[(&'static str, &'static str)], is_known: bool) {
        let (sanitizer, told, _) = guarding();
        let values = [(HANDLE, "planted-value-02")];
        told.guards(&values);
        sanitizer.ready();
        let world = World::new("laid-ahead");
        let (up, srv) = LINKS[1];
        let place = |value: &str| Place {
            folder: spelled(format!("{srv}/{value}/till")),
            checkout: None,
            repository: None,
            ..world.place()
        };
        let clock: Arc<dyn Clock> = Arc::new(SimulatedClock::new(world::at(0)));
        let entropy: Arc<dyn Entropy> = Arc::new(SeededEntropy::new(1));
        let says = Says::new(&Diagnostics::new().0, world.place().node, &clock, &entropy);
        let node = Arc::new(Linked::default());
        let door = || door_of(&sanitizer, &says, &node);
        let asked = || node.0.lock().expect("what the node was asked").len();
        door().names(&spelled(format!("{up}/planted-value-02/other")));

        // The vault held others for a time, so those alone are known as it closes.
        told.guards(before);
        sanitizer.ready();
        told.closes(Some("a test closed it"));
        told.guards(&values);
        let logged = place(&format!("[{HANDLE}]"));
        if is_known {
            door().leads();
            assert_eq!((asked(), door().has_to_ask()), (1, false), "{RULES}");
            return;
        }
        for _ in 0..2 {
            door().leads();
            assert_eq!((asked(), door().has_to_ask()), (0, true), "{RULES}");
            assert_eq!(door().stood(&logged, None), None, "of a call: {RULES}");
            assert_eq!(
                (asked(), door().has_to_ask()),
                (0, true),
                "of a call: {RULES}"
            );
        }
        told.closes(None);
        told.guards(&values);
        door().leads();
        assert_eq!((asked(), door().has_to_ask()), (1, false), "{RULES}");
        let known = says.came().place(&logged);
        assert_eq!(known, Some(place("planted-value-02")), "{RULES}");
    }

    /// The home of a daemon that serves holds the values of Hive itself, which are known also while the vault is closed.
    /// They say nothing of the folder, so it waits on, ahead of any call and at a call.
    #[test]
    fn a_named_folder_waits_while_the_vault_is_closed_in_a_home_with_the_values_of_hive() {
        let world = World::new("laid-of-hive");
        let home = TestHome::new("laid-of-hive-home").expect("a home of the test");
        let drawn = "aB3dE5fG7hJ9kL1mN2pQ4rS6tU8vW0xY-z_AbCdEfGh";
        let api = json!({ "api": 1, "port": 47123, "token": drawn, "proof": drawn });
        std::fs::write(home.folder().join("api.json"), api.to_string()).expect("the file");
        // The folder of a vault that lost its file is closed.
        let vault = crate::vault::folder(home.folder());
        std::fs::create_dir_all(vault.join("files")).expect("the folder of the vault");
        let clock = Arc::new(SimulatedClock::new(world::at(0)));
        let sanitizer = HomeSanitizer::of(home.folder(), Arc::clone(&clock) as _);
        sanitizer.ready();
        let Known::Before { values, .. } = sanitizer.known() else {
            panic!("the vault is open");
        };
        let found = values.expect("what is known").find(drawn.as_bytes());
        assert!(!found.is_empty(), "the values of Hive are known");

        let clock: Arc<dyn Clock> = clock;
        let entropy: Arc<dyn Entropy> = Arc::new(SeededEntropy::new(1));
        let says = Says::new(&Diagnostics::new().0, world.place().node, &clock, &entropy);
        let node = Arc::new(Linked::default());
        let door = || door_of(&sanitizer, &says, &node);
        let asked = || node.0.lock().expect("what the node was asked").len();
        let (up, srv) = LINKS[1];
        door().names(&spelled(format!("{up}/planted-value-02/other")));
        door().leads();
        assert_eq!((asked(), door().has_to_ask()), (0, true), "{RULES}");
        let logged = Place {
            folder: spelled(format!("{srv}/[{HANDLE}]/till")),
            checkout: None,
            repository: None,
            ..world.place()
        };
        assert_eq!(door().stood(&logged, None), None, "of a call: {RULES}");
        assert_eq!(
            (asked(), door().has_to_ask()),
            (0, true),
            "of a call: {RULES}"
        );
    }

    /// The input of a call of the tool `tool`.
    fn input(tool: &str) -> Value {
        json!({
            "hook_event_name": "PreToolUse",
            "session_id": "s1",
            "transcript_path": "/home/ada/.claude/projects/-work-shop/s1.jsonl",
            "tool_name": tool,
            "tool_input": { "prompt": "read it" },
            "cwd": "/work/shop",
        })
    }

    #[test]
    fn the_input_of_a_call_of_a_worker_is_told_from_every_other() {
        let of = |input: &Value| Call::of(input.to_string().as_bytes());
        for tool in ["Agent", "Task", "Workflow"] {
            let call = of(&input(tool)).unwrap_or_else(|| panic!("{tool}: {RULES}"));
            assert_eq!(call.session.as_str(), "s1", "{tool}: {RULES}");
            assert_eq!(call.tool, tool, "{RULES}");
            let cwd = call.cwd.expect("the input names the folder");
            assert_eq!(cwd.as_str(), "/work/shop", "{tool}: {RULES}");
            let config = call.config.expect("the transcript names the folder");
            assert!(config.ends_with(".claude"), "{tool}: {RULES}");
        }
        let changed = |member: &str, value: Value| {
            let mut input = input("Agent");
            input[member] = value;
            input
        };
        let mut others = vec![
            changed("hook_event_name", json!("PostToolUse")),
            // The words stand in what the session wrote, and name no tool there.
            changed("tool_name", json!("Bash")),
            changed("session_id", Value::Null),
            // The result of a call that asked about the point before one.
            changed("hook_event_name", json!("PostToolUse")),
        ];
        others[1]["tool_input"] = json!({ "command": "Agent", "description": "PreToolUse" });
        others[3]["tool_input"] = json!({ "prompt": "say what \"PreToolUse\" is" });
        for other in others {
            assert_eq!(of(&other), None, "{other}: {RULES}");
        }
        assert_eq!(Call::of(b"\"PreToolUse\" \"Agent\""), None, "{RULES}");
    }

    #[test]
    fn an_input_without_a_transcript_of_the_usual_form_names_no_folder() {
        for path in [Value::Null, json!("s1.jsonl"), json!("/tmp/other/s1.jsonl")] {
            let mut input = input("Agent");
            input["transcript_path"] = path.clone();
            let body = input.to_string();
            let call = Call::of(body.as_bytes()).expect("it is a call all the same");
            assert_eq!(call.config, None, "{path}: {RULES}");
        }
    }
}
