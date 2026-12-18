//! The control of Claude Code: launch, steer, carry over, stop and take up again, as the contract
//! of the adapter has them (`hive_adapter::Control`).
//!
//! Every call that changes a session checks, in this order, before it sends anything: the token is
//! one that the declaration gives, the session's version is the token's (a steer and a stop), and
//! the declaration names the capability that the call needs.
//!
//! A launch and a carry-over then go in this order, and the first step that fails ends the call
//! with nothing of the session started:
//!
//! 1. the person's definition of the launch and the login of its account, from their seams;
//! 2. the settings files that the session would read, the profile's and the workspace's two, read
//!    as bytes, a file that is not there as none and one that does not read as [`Refused::Unread`];
//! 3. the plan ([`super::plan`]), which refuses what breaks a rule of a launch;
//! 4. the folder of Anthropic profiles of the session, made for its user alone and holding no
//!    profile ([`make_anthropic_folder`]), so that no profile of the machine ranks above the login
//!    of the placement;
//! 5. the version of the program, asked with the environment of the plan, which must be the
//!    token's: another is refused with [`ControlError::Untested`] before any process of the session
//!    starts;
//! 6. the process, and the brief as its first prompt under the id that Hive gave it. A brief that
//!    does not reach the process ends the process.
//!
//! The lines that the session writes go to the stream of the launch, which turns them into what
//! the sink takes (B32's third part, `launch/stream`). Until it joins, the lines are passed over.
//!
//! A steer writes one line on the session's standard input ([`crate::steer`]): a follow-up as a
//! prompt, a prompt under its id as a prompt with that id, and an interrupt as a control request.
//! The answers to a permission and to a question join with the steer (B32's fourth part); until
//! then they are refused with [`ControlError::Cannot`], as a steer that the harness cannot take.

use std::collections::hash_map::RandomState;
use std::fs;
use std::hash::BuildHasher;
use std::io;
use std::path::{Path, PathBuf};
use std::sync::Arc;
use std::sync::atomic::{AtomicU64, Ordering};

use hive_adapter::{
    Capability, CarryOver, Control, ControlError, Declaration, HarnessVersion, Launch, Launched,
    Reach, Sink, Steer, Tested, Untested,
};
use hive_core::id::ExternalId;
use hive_core::placement::{AccountRef, Placement, PlacementFields};

use super::args::Definition;
use super::env::{Login, anthropic_folder, make_anthropic_folder};
use super::profile::{LOCAL, PROJECT, SETTINGS, Settings, Where};
use super::spawn::{Held, Lines, Spawn};
use super::{Refused, Start, plan};
use crate::steer;

/// The logins of the placements' accounts: the vault's seam.
pub trait Logins: Send + Sync {
    /// How a session placed on this account signs in: the person's own login of the profile, or
    /// the key of an API account, handed for this launch alone.
    fn login(&self, account: Option<&AccountRef>) -> io::Result<Login>;
}

/// The person's definitions that a launch follows: the registry's seam.
pub trait Definitions: Send + Sync {
    /// The definition of this launch: its role, rendered, and what the person's definitions ask
    /// the session to do more.
    fn definition(&self, launch: &Launch) -> io::Result<Definition>;
}

/// What the control of Claude Code is built from: its seams, each of which the daemon gives and a
/// test gives one of its own.
pub struct Seams {
    /// Starts the processes of sessions and reaches them.
    pub spawn: Arc<dyn Spawn>,
    /// The logins of the placements' accounts.
    pub logins: Arc<dyn Logins>,
    /// The person's definitions that a launch follows.
    pub definitions: Arc<dyn Definitions>,
    /// The harness's program, by an absolute path.
    pub program: PathBuf,
    /// The folder of the launched sessions' own folders, under the home of the daemon.
    pub sessions: PathBuf,
}

/// The control of Claude Code.
pub struct ClaudeControl {
    declaration: Declaration,
    seams: Seams,
    /// The count of the requests that the control sent, which names the next one.
    requests: AtomicU64,
    /// A part of the id of each request that differs from control to control, so that a control
    /// made again after a restart, which counts its requests from 1 again, gives a session that
    /// it takes up no id that an earlier control gave it.
    run: u64,
}

impl ClaudeControl {
    /// The control of an adapter with this declaration, over these seams.
    pub fn new(declaration: Declaration, seams: Seams) -> Self {
        Self {
            declaration,
            seams,
            requests: AtomicU64::new(0),
            run: RandomState::new().hash_one(0_u8),
        }
    }

    /// A token that the declaration gives, or `Untested` naming the token's own version.
    fn given(&self, tested: &Tested) -> Result<(), ControlError> {
        if self.declaration.gives(tested) {
            Ok(())
        } else {
            Err(untested(tested.version().clone(), &self.declaration))
        }
    }

    /// A call whose capability the declaration names, or `Cannot`.
    fn able(&self, needs: Option<Capability>) -> Result<(), ControlError> {
        if needs.is_none_or(|needs| self.declaration.can(needs)) {
            Ok(())
        } else {
            Err(ControlError::Cannot)
        }
    }

    /// The session of a reach whose process started with the token's version, or `Gone` where
    /// the reach does not read, and `Untested` naming the session's version where it is another.
    fn reached(&self, reach: &Reach, tested: &Tested) -> Result<Held, ControlError> {
        let held = held(reach)?;
        let version =
            HarnessVersion::from_reported(&held.version).map_err(|_| ControlError::Gone)?;
        if version == *tested.version() {
            Ok(held)
        } else {
            Err(untested(version, &self.declaration))
        }
    }

    /// Starts a launch or a carry-over, in the order of the module doc.
    fn start(
        &self,
        launch: &Launch,
        start: &Start,
        tested: &Tested,
        sink: Arc<dyn Sink>,
    ) -> Result<Launched, ControlError> {
        let definition = self
            .seams
            .definitions
            .definition(launch)
            .map_err(harness_error)?;
        let login = self
            .seams
            .logins
            .login(account(&launch.placement))
            .map_err(harness_error)?;
        let settings = settings(&launch.profile, &launch.workspace).map_err(harness_error)?;
        let plan = plan(
            launch,
            start,
            &definition,
            &login,
            &settings,
            &self.seams.program,
            &self.seams.sessions,
        )
        .map_err(harness_error)?;
        make_anthropic_folder(&anthropic_folder(&plan.folder)).map_err(harness_error)?;
        let Some(version) = self
            .seams
            .spawn
            .version(&plan.program, &plan.env)
            .map_err(harness_error)?
        else {
            return Err(harness_error(io::Error::other(
                "the program of the harness reports no version",
            )));
        };
        let reported = HarnessVersion::from_reported(&version).map_err(harness_error)?;
        if reported != *tested.version() {
            return Err(untested(reported, &self.declaration));
        }
        let lines: Arc<dyn Lines> = Arc::new(Stream { _sink: sink });
        let process = self
            .seams
            .spawn
            .start(&plan, lines)
            .map_err(harness_error)?;
        if !launch.brief.is_empty() {
            let brief = steer::prompt(&launch.brief, launch.prompt.as_ref());
            if let Err(error) = self.seams.spawn.send(&process, &brief) {
                let _ = self.seams.spawn.end(&process);
                return Err(harness_error(error));
            }
        }
        let held = Held {
            session: plan.session.reported().into_owned(),
            version,
            process,
        };
        let reach = serde_json::to_string(&held).map_err(harness_error)?;
        Ok(Launched::new(plan.session, Reach::new(reach)))
    }

    /// The id of the next request that the control sends a session: `hive-`, the part of this
    /// control, and the count of the request.
    fn request(&self) -> String {
        let count = self.requests.fetch_add(1, Ordering::Relaxed) + 1;
        format!("hive-{:016x}-{count}", self.run)
    }
}

/// The settings files of a launch, each as its bytes: the profile's user settings, the
/// workspace's two, and the local settings at the root of the workspace's repository where that
/// root is not the workspace ([`repository_root`]). A file that is not there is none, and one that
/// is there and cannot be read is refused as one that does not read. A `.git` file that does not
/// read leaves the root unknown, and is refused as the local settings at the root that do not
/// read.
pub fn settings(profile: &Path, workspace: &Path) -> Result<Settings, Refused> {
    let read = |path: PathBuf, at: Where| match fs::read(path) {
        Ok(bytes) => Ok(Some(bytes)),
        Err(error) if error.kind() == io::ErrorKind::NotFound => Ok(None),
        Err(_) => Err(Refused::Unread(at)),
    };
    Ok(Settings {
        profile: read(profile.join(SETTINGS), Where::Profile)?,
        project: read(workspace.join(PROJECT), Where::Project)?,
        local: read(workspace.join(LOCAL), Where::Local)?,
        root_local: match repository_root(workspace) {
            Ok(Some(root)) if root != workspace => read(root.join(LOCAL), Where::RootLocal)?,
            Ok(_) => None,
            Err(_) => return Err(Refused::Unread(Where::RootLocal)),
        },
    })
}

/// The root at which Claude Code keeps the local settings of the git repository that holds this
/// folder: the nearest folder at or above it that holds `.git`, and where that `.git` is the file
/// of a worktree, the root of the main checkout, the folder above the common folder of git that the
/// worktree's folder of git names in its `commondir`. `None` outside a git repository.
///
/// It fails closed: where the `.git` file names no folder of git, or that folder has no
/// `commondir` that resolves, as in a submodule, the root is the folder that holds the `.git`
/// file, so its local settings are still read. A `.git` file that does not read is the error.
pub fn repository_root(folder: &Path) -> io::Result<Option<PathBuf>> {
    let Some(root) = folder.ancestors().find(|at| at.join(".git").exists()) else {
        return Ok(None);
    };
    let git = root.join(".git");
    if git.is_dir() {
        return Ok(Some(root.to_path_buf()));
    }
    let named = fs::read_to_string(&git)?;
    let main = || {
        let own = root.join(named.trim().strip_prefix("gitdir:")?.trim());
        let common = fs::read_to_string(own.join("commondir")).ok()?;
        let common = fs::canonicalize(own.join(common.trim())).ok()?;
        Some(common.parent()?.to_path_buf())
    };
    Ok(Some(main().unwrap_or_else(|| root.to_path_buf())))
}

/// The account of a placement, where it names one.
pub fn account(placement: &Placement) -> Option<&AccountRef> {
    match &**placement {
        PlacementFields::Chosen { account, .. } | PlacementFields::Observed { account, .. } => {
            account.as_ref()
        }
    }
}

/// The harness's id of a new session of a launch: the one that Hive gave the harness, and
/// otherwise Hive's own id of the session, a UUID as `--session-id` takes one.
pub fn id_of(launch: &Launch) -> Result<ExternalId, ControlError> {
    match &launch.harness_id {
        Some(id) => Ok(id.clone()),
        None => ExternalId::from_reported(&launch.session.to_string()).map_err(|error| {
            harness_error(io::Error::other(format!(
                "the id of the session gives no id of the harness: {error}"
            )))
        }),
    }
}

/// The session that a reach holds, or `Gone` where it does not read.
fn held(reach: &Reach) -> Result<Held, ControlError> {
    serde_json::from_str(reach.as_str()).map_err(|_| ControlError::Gone)
}

/// `Untested`, naming the harness of the declaration and this version.
fn untested(version: HarnessVersion, declaration: &Declaration) -> ControlError {
    ControlError::Untested(Untested {
        harness: declaration.harness.clone(),
        version,
    })
}

/// An error of the harness, with its words.
fn harness_error(error: impl std::error::Error + Send + Sync + 'static) -> ControlError {
    ControlError::Harness(Box::new(error))
}

/// An error of a line sent to a session: `Gone` where its process no longer takes one.
fn sent_error(error: io::Error) -> ControlError {
    match error.kind() {
        io::ErrorKind::NotFound | io::ErrorKind::BrokenPipe => ControlError::Gone,
        _ => harness_error(error),
    }
}

/// The stream of a launched session, which turns its lines into what its sink takes once B32's
/// third part joins. Until then it passes them over.
struct Stream {
    _sink: Arc<dyn Sink>,
}

impl Lines for Stream {
    fn line(&self, _at: u64, _line: &[u8]) {}
}

impl Control for ClaudeControl {
    fn installed(&self) -> Result<Tested, ControlError> {
        let Some(version) = self
            .seams
            .spawn
            .version(&self.seams.program, &super::env::EnvPlan::default())
            .map_err(harness_error)?
        else {
            return Err(harness_error(io::Error::other(
                "the installed harness reports no version",
            )));
        };
        let version = HarnessVersion::from_reported(&version).map_err(harness_error)?;
        self.declaration
            .tested(&version)
            .map_err(ControlError::Untested)
    }

    fn launch(
        &self,
        launch: Launch,
        tested: &Tested,
        sink: Arc<dyn Sink>,
    ) -> Result<Launched, ControlError> {
        self.given(tested)?;
        let start = Start::New(id_of(&launch)?);
        self.start(&launch, &start, tested, sink)
    }

    fn steer(&self, reach: &Reach, steer: Steer, tested: &Tested) -> Result<(), ControlError> {
        self.given(tested)?;
        let held = self.reached(reach, tested)?;
        self.able(Some(steer.needs()))?;
        let line = match &steer {
            Steer::FollowUp(text) => steer::prompt(text, None),
            Steer::Prompt { text, prompt } => steer::prompt(text, Some(prompt)),
            Steer::Interrupt => steer::interrupt(&self.request()),
            _ => return Err(ControlError::Cannot),
        };
        self.seams
            .spawn
            .send(&held.process, &line)
            .map_err(sent_error)
    }

    fn carry(
        &self,
        carry: CarryOver,
        tested: &Tested,
        sink: Arc<dyn Sink>,
    ) -> Result<Launched, ControlError> {
        self.given(tested)?;
        self.able(carry.needs())?;
        let (launch, start) = match carry {
            CarryOver::Resume {
                launch,
                from,
                fork: false,
            } => (launch, Start::Resume(from)),
            CarryOver::Resume {
                launch,
                from,
                fork: true,
            } => {
                let id = id_of(&launch)?;
                (launch, Start::Fork { from, id })
            }
            CarryOver::Fresh { launch, .. } => {
                let id = id_of(&launch)?;
                (launch, Start::New(id))
            }
            _ => return Err(ControlError::Cannot),
        };
        self.start(&launch, &start, tested, sink)
    }

    fn stop(&self, reach: &Reach, tested: &Tested) -> Result<(), ControlError> {
        self.given(tested)?;
        let held = self.reached(reach, tested)?;
        self.seams.spawn.end(&held.process).map_err(harness_error)
    }

    fn reattach(&self, reach: &Reach, sink: Arc<dyn Sink>) -> Result<(), ControlError> {
        let held = held(reach)?;
        let lines: Arc<dyn Lines> = Arc::new(Stream { _sink: sink });
        self.seams
            .spawn
            .attach(&held.process, 0, lines)
            .map_err(|_| ControlError::Gone)
    }
}
