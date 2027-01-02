//! The seams of a launch (`launched/commands.rs`) for the first case that Hive launches: a session that
//! the person starts by a command of their own, in one folder of one project on this node, on their own
//! login of the harness.
//!
//! | Seam | What it gives | What it refuses |
//! |---|---|---|
//! | placement | the model, the effort and the account that the router and the budgets give a launch, in the tier that the person named where they named one (`placing/launch.rs`) | what a budget, a pin or a limit of the project refuses, in their words, and what the look before the job refuses for the profile of the placement |
//! | workspace | the folder of the placement, one that a project file declares for the project on this node, as the file system resolves it | a folder that no file declares, one of another project, one that is not there now, a placement on another node |
//! | profile | with an account of the person's list, its profile of the harness on this node; with none, the default profile of the user. Right before the start, whether one may still start on it, and last the key of an account that pays by one, out of the vault (`first/keyed.rs`) | an account that is not listed or has no profile here; a handle that the vault does not hold, or does not give to this project |
//! | login | the profile's own, which the harness reads and Hive never does, or the key of an account that pays by one | an account of another provider, and one that names no key |
//! | definitions | none: the session runs as the person's own configuration makes it | a role |
//! | bodies | the brief and each prompt, kept as it was written once it is searched (`texts.rs`) | a text that holds a value of the vault, and one that cannot be searched |
//! | definitions of a run | what the files define for the project now, as for a run that a hook opens | nothing |
//! | sanitizer | that of the daemon itself, which is given what the file `sanitizer.toml` adds | nothing |
//!
//! Everything else is refused, and each refusal says in plain words what is missing
//! ([`NotLaunched`]). It is refused before the launch is recorded, so nothing is half done: what the
//! control would refuse once it reads the settings of the profile and of the workspace, and the managed ones
//! that it can see, is asked here by the same function ([`said::look`]). The words name a project by its path in the tree, and no folder
//! of the node but in the one refusal that gives a command to type.
//!
//! **What the folder and the profile bring.** Hooks that are not Hive's, servers, plugins and the like come into
//! the session from its folder and from its profile, and some act where Hive does not see it. `hive steer
//! launch` lists them and keeps the yes of the person (`launched/said.rs`). A launch is refused where one of
//! them has no yes, or where one changed since, whoever asked for it: the page and the terminal UI ask for no
//! such yes, so the refusal gives the command that does. A folder and a profile that bring nothing of the kind
//! need none.
//!
//! **The look before a launch is recorded** may go through thousands of files, so it is no part of the job, for
//! which every hook of every session waits. It is asked on the thread of the request, for each profile on which
//! the launch may be placed ([`Looks`]), and the job goes by what it found for the profile of the placement.
//! Where nobody looked in time, or not at that profile, the launch is refused. The same is asked again right
//! before the harness starts ([`Profiles::still`]), since the launch may have waited: what changed by then is a
//! launch that did not begin. What changes after that look, while the harness starts, nobody sees here.
//!
//! **The default profile** is `.claude` in the home folder of the user, whatever `CLAUDE_CONFIG_DIR` says in
//! the environment of the daemon: a daemon that was started in a shell has that shell's variables and one
//! that was started at logon has none, so the variable would put the same launch on one profile today and on
//! another tomorrow. Who has several profiles lists them in the accounts file. The folder of such a profile
//! is given as the file writes it and not as it resolves: on macOS the harness keeps the login of a profile
//! under the text by which its folder is named.
//!
//! **What is asked of the disk** is asked by that look, on the thread of the request: where each folder leads that a
//! project file names, whether the folder of the launch is there now, and whether that of each profile is. The job goes
//! by what it found ([`First::goes_by`]) and asks nothing, since every session waits for it: a named folder on a drive that
//! gives no answer would hold up all of them. So a launch waits for such a drive as long as the look may take
//! (`placing/laid.rs`), and is refused then.
//!
//! **What changed since that look** starts no session on what is not so any more. Where the project files name other folders by the
//! time of the job, or the accounts file another profile, the launch is refused, and the next one looks anew. What changed on the
//! disk is met right before the harness starts, off the writer ([`Profiles::still`]): the folder is asked for once more, and
//! what it and the profile bring.
//!
//! **A folder in which no session was yet** may be declared by the file of its own repository alone, which the daemon has not
//! read. The look then goes by the files with that checkout (`defined/tried.rs`), and so does the job, which finds them in the
//! look ([`Looked::files`]). The daemon takes the checkout up once the launch is in the log. The text of the folder, of which
//! a launch names the id, is the one that `hive steer launch` left (`launching/named.rs`).
//!
//! **An account that pays by a key** takes what the person launches themselves and nothing else, until they say which
//! other runs may spend there. That it has a budget of its own is asked where the launch is placed
//! (`placing/launch.rs`).
//!
//! The program of the harness and the places of the settings that an administrator manages are looked up
//! once, as the part starts ([`seams`]), and only while the setting steer of the
//! installation is on (`parts.rs`, `Part::may_launch_by`).

use std::collections::BTreeSet;
use std::io;
use std::iter;
use std::path::{Path, PathBuf};
use std::sync::{Arc, Mutex, MutexGuard, PoisonError};

use hive_adapter::Launch;
use hive_claude::adapter::harness;
use hive_claude::launch::args::Definition;
use hive_claude::launch::control::{Definitions, Logins, account};
use hive_claude::launch::env::{DEFAULT_PROFILE, KeyValue, Login};
use hive_claude::launch::native;
use hive_core::account::AccountKind;
use hive_core::actor::Actor;
use hive_core::clock::Clock;
use hive_core::event::run;
use hive_core::id::{AccountId, NodeId, ProjectId, SessionId, WorkspaceId};
use hive_core::name::RoleName;
use hive_core::place::Folder;
use hive_core::placement::{AccountRef, Placement, Tier};
use hive_registry::kinds::accounts::{self, ConfigDir};
use hive_registry::registry::Snapshot;

use crate::daemon::defined::{OfFiles, folder_there, path_of};
use crate::daemon::home;
use crate::daemon::launched::commands::{
    LaunchSeams, NotLaunched, Placed, Placing, Profiles, Runs, ToPlace, Workspaces,
};
use crate::daemon::launched::keys::{KeyOf, Records};
use crate::daemon::launched::said::{self, NO_YES};
use crate::daemon::launched::spawn::{POLICY, policy_under};
use crate::daemon::launching::named::Named;
use crate::daemon::launching::texts::Texts;
use crate::daemon::placing::laid::{LaunchStands, LaunchedIn, Looked, Looks, OtherFiles};
use crate::daemon::placing::launch;
use crate::daemon::served::Deciding;
use crate::doctor::checks::harness::claude;
use crate::doctor::machine::{Machine, Real};
use crate::sanitizer::HomeSanitizer;
use crate::setup::harness::keeps;
use crate::setup::shell::quoted;

mod keyed;

pub use keyed::{no_key, uncounted};

/// The seams of the first case, over what the definition files say.
pub struct First {
    files: OfFiles,
    /// Where the harness reads the settings that the administrator of the machine manages.
    managed: Vec<PathBuf>,
    /// What gives the policy of the harness that the keys of the user hold, as the start asks for it.
    policy: Policy,
    /// What the look before the launch found that the job places now.
    looked: Mutex<Option<Looked>>,
    /// The folders that launches named, for the look before one.
    left: Option<Named>,
    /// What opens the vault of the home, for the key of an account that pays by one.
    vault: keyed::Opens,
    /// The sessions that were placed on an account that pays by a key, and were given none yet.
    paying: Mutex<BTreeSet<SessionId>>,
}

/// Gives the policy of the harness that the keys of the user hold, or none.
type Policy = Box<dyn Fn() -> io::Result<Option<String>> + Send + Sync>;

impl First {
    /// The seams over `files`, with these settings of the administrator and this key of the user for the policy.
    fn over(files: OfFiles, managed: Vec<PathBuf>, policy: String) -> Self {
        Self {
            vault: keyed::of_the_home(&files),
            paying: Mutex::default(),
            files,
            managed,
            policy: Box::new(move || policy_under(&policy)),
            looked: Mutex::default(),
            left: None,
        }
    }
}

/// The seams of a launch over `files`, with the program of the harness that this node has and the settings
/// that its administrator manages. `guard` is the sanitizer of the daemon, by which each text that is sent is
/// searched (`texts.rs`) and the keeper of the session masks what the session writes.
pub fn seams(files: OfFiles, guard: Option<HomeSanitizer>) -> LaunchSeams {
    // The first on the path of the daemon, or the one that the vendor puts below the folder of the user.
    let found = claude(&Real).map(|(program, _)| program);
    LaunchSeams {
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

/// What looks at the folder and the profiles of a launch before its job, over the same files, by the time of `clock`.
pub fn looks(files: OfFiles, clock: Arc<dyn Clock>) -> Arc<dyn Looks> {
    let left = Some(Named::over(files.home(), clock));
    let first = First::over(files, Real.managed_settings(), POLICY.into());
    Arc::new(First { left, ..first })
}

/// The seams of [`seams`] with this program, these settings and this key of the user for the policy.
fn seams_with(
    files: OfFiles,
    program: Option<PathBuf>,
    managed: Vec<PathBuf>,
    policy: String,
) -> LaunchSeams {
    let first = Arc::new(First::over(files, managed.clone(), policy));
    LaunchSeams {
        placement: Some(Arc::new(ByTheRouter(Arc::clone(&first)))),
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

/// The placement of a launch by the router, in the job of the command (`placing/launch.rs`), on a profile on
/// which the look before the job lets one start.
struct ByTheRouter(Arc<First>);

impl Placing for ByTheRouter {
    fn place(&self, asked: &ToPlace, deciding: &mut dyn Deciding) -> io::Result<Placed> {
        let tier = match (asked.body.tier, &asked.actor) {
            (Some(tier), Some(Actor::Person { person })) => Some((tier, *person)),
            (Some(_), _) => return not("Only a person names the tier of a session."),
            (None, _) => None,
        };
        // The yes is one of the person, and no agent gives it.
        let is_of_a_person = matches!(&asked.actor, Some(Actor::Person { .. }));
        let knows = asked.body.unknown_events.filter(|_| is_of_a_person);
        let became = deciding
            .places(&launch::ToPlace {
                project: asked.body.project,
                role: asked.body.role.clone(),
                tier,
                node: asked.node,
                run: asked.run,
                opens: asked.opens,
                cap: None,
                knows,
                agent: asked.agent,
                session: asked.session,
            })
            .map_err(io::Error::other)?;
        match became.placed {
            // The session of a launch by the person has no agent above it and is no step of a workflow.
            Ok(placement) => {
                self.0.goes_by(deciding.looked());
                self.0.lets(&placement)?;
                if self.0.login(account(&placement))? == Login::Key {
                    if !is_of_a_person {
                        return not(
                            "Only the person launches a session on an account that pays by an API key.",
                        );
                    }
                    // By the files of now it pays, and by those that placed it it does not.
                    if !became.pays {
                        return not(NOT_IN_TIME);
                    }
                    lock(&self.0.paying).insert(asked.session);
                }
                Ok(Placed {
                    placement,
                    parent: None,
                    step: None,
                    events: became.events,
                    left: became.left,
                })
            }
            Err(no) => Err(NotLaunched::because(no.words).writing(became.events).into()),
        }
    }
}

/// Why nobody knows which accounts are listed, where a folder stands in the place of the accounts file. The registry reads
/// files alone and says nothing of it, so the list would count as an empty one.
pub fn instead_of_the_accounts(files: &OfFiles, snapshot: &Snapshot) -> Option<String> {
    in_its_place(files, snapshot).map(|file| {
        format!(
            "Hive launches nothing here yet: a folder stands in the place of the accounts file {}, so nobody knows on which account this session may start. Once it is moved away you can launch this again.",
            file.display()
        )
    })
}

/// The path of the accounts file where a folder stands there and no file was read.
pub fn in_its_place(files: &OfFiles, snapshot: &Snapshot) -> Option<PathBuf> {
    let file = files.home().join(accounts::ACCOUNTS_FILE);
    (accounts::of(snapshot).is_none() && file.is_dir()).then_some(file)
}

/// The program of the harness that was found on this node, where Hive can start it by itself: a script of
/// `npm`, which needs a shell, is none ([`native`]). A launch is then refused before it is recorded.
fn startable(found: Option<PathBuf>) -> Option<PathBuf> {
    found.filter(|program| native(program).is_ok())
}

/// Why a launch is refused of which the look before its job says nothing.
const NOT_IN_TIME: &str = "Hive launched nothing: it did not look in time at what the folder and the profile of this session bring, or the files that name them changed meanwhile. Launch again.";

fn lock<T>(of: &Mutex<T>) -> MutexGuard<'_, T> {
    of.lock().unwrap_or_else(PoisonError::into_inner)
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

    /// The folder of the profile of an account on this node, or of the user's default one for none. `stands` says whether the
    /// folder at a path is there, which the accounts file names so.
    fn profile_of(
        &self,
        snapshot: &Snapshot,
        account: Option<&AccountRef>,
        mut stands: impl FnMut(&ConfigDir, &Path) -> io::Result<bool>,
    ) -> io::Result<PathBuf> {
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
                let named = profile.config_dir.folder(self.files.person());
                let named = named.map(|folder| PathBuf::from(folder.as_str()));
                if let Some(folder) = named
                    && stands(&profile.config_dir, &folder)?
                {
                    return Ok(folder);
                }
                not(format!(
                    "The folder of the profile that the accounts file names for the account {} is not there.",
                    listed.account.name
                ))
            }
        }
    }
}

impl Workspaces for First {
    fn workspace(&self, project: ProjectId, placement: &Placement) -> io::Result<PathBuf> {
        let snapshot = self.snapshot();
        if placement.node() != self.files.node() {
            return not(
                "The launch is placed on another node, and this build launches on its own node alone.",
            );
        }
        let Some(LaunchedIn {
            project: of,
            path,
            stands,
        }) = self.found(placement)?.folder
        else {
            return not(format!(
                "No project file on this node declares the folder of this launch, and a session is launched in a folder of {} alone. Add it to the project file as a [[workspace]], or launch in a folder that is there. {}",
                named(&snapshot, project),
                launch::FROM_THEN_ON
            ));
        };
        if of != project {
            return not(format!(
                "The folder of this launch belongs to {}, and the launch names {}.",
                named(&snapshot, of),
                named(&snapshot, project)
            ));
        }
        match stands {
            LaunchStands::Itself => Ok(path),
            LaunchStands::Another => not(format!(
                "The path of the folder of {} in which this session would run leads to another folder now.",
                named(&snapshot, project)
            )),
            LaunchStands::Nothing => not(format!(
                "The folder of {} in which this session would run is not there any more.",
                named(&snapshot, project)
            )),
        }
    }
}

impl Profiles for First {
    fn profile(&self, placement: &Placement) -> io::Result<PathBuf> {
        self.profile_found(&self.found(placement)?, account(placement))
    }

    fn still(&self, launch: &Launch) -> io::Result<()> {
        // The job went by a look before it, and the launch waited for its turn since.
        let stands = folder_there(&launch.workspace);
        let stands = stands.map(|now| now.workspace(self.files.node()));
        if stands != Some(launch.placement.workspace()) {
            return not(
                "The folder in which this session would run is not there any more, or its path leads to another folder now. Launch again once it is back.",
            );
        }
        self.may_start(&launch.profile, &launch.workspace, None)
            .or_else(not)
    }

    fn key(&self, of: KeyOf<'_>, records: &Records<'_>) -> io::Result<KeyValue> {
        self.key_of(of, records)
    }
}

impl Looks for First {
    fn is_of_now(&self, looked: &Looked) -> bool {
        let now = self.files.named(&self.files.snapshot());
        let before = looked.files.as_ref().map(|files| &files.before);
        looked.named == now || before == Some(&now)
    }

    fn left(&self, named: WorkspaceId, here: NodeId) -> Option<Folder> {
        self.left.as_ref()?.folder(named, here)
    }

    fn looks(
        &self,
        workspace: WorkspaceId,
        tier: Option<Tier>,
        files: Option<OtherFiles>,
    ) -> Looked {
        let snapshot = match &files {
            Some(files) => Arc::clone(&files.snapshot),
            None => self.files.snapshot(),
        };
        let mut looked = Looked {
            named: self.files.named(&snapshot),
            instead: instead_of_the_accounts(&self.files, &snapshot),
            files,
            ..Looked::nothing_in(workspace)
        };
        let Some((project, folder)) = self.folder(&snapshot, workspace) else {
            return looked;
        };
        let folder = Path::new(folder.as_str());
        // It was asked for when the files were read. A link may lie at its path by now.
        let now = folder_there(folder);
        let stands = match &now {
            Some(now) if now.workspace(self.files.node()) == workspace => LaunchStands::Itself,
            Some(_) => LaunchStands::Another,
            None => LaunchStands::Nothing,
        };
        looked.folder = Some(LaunchedIn {
            project,
            path: folder.to_owned(),
            stands,
        });
        let listed = accounts::of(&snapshot)
            .into_iter()
            .flat_map(|file| &file.listed);
        for listed in iter::once(None).chain(listed.map(Some)) {
            let account = listed.map(|one| AccountRef::Listed {
                account: one.account.id,
            });
            let mut gone = None;
            let stands = |named: &ConfigDir, folder: &Path| {
                let is_there = self.files.profile(named).is_some();
                gone = (!is_there).then(|| folder.to_owned());
                Ok(is_there)
            };
            // An account without a profile here is refused by the job, in words of its own.
            let profile = self.profile_of(&snapshot, account.as_ref(), stands);
            let of = match &account {
                Some(AccountRef::Listed { account }) => Some(*account),
                _ => None,
            };
            let pays = listed.filter(|one| one.account.kind == AccountKind::Api);
            let pays = pays.zip(profile.as_ref().ok()).zip(now.as_ref());
            // The job says of a folder that is not there.
            let pays = pays.and_then(|((listed, profile), now)| {
                self.gets_no_key(&snapshot, listed, (project, now), profile)
            });
            let cannot = match (&gone, &profile) {
                (Some(folder), _) => Some(format!(
                    "has its profile in {}, which is not there",
                    folder.display()
                )),
                (None, Ok(profile)) if !keeps(self.files.home(), profile) => Some(format!(
                    "has a profile that Hive did not set up, in {}, so nothing would report the session: run hive setup claude with that --config-dir first",
                    profile.display()
                )),
                _ => pays,
            };
            looked.cannot.extend(of.zip(cannot));
            looked.gone.extend(gone);
            let Ok(profile) = profile else { continue };
            (looked.on)
                .entry(profile)
                .or_insert_with_key(|profile| self.may_start(profile, folder, tier).err());
        }
        looked
    }
}

impl First {
    /// Has the job that places a launch go by what the look before it found, or by nothing where nobody looked in time or the
    /// project files name other folders since.
    fn goes_by(&self, looked: Option<&Looked>) {
        *lock(&self.looked) = looked.filter(|looked| self.is_of_now(looked)).cloned();
    }

    /// The files by which the job goes that places a launch: those of the look before it, or those of now.
    fn snapshot(&self) -> Arc<Snapshot> {
        let looked = lock(&self.looked);
        let files = looked.as_ref().and_then(|looked| looked.files.as_ref());
        files.map_or_else(
            || self.files.snapshot(),
            |files| Arc::clone(&files.snapshot),
        )
    }

    /// What the look before the job found in the workspace of `placement`.
    fn found(&self, placement: &Placement) -> io::Result<Looked> {
        let looked = lock(&self.looked).clone();
        let looked = looked.filter(|looked| looked.workspace == placement.workspace());
        looked.map_or_else(|| not(NOT_IN_TIME), Ok)
    }

    /// The folder of the profile of an account, by what the look before the job found.
    fn profile_found(&self, looked: &Looked, account: Option<&AccountRef>) -> io::Result<PathBuf> {
        let stands = |_: &ConfigDir, folder: &Path| match looked.on.contains_key(folder) {
            false if !looked.gone.contains(folder) => not(NOT_IN_TIME),
            is_there => Ok(is_there),
        };
        self.profile_of(&self.snapshot(), account, stands)
    }

    /// Whether the look before the job lets a session start where the router placed it.
    fn lets(&self, placement: &Placement) -> io::Result<()> {
        let account = account(placement);
        Logins::stands(self, account)?;
        let looked = self.found(placement)?;
        let may = |may: Option<&Option<String>>| match may {
            Some(None) => Ok(()),
            Some(Some(why)) => not(why),
            None => not(NOT_IN_TIME),
        };
        let profile = self.profile_found(&looked, account)?;
        // The order passes such an account over, so the router places nothing there.
        if let Some(AccountRef::Listed { account: of }) = account
            && self.login(account)? == Login::Key
            && let Some(why) = looked.cannot.get(of)
        {
            let snapshot = self.snapshot();
            let name = &listed(&snapshot, *of)?.account.name;
            return not(format!("The account {name} {why}."));
        }
        may(looked.on.get(&profile))
    }

    /// Whether a session may start in `workspace` on `profile`, or why not, in words for the person: what the
    /// control asks before it starts one, so that a launch which it would refuse is not recorded, and the yes of
    /// the person to what the two bring (the module doc). `tier` is the one that the person named, for the
    /// command that asks. It may read thousands of files.
    fn may_start(
        &self,
        profile: &Path,
        workspace: &Path,
        tier: Option<Tier>,
    ) -> Result<(), String> {
        let home = self.files.home();
        if !keeps(home, profile) {
            return Err("Hive did not set up the profile of Claude Code on which this session would run, so nothing would report it: run hive setup claude first, with --config-dir where it is not the default profile.".to_owned());
        }
        let brings = said::look(home, profile, workspace, &self.managed, (self.policy)())
            .map_err(|refused| format!("The session cannot start there: {refused}."))?;
        if said::stands(home, profile, workspace, &brings) {
            return Ok(());
        }
        let unread: Vec<&str> = brings.unread().collect();
        if !unread.is_empty() {
            return Err(format!(
                "The session cannot start there: nobody knows what it would take up from its folder and its profile, since this does not read: {}. Mend it or take it away.",
                unread.join(", ")
            ));
        }
        let new = said::new_lines(home, profile, workspace, &brings).map(|new| new.len());
        let what = match new {
            None => format!("hooks, servers or the like {NO_YES}"),
            Some(0) => format!(
                "hooks, servers or the like {NO_YES} as they stand now: a value or a file behind one of them changed since your last yes, or one is gone"
            ),
            Some(count) => format!(
                "hooks, servers or the like {NO_YES}: {count} of them came or changed since your last yes"
            ),
        };
        Err(format!(
            "The folder or the profile of this session brings {what}. On the machine of this daemon, {}. It lists them, asks you once and launches.",
            self.to_type(workspace, tier)
        ))
    }

    /// The command that asks the person, as it is typed in a terminal, or the same in words where a path has a
    /// sign that no shell reads as it is.
    fn to_type(&self, workspace: &Path, tier: Option<Tier>) -> String {
        let home = self.files.home();
        let default = home::home(None, self.files.person().map(Path::to_owned));
        let other = (default.as_deref() != Some(home)).then_some(home);
        let (Some(folder), Some(other)) = (
            quoted(workspace),
            other.map(quoted).map_or(Some(None), |home| home.map(Some)),
        ) else {
            return "type hive steer launch with a --brief in that folder, for the home of this daemon".to_owned();
        };
        // The word of a tier is the one that the files and the command line write.
        let tier = tier.and_then(|tier| serde_json::to_value(tier).ok());
        let tier = tier.as_ref().and_then(|tier| tier.as_str());
        let tier = tier.map_or_else(String::new, |tier| format!(" --tier {tier}"));
        let with = other.map_or_else(String::new, |home| {
            format!(" with HIVE_HOME set to {}", home.word)
        });
        format!(
            "type this command{}: hive steer launch {}{tier} --brief \"...\"{with}",
            folder.shell_named(),
            folder.word
        )
    }
}

impl Logins for First {
    /// The login of the profile, which the harness reads itself, but for an account that pays by a key.
    fn login(&self, account: Option<&AccountRef>) -> io::Result<Login> {
        let Some(AccountRef::Listed { account }) = account else {
            return Ok(Login::Profile);
        };
        let snapshot = self.files.snapshot();
        Ok(match listed(&snapshot, *account)?.account.kind {
            AccountKind::Subscription => Login::Profile,
            AccountKind::Api => Login::Key,
        })
    }

    fn stands(&self, account: Option<&AccountRef>) -> io::Result<()> {
        let Some(AccountRef::Listed { account }) = account else {
            return Ok(());
        };
        let snapshot = self.files.snapshot();
        let listed = listed(&snapshot, *account)?;
        match listed.account.kind {
            AccountKind::Subscription => Ok(()),
            AccountKind::Api => keyed::handle_of(listed).map(drop),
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
        Ok(self.files.defined(&self.snapshot(), project))
    }
}

#[cfg(test)]
mod tests;
