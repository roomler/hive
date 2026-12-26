//! The seams of a launch (`launched/commands.rs`) for the first case that Hive launches: a session that
//! the person starts by a command of their own, in one folder of one project on this node, on their own
//! login of the harness.
//!
//! | Seam | What it gives | What it refuses |
//! |---|---|---|
//! | placement | the model, the effort and the account that the router and the budgets give a launch, in the tier that the person named where they named one (`placing/launch.rs`) | what a budget, a pin or a limit of the project refuses, in their words |
//! | workspace | the folder of the placement, one that a project file declares for the project on this node, as the file system resolves it | a folder that no file declares, one of another project, one that is not there now, a placement on another node |
//! | profile | with an account of the person's list, its profile of the harness on this node; with none, the default profile of the user | an account that is not listed or has no profile here, a profile that `hive setup` did not set up for this home, and one with whose settings no launch may start |
//! | login | the profile's own, which the harness reads and Hive never does | an account that pays by a key |
//! | definitions | none: the session runs as the person's own configuration makes it | a role |
//! | bodies | the brief and each prompt, kept as it was written once it is searched (`texts.rs`) | a text that holds a value of the vault, and one that cannot be searched |
//! | definitions of a run | what the files define for the project now, as for a run that a hook opens | nothing |
//! | sanitizer | that of the daemon itself, which is given what the file `sanitizer.toml` adds | nothing |
//!
//! Everything else is refused, and each refusal says in plain words what is missing
//! ([`NotLaunched`]). It is refused before the launch is recorded, so nothing is half done: what the
//! control would refuse once it reads the settings of the profile and of the workspace, and the managed ones
//! that it can see, is asked here by the same function ([`profile::check`]). The words name a project by its
//! path in the tree, and no folder of the node.
//!
//! **The default profile** is `.claude` in the home folder of the user, whatever `CLAUDE_CONFIG_DIR` says in
//! the environment of the daemon: a daemon that was started in a shell has that shell's variables and one
//! that was started at logon has none, so the variable would put the same launch on one profile today and on
//! another tomorrow. Who has several profiles lists them in the accounts file. The folder of such a profile
//! is given as the file writes it and not as it resolves: on macOS the harness keeps the login of a profile
//! under the text by which its folder is named.
//!
//! **What is asked of the disk.** The files of the registry are in memory, and each declared folder was
//! resolved as they were read (`defined.rs`, Each folder is asked for once). A launch asks whether its
//! folder is there now, whether the home holds the record of the profile, and what the few settings files
//! and, on Windows, one value in the registry of the user say, on the thread that writes the log. A folder
//! that leads to another machine is not among the declared ones that resolve, so none of this waits for a
//! network.
//!
//! The program of the harness and the places of the settings that an administrator manages are looked up
//! once, as the part starts ([`seams`]), and only while the setting steer of the
//! installation is on (`parts.rs`, `Part::may_launch_by`).

use std::io;
use std::path::{Path, PathBuf};
use std::sync::Arc;

use hive_adapter::Launch;
use hive_claude::adapter::harness;
use hive_claude::launch::args::Definition;
use hive_claude::launch::control::{Definitions, Logins, account, settings};
use hive_claude::launch::env::{DEFAULT_PROFILE, Login};
use hive_claude::launch::{Refused, native, profile};
use hive_core::account::AccountKind;
use hive_core::actor::Actor;
use hive_core::event::run;
use hive_core::id::{AccountId, ProjectId, WorkspaceId};
use hive_core::name::RoleName;
use hive_core::place::Folder;
use hive_core::placement::{AccountRef, Placement};
use hive_registry::kinds::accounts;
use hive_registry::registry::Snapshot;

use crate::daemon::defined::{OfFiles, folder_there, path_of};
use crate::daemon::launched::commands::{
    LaunchSeams, NotLaunched, Placed, Placing, Profiles, Runs, ToPlace, Workspaces,
};
use crate::daemon::launched::spawn::{POLICY, policy_under};
use crate::daemon::launching::texts::Texts;
use crate::daemon::placing::launch;
use crate::daemon::served::Deciding;
use crate::doctor::checks::harness::claude;
use crate::doctor::machine::{Machine, Real};
use crate::sanitizer::HomeSanitizer;
use crate::setup::harness::keeps;

/// The seams of the first case, over what the definition files say.
pub struct First {
    files: OfFiles,
    /// Where the harness reads the settings that the administrator of the machine manages.
    managed: Vec<PathBuf>,
    /// What gives the policy of the harness that the keys of the user hold, as the start asks for it.
    policy: Policy,
}

/// Gives the policy of the harness that the keys of the user hold, or none.
type Policy = Box<dyn Fn() -> io::Result<Option<String>> + Send + Sync>;

/// The seams of a launch over `files`, with the program of the harness that this node has and the settings
/// that its administrator manages. `guard` is the sanitizer of the daemon, by which each text that is sent is
/// searched (`texts.rs`) and the keeper of the session masks what the session writes.
pub fn seams(files: OfFiles, guard: Option<HomeSanitizer>) -> LaunchSeams {
    // The first on the path of the daemon, or the one that the vendor puts below the folder of the user.
    let found = claude(&Real).map(|(program, _)| program);
    LaunchSeams {
        placement: Some(Arc::new(ByTheRouter)),
        bodies: Some(Arc::new(Texts(guard.clone()))),
        sanitizer: guard,
        ..seams_with(
            files,
            startable(found),
            Real.managed_settings(),
            POLICY.into(),
        )
    }
}

/// The seams of [`seams`] with this program, these settings and this key of the user for the policy.
fn seams_with(
    files: OfFiles,
    program: Option<PathBuf>,
    managed: Vec<PathBuf>,
    policy: String,
) -> LaunchSeams {
    let first = Arc::new(First {
        files,
        managed: managed.clone(),
        policy: Box::new(move || policy_under(&policy)),
    });
    LaunchSeams {
        placement: None,
        workspace: Some(Arc::clone(&first) as Arc<dyn Workspaces>),
        profile: Some(Arc::clone(&first) as Arc<dyn Profiles>),
        logins: Some(Arc::clone(&first) as Arc<dyn Logins>),
        definitions: Some(Arc::clone(&first) as Arc<dyn Definitions>),
        runs: Some(first),
        program,
        managed,
        bodies: None,
        sanitizer: None,
    }
}

/// The placement of a launch by the router, in the job of the command (`placing/launch.rs`).
struct ByTheRouter;

impl Placing for ByTheRouter {
    fn place(&self, asked: &ToPlace, deciding: &mut dyn Deciding) -> io::Result<Placed> {
        let tier = match (asked.body.tier, &asked.actor) {
            (Some(tier), Some(Actor::Person { person })) => Some((tier, *person)),
            (Some(_), _) => return not("Only a person names the tier of a session."),
            (None, _) => None,
        };
        let became = deciding
            .places(&launch::ToPlace {
                project: asked.body.project,
                role: asked.body.role.clone(),
                tier,
                node: asked.node,
                run: asked.run,
                opens: asked.opens,
                cap: None,
                agent: asked.agent,
                session: asked.session,
            })
            .map_err(io::Error::other)?;
        match became.placed {
            // The session of a launch by the person has no agent above it and is no step of a workflow.
            Ok(placement) => Ok(Placed {
                placement,
                parent: None,
                step: None,
                events: became.events,
                left: became.left,
            }),
            Err(no) => Err(NotLaunched::because(no.words).writing(became.events).into()),
        }
    }
}

/// The program of the harness that was found on this node, where Hive can start it by itself: a script of
/// `npm`, which needs a shell, is none ([`native`]). A launch is then refused before it is recorded.
fn startable(found: Option<PathBuf>) -> Option<PathBuf> {
    found.filter(|program| native(program).is_ok())
}

/// The refusal of a launch in these words.
fn not<T>(words: impl Into<String>) -> io::Result<T> {
    Err(NotLaunched::because(words).into())
}

/// The project `project` as the person names it: by its path in the tree, or by its id where no file
/// declares it.
fn named(snapshot: &Snapshot, project: ProjectId) -> String {
    let path = path_of(snapshot, project).unwrap_or_else(|| project.to_string());
    format!("the project {path}")
}

/// An account of the person's list, or the refusal where the list does not hold it.
fn listed(snapshot: &Snapshot, id: AccountId) -> io::Result<&accounts::Listed> {
    let listed = accounts::of(snapshot)
        .into_iter()
        .flat_map(|file| &file.listed);
    match listed.into_iter().find(|one| one.account.id == id) {
        Some(one) => Ok(one),
        None => not("The accounts file does not hold the account of this launch any more."),
    }
}

impl First {
    /// The folder of the workspace `workspace` with its project, where a project file declares it on this
    /// node: the first of the files that names it, as a run in it is filed.
    fn folder(&self, snapshot: &Snapshot, workspace: WorkspaceId) -> Option<(ProjectId, Folder)> {
        let mut folders = self.files.folders(snapshot).into_iter();
        folders
            .find(|one| one.workspace == workspace)
            .map(|one| (one.project, one.folder))
    }

    /// The folder of the profile of an account on this node, or of the user's default one for none.
    fn profile_of(&self, snapshot: &Snapshot, account: Option<&AccountRef>) -> io::Result<PathBuf> {
        match account {
            None => match self.files.person() {
                Some(person) => Ok(person.join(DEFAULT_PROFILE)),
                None => not(
                    "The daemon does not know the home folder of its user, so it knows no profile of Claude Code to launch on.",
                ),
            },
            Some(AccountRef::Fingerprint { .. }) => not(
                "The account of this launch is not in the accounts file, so nothing says in which profile it is signed in.",
            ),
            Some(AccountRef::Listed { account }) => {
                let listed = listed(snapshot, *account)?;
                let mut profiles = (listed.profiles.iter()).filter(|one| one.harness == harness());
                let Some(profile) = profiles.next() else {
                    return not(format!(
                        "The accounts file names no profile of Claude Code for the account {} on this node.",
                        listed.account.name
                    ));
                };
                let there = self.files.profile(&profile.config_dir);
                match (profile.config_dir.folder(self.files.person())).filter(|_| there.is_some()) {
                    Some(folder) => Ok(PathBuf::from(folder.as_str())),
                    None => not(format!(
                        "The folder of the profile that the accounts file names for the account {} is not there.",
                        listed.account.name
                    )),
                }
            }
        }
    }
}

impl Workspaces for First {
    fn workspace(&self, project: ProjectId, placement: &Placement) -> io::Result<PathBuf> {
        let snapshot = self.files.snapshot();
        if placement.node() != self.files.node() {
            return not(
                "The launch is placed on another node, and this build launches on its own node alone.",
            );
        }
        let Some((of, folder)) = self.folder(&snapshot, placement.workspace()) else {
            return not(format!(
                "No project file on this node declares the folder of this launch, and a session is launched in a folder of {} alone. Add it to the project file as a [[workspace]], or launch in a folder that is there. A project file in a repository counts once a session that Hive follows started there.",
                named(&snapshot, project)
            ));
        };
        if of != project {
            return not(format!(
                "The folder of this launch belongs to {}, and the launch names {}.",
                named(&snapshot, of),
                named(&snapshot, project)
            ));
        }
        // The folder was asked for when the files were read. A link may lie at its path by now.
        let path = PathBuf::from(folder.as_str());
        match folder_there(&path) {
            Some(now) if now.workspace(placement.node()) == placement.workspace() => Ok(path),
            Some(_) => not(format!(
                "The path of the folder of {} in which this session would run leads to another folder now.",
                named(&snapshot, project)
            )),
            None => not(format!(
                "The folder of {} in which this session would run is not there any more.",
                named(&snapshot, project)
            )),
        }
    }
}

impl Profiles for First {
    fn profile(&self, placement: &Placement) -> io::Result<PathBuf> {
        let snapshot = self.files.snapshot();
        let folder = self.profile_of(&snapshot, account(placement))?;
        if !keeps(self.files.home(), &folder) {
            return not(
                "Hive did not set up the profile of Claude Code on which this session would run, so nothing would report it: run hive setup claude first, with --config-dir where it is not the default profile.",
            );
        }
        let Some((_, workspace)) = self.folder(&snapshot, placement.workspace()) else {
            return not("No project file on this node declares the folder of this launch.");
        };
        self.may_start(&folder, Path::new(workspace.as_str()))?;
        Ok(folder)
    }
}

impl First {
    /// Asks of the settings of the profile and of the workspace, and of the managed ones, what the control asks
    /// before it starts the session, so that a launch which it would refuse is not recorded.
    fn may_start(&self, profile: &Path, workspace: &Path) -> io::Result<()> {
        let read = settings(profile, workspace).and_then(|mut settings| {
            settings.managed = (self.managed.iter())
                .filter_map(|file| std::fs::read(file).ok())
                .collect();
            settings.policy =
                (self.policy)().map_err(|error| Refused::PolicyUnread(error.to_string()))?;
            profile::check(&settings)
        });
        read.or_else(|refused| not(format!("The session cannot start there: {refused}.")))
    }
}

impl Logins for First {
    /// The login of the profile, always: the harness reads it itself.
    fn login(&self, _: Option<&AccountRef>) -> io::Result<Login> {
        Ok(Login::Profile)
    }

    fn stands(&self, account: Option<&AccountRef>) -> io::Result<()> {
        let Some(AccountRef::Listed { account }) = account else {
            return Ok(());
        };
        let snapshot = self.files.snapshot();
        let listed = listed(&snapshot, *account)?;
        match listed.account.kind {
            AccountKind::Subscription => Ok(()),
            AccountKind::Api => not(format!(
                "The account {} pays by an API key, and Hive gives no session a key yet: launch on an account with a login of its own.",
                listed.account.name
            )),
        }
    }
}

impl Definitions for First {
    /// None: a launch in a role is refused before it is recorded ([`Definitions::stands`]).
    fn definition(&self, launch: &Launch) -> io::Result<Definition> {
        Definitions::stands(self, launch.role.as_ref())?;
        Ok(Definition::default())
    }

    fn stands(&self, role: Option<&RoleName>) -> io::Result<()> {
        match role {
            None => Ok(()),
            Some(role) => not(format!(
                "Hive does not launch a session in a role yet, so the role {role} is not given to it: launch without a role."
            )),
        }
    }
}

impl Runs for First {
    fn defined(&self, project: ProjectId) -> io::Result<run::Defined> {
        Ok(self.files.defined(&self.files.snapshot(), project))
    }
}

#[cfg(test)]
mod tests;
