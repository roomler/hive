//! Launching Claude Code: a session that Hive starts headless, with the stream of JSON in and out,
//! from a placement, a brief and the person's definitions.
//!
//! A launch runs the vendor's own program, unmodified, under the configuration folder of the
//! profile that the placement chose (`CLAUDE_CONFIG_DIR`, or no variable for the default profile of the
//! user, [`env::is_default`]), in the workspace, with:
//!
//! - the model and the effort of the placement, each set in one place, the flags `--model` and
//!   `--effort`, and every variable that would override either removed from the environment of
//!   the launched process only ([`env::OVERRIDES`]);
//! - the most that the session may spend, where a budget holds it (`--max-budget-usd`): the harness
//!   itself stops the session there, since no budget of Hive reaches into a turn that runs;
//! - the login of the placement's account: the person's own login of the profile, or the key of an
//!   API account in `ANTHROPIC_API_KEY` alone ([`env::Login`]), which is asked for last, and with which no
//!   settings file of the workspace may lead the session to another machine ([`env::REROUTES`]);
//! - the folder of Anthropic profiles (`ANTHROPIC_CONFIG_DIR`) set to the session's own, which holds
//!   no profile, so that no active profile of the machine ranks above that login
//!   ([`env::make_anthropic_folder`]);
//! - the session's id, which Hive gives (`--session-id`), so that the session's id in Hive is the
//!   one derived from it before the harness says anything;
//! - the permission mode `default`, and every call that asks answered through Hive
//!   (`--permission-prompt-tool stdio`);
//! - the role, rendered into the JSON text of an agent definition (`--agents`, `--agent`), where
//!   the launch has one, which names the session's own model and no effort ([`render::agents`]);
//! - the connectors of the role and the project, where the person defined any, in a file of the
//!   session's own folder that `--mcp-config` names ([`render::write_connectors`]);
//! - the hooks that wait, at each point where a rule of the person can act, in a settings file of
//!   the session's own folder that `--settings` names ([`rules`]), and beside the profile's hooks,
//!   which report the session;
//! - no flag that widens what the session may do, unless the person's definition asks for it
//!   ([`args::render`]).
//!
//! [`plan`] decides all of it before anything starts, and refuses a launch that would break one of
//! these rules ([`Refused`]). The control ([`control::ClaudeControl`]) reads what the plan needs,
//! makes the session's folder of Anthropic profiles, holds the version of the program against the
//! token, and starts the process through its seam ([`spawn::Spawn`]).

pub mod args;
pub mod brings;
pub mod control;
pub mod env;
pub mod profile;
pub mod rest;
pub mod root;
pub mod rules;
pub mod spawn;
pub mod stream;

use std::fmt;
use std::path::{Path, PathBuf};

use hive_adapter::Launch;
use hive_core::cost::Money;
use hive_core::id::ExternalId;
use hive_core::placement::{Placement, PlacementFields};

use self::args::{Arg, Asked, Definition, Mode, Widening};
use self::env::Login;
use self::profile::{Settings, Where};
use self::spawn::Plan;
use crate::render;

/// How a process of a session starts: a new session, a session that goes on, or a fork of one.
#[derive(Clone, PartialEq, Eq, Debug)]
pub enum Start {
    /// A new session, under the id that Hive gives it.
    New(ExternalId),
    /// The session goes on under its own id. A resume names no id of its own.
    Resume(ExternalId),
    /// A new session that goes on from another, which stays as it was.
    Fork {
        /// The session that it goes on from.
        from: ExternalId,
        /// The id that Hive gives the new session.
        id: ExternalId,
    },
}

impl Start {
    /// The harness's id of the session that the process runs.
    pub fn session(&self) -> &ExternalId {
        match self {
            Self::New(id) | Self::Resume(id) | Self::Fork { id, .. } => id,
        }
    }

    /// The flags that say which session the process runs.
    fn args(&self) -> Vec<Arg> {
        match self {
            Self::New(id) => vec![Arg::SessionId(id.clone())],
            Self::Resume(from) => vec![Arg::Resume(from.clone())],
            Self::Fork { from, id } => vec![
                Arg::Resume(from.clone()),
                Arg::ForkSession,
                Arg::SessionId(id.clone()),
            ],
        }
    }

    /// Every id that the start names.
    fn ids(&self) -> Vec<&ExternalId> {
        match self {
            Self::New(id) | Self::Resume(id) => vec![id],
            Self::Fork { from, id } => vec![from, id],
        }
    }
}

/// Why a launch was refused before anything started.
#[derive(Clone, PartialEq, Eq, Debug)]
pub enum Refused {
    /// The program of the harness is a script that needs a shell to run, such as a `.cmd` shim of
    /// Windows. Hive starts no shell: the native binary is asked for.
    Shim,
    /// The program of the harness is not named by an absolute path, so the folder the process
    /// starts in could choose it.
    NotAbsolute,
    /// The program of the harness is not named with its ending `.exe`, on Windows. What the name
    /// starts would then depend on who starts it: the standard library adds the ending, and the
    /// system does not.
    NoEnding,
    /// An id of a session is not the UUID that the harness takes, so it names no session and no
    /// folder of one.
    Id,
    /// The role that the definition renders is not the launch's.
    Role,
    /// The connectors of the definition do not read as an MCP configuration, a JSON object whose
    /// `mcpServers` is an object.
    Connectors,
    /// A fork names the session that it forks as its own new id, so it would go on as the session
    /// it keeps.
    ForkOfItself,
    /// A fresh session carries its handoff or its pack as its brief, and the brief is empty.
    NoBrief,
    /// The cap of the session is nothing, so it could start no request.
    NothingLeft,
    /// The profile has not been set up for Hive (B12's setup), so its hooks would not report.
    NotSetUp,
    /// This settings file turns every hook off (`disableAllHooks`), so no hook would report the session and
    /// no rule would act in it.
    HooksOff(Where),
    /// This source of managed settings takes back what a launch gives its session, by this key
    /// ([`profile::TAKES`]).
    Takes(Where, &'static str),
    /// This settings file is there and does not read as JSON.
    Unread(Where),
    /// Whether the keys of the user hold a policy could not be read ([`spawn::Spawn::policy`]), for this
    /// reason, which names no content of it.
    PolicyUnread(String),
    /// A file of git in the workspace does not read, its `.git` or the `commondir` to which that leads
    /// ([`root`]), so the local settings of its repository are not known.
    UnreadGit,
    /// The files of git in the workspace lead to another machine, or nobody can tell where they lead
    /// ([`root`]), so the local settings of its repository are not known.
    Elsewhere,
    /// The path of the workspace can be read in more than one way ([`root`]), so the files that the
    /// session would read are not known.
    Unsure,
    /// This settings file of the checkout leads to another machine, or nobody can tell where it leads
    /// ([`root`]), so what it sets is not known.
    Away(Where),
    /// This settings file sets this variable, which overrides what Hive sets in one place.
    Overridden(Where, &'static str),
    /// This settings file of the workspace sets `apiKeyHelper`, whose key ranks above the login of
    /// the profile and would put the session on another account.
    Helper(Where),
    /// The session pays by a key, and this settings file of the workspace sets this variable, which could lead the
    /// key to another machine ([`env::REROUTES`]).
    Rerouted(Where, &'static str),
    /// A flag widens what the session may do in a way that no definition of the person asked for.
    Widens(Widening),
    /// `--agent` is given without `--agents`, or `--agents` without `--agent`
    /// ([`args::render`]).
    Unpaired,
    /// The value of this flag is empty, is not text, or begins with `-`, and could be read as
    /// another flag.
    Value(&'static str),
    /// The command line would be this many characters long, past what Windows starts
    /// ([`COMMAND_LINE_MOST`]): the role's definition is too long to pass as a flag.
    TooLong(usize),
}

/// Whom to ask and where to look, where a source of managed settings refuses a launch.
fn remedy(at: Where) -> &'static str {
    match at {
        Where::Managed => "Ask the administrator of the machine to take it out",
        Where::Served => {
            "It may come from the server of the organisation of this login, so ask whoever manages Claude Code there. Any program of yours can write the file as well, a session among them: where no organisation manages this login, look at what did and remove the file"
        }
        Where::OfUser => {
            "Any program of yours can write there, a session among them, so look at what did, and put the value `Settings` right or remove it"
        }
        Where::Profile | Where::Project | Where::Local | Where::RootLocal => "Move it out",
    }
}

impl fmt::Display for Refused {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::Shim => write!(f, "the program of the harness needs a shell to run: {NAME_IT}"),
            Self::NotAbsolute => {
                f.write_str("the program of the harness is not named by an absolute path")
            }
            Self::NoEnding => write!(
                f,
                "the program of the harness is not named with its ending: {NAME_IT}"
            ),
            Self::Id => f.write_str("an id of a session is not a UUID"),
            Self::Role => f.write_str("the definition renders another role than the launch's"),
            Self::Connectors => f.write_str(
                "the connectors of the definition do not read as an MCP configuration with an object of servers",
            ),
            Self::ForkOfItself => {
                f.write_str("a fork gives the new session the id of the session that it forks")
            }
            Self::NoBrief => f.write_str(
                "a fresh session carries its handoff or its pack as its brief, and the brief is empty",
            ),
            Self::NothingLeft => f.write_str(
                "the budget that holds the session has nothing left, so the session could do nothing",
            ),
            Self::NotSetUp => {
                f.write_str("the profile is not set up for Hive: run `hive setup claude` on it first")
            }
            Self::Takes(at, profile::SKILL_SHELL_OFF) => write!(
                f,
                "`{}` in {at} is not `true`, so a skill could run commands as it loads, which no rule would judge. {}",
                profile::SKILL_SHELL_OFF,
                remedy(*at)
            ),
            Self::Takes(at, key) => write!(
                f,
                "`{key}` in {at} would keep Hive's hooks from running, so no hook would report the session and no rule would act in it. {}",
                remedy(*at)
            ),
            Self::HooksOff(at) => write!(
                f,
                "{at} turns every hook off, so no hook would report the session and no rule would act in it: take `disableAllHooks` out"
            ),
            Self::Unread(at @ (Where::Served | Where::OfUser)) => write!(
                f,
                "{at} does not read as JSON, and it could keep Hive's hooks from running. {}",
                remedy(*at)
            ),
            Self::Unread(at) => write!(f, "{at} does not read as JSON"),
            Self::PolicyUnread(why) => write!(
                f,
                "{} does not read, and it could keep Hive's hooks from running: {why}. {}",
                Where::OfUser,
                remedy(Where::OfUser)
            ),
            Self::UnreadGit => f.write_str(
                "a file of git in the workspace, its `.git` or the `commondir` to which that leads, does not read, so the local settings of its repository are not known: make the worktree again, or launch in another checkout",
            ),
            Self::Elsewhere => f.write_str(
                "the files of git in the workspace, its `.git` or the `commondir` to which that leads, lead to another machine, or to a folder that does not say what it is, as one that you may not look at, or to where nobody can tell, so the local settings of its repository are not known: launch in a checkout that lies on one machine with its repository, make the worktree again where both name that machine alike, or give yourself the right to look at the folders of the repository",
            ),
            Self::Unsure => f.write_str(
                "the path of the workspace can be read in more than one way, as with a folder whose name ends in a blank or is that of a device, so the settings that the session would read are not known: launch in a folder with a plain path",
            ),
            Self::Away(at) => write!(
                f,
                "{at} leads to another machine, or to where nobody can tell, so what it sets is not known: put the file itself there"
            ),
            Self::Overridden(at @ (Where::Managed | Where::Served | Where::OfUser), name) => write!(
                f,
                "`env` in {at} sets {name}, which would take from the session what Hive gives it in one place. {}",
                remedy(*at)
            ),
            Self::Overridden(at, name) => write!(
                f,
                "{at} sets {name} in its `env`, which overrides what Hive sets for the session in one place: move it out"
            ),
            Self::Helper(at) => write!(
                f,
                "{at} sets `apiKeyHelper`, which would put the session on another account than the placement's: move it out"
            ),
            Self::Rerouted(at, name) => write!(
                f,
                "{at} sets {name} in its `env`, which could lead the API key of this session to another machine: move it out, or set it in the profile's settings or for the whole machine"
            ),
            Self::Widens(widening) => write!(
                f,
                "the launch would widen what the session may do ({widening:?}), and no definition of the person asks for it"
            ),
            Self::Unpaired => f.write_str(
                "`--agent` and `--agents` come together: the session runs as the role that the launch renders, and as no other",
            ),
            Self::Value(flag) => write!(
                f,
                "the value of {flag} is empty, is not text, or begins with `-`"
            ),
            Self::TooLong(length) => write!(
                f,
                "the command line of the launch would be {length} characters long, past the {COMMAND_LINE_MOST} that Windows starts: shorten the role's definition"
            ),
        }
    }
}

impl std::error::Error for Refused {}

/// The most characters of a command line that Windows starts, without its terminating null: the
/// bound of `CreateProcessW` is 32,767 with it. A launch is held to it on every system, so that a
/// role that starts on one starts on all three.
pub const COMMAND_LINE_MOST: usize = 32_766;

/// The length of the command line that the standard library of Rust builds on Windows from a
/// program and its words, in UTF-16 units: the program in quotes, and each word after a space,
/// in quotes where it is empty or holds a space or a tab, with a backslash before each quote and
/// the backslashes before a quote, or before the closing quote, doubled.
pub fn command_line_length(program: &Path, words: &[String]) -> usize {
    let program = program.to_string_lossy();
    let mut length = 2 + program.encode_utf16().count();
    for word in words {
        let quoted = word.is_empty() || word.contains([' ', '\t']);
        let mut backslashes = 0;
        length += 1;
        for each in word.chars() {
            if each == '\\' {
                backslashes += 1;
            } else {
                if each == '"' {
                    length += backslashes + 1;
                }
                backslashes = 0;
            }
            length += each.len_utf16();
        }
        if quoted {
            length += backslashes + 2;
        }
    }
    length
}

/// What a person gives in the place of a program that Hive does not start, in the words of each
/// refusal of one.
const NAME_IT: &str = if cfg!(windows) {
    "give the whole path of the native binary of Claude Code, which ends in `claude.exe`"
} else {
    "give the whole path of the native binary of Claude Code"
};

/// The extensions of a program that runs only through a shell, in lower case.
const SHIMS: &[&str] = &["cmd", "bat", "ps1"];

/// The flags of the model and the effort of a placement: the one place where a launch sets them.
pub fn dials(placement: &Placement) -> Vec<Arg> {
    let (model, effort) = match &**placement {
        PlacementFields::Chosen { model, effort, .. } => (Some(model.clone()), effort.clone()),
        PlacementFields::Observed { model, effort, .. } => (model.clone(), effort.clone()),
    };
    model
        .map(Arg::Model)
        .into_iter()
        .chain(effort.map(Arg::Effort))
        .collect()
}

/// Whether a text is a UUID in its usual form: 32 hexadecimal digits in groups of 8, 4, 4, 4 and
/// 12, split by `-`.
pub fn is_uuid(text: &str) -> bool {
    let groups: Vec<&str> = text.split('-').collect();
    groups.len() == 5
        && groups
            .iter()
            .zip([8, 4, 4, 4, 12])
            .all(|(group, len)| group.len() == len && group.bytes().all(|b| b.is_ascii_hexdigit()))
}

/// The session's own folder under the folder of the launched sessions, named by its id, which
/// [`plan`] has checked to be a UUID.
pub fn folder(sessions: &Path, session: &ExternalId) -> PathBuf {
    sessions.join(session.as_str())
}

/// Whether `program` is one that Hive starts: a native binary, named by an absolute path and on
/// Windows with its ending. The plan of a launch and the question for the version both ask this,
/// so that they never judge one name differently.
pub fn native(program: &Path) -> Result<(), Refused> {
    // Windows drops the dots and the spaces at the end of a file name, and so does the standard
    // library before it decides to run a file through `cmd.exe`: `claude.cmd. ` is `claude.cmd`.
    let name = program
        .file_name()
        .map(|name| name.to_string_lossy())
        .unwrap_or_default();
    let shim = name
        .trim_end_matches(['.', ' '])
        .rsplit_once('.')
        .is_some_and(|(_, extension)| {
            SHIMS
                .iter()
                .any(|shim| extension.eq_ignore_ascii_case(shim))
        });
    if shim {
        return Err(Refused::Shim);
    }
    if !program.is_absolute() {
        return Err(Refused::NotAbsolute);
    }
    let ending = name
        .rsplit_once('.')
        .is_some_and(|(_, extension)| extension.eq_ignore_ascii_case("exe"));
    if cfg!(windows) && !ending {
        return Err(Refused::NoEnding);
    }
    Ok(())
}

/// What a launch, a resume or a fork starts: the flags, the environment, the folders and the id,
/// where every flag that widens was asked for by the person's definition.
///
/// It checks, in this order, and refuses at the first that fails: that the program is one
/// that Hive starts ([`native`]); that every id is a UUID; that a fork gives a new id; that the
/// definition renders the launch's role; that its connectors read as an MCP configuration; that a
/// cap leaves the session something to spend; that the profile's settings are there, that every settings file that is there reads, that Hive's
/// setup stands in the profile's, that none sets an override, and that no settings file of the
/// workspace sets `apiKeyHelper` ([`profile::check`]); that with a key none of these leads the session to another
/// machine ([`profile::keeps_the_way`]); that every flag renders
/// ([`args::render`]); and that the command line stays within what Windows starts
/// ([`COMMAND_LINE_MOST`]).
pub fn plan(
    launch: &Launch,
    start: &Start,
    definition: &Definition,
    login: Login,
    settings: &Settings,
    program: &Path,
    sessions: &Path,
) -> Result<Plan, Refused> {
    native(program)?;
    if !start.ids().iter().all(|id| is_uuid(id.as_str())) {
        return Err(Refused::Id);
    }
    if let Start::Fork { from, id } = start
        && from == id
    {
        return Err(Refused::ForkOfItself);
    }
    if definition.role.as_ref().map(|role| &role.name) != launch.role.as_ref() {
        return Err(Refused::Role);
    }
    if definition
        .connectors
        .as_deref()
        .is_some_and(|config| !render::is_mcp_config(config))
    {
        return Err(Refused::Connectors);
    }
    if launch.cap == Some(Money::ZERO) {
        return Err(Refused::NothingLeft);
    }
    profile::check(settings)?;
    if login == Login::Key {
        profile::keeps_the_way(settings)?;
    }
    let folder = folder(sessions, start.session());
    let mut args = vec![
        Arg::Print,
        Arg::InputStreamJson,
        Arg::OutputStreamJson,
        Arg::Verbose,
        Arg::ReplayUserMessages,
        Arg::IncludeHookEvents,
    ];
    args.extend(start.args());
    args.extend(dials(&launch.placement));
    args.extend(launch.cap.map(Arg::MaxBudget));
    args.push(Arg::PermissionMode(Mode::Default));
    args.push(Arg::PermissionPromptStdio);
    if let Some(role) = &definition.role {
        args.push(Arg::Agents(render::agents(role)));
        args.push(Arg::Agent(role.name.clone()));
    }
    args.push(Arg::Settings(rules::file(&folder)));
    if definition.connectors.is_some() {
        args.push(Arg::McpConfig(render::connectors_file(&folder)));
    }
    let words = args::render(&args, &Asked::by(definition))?;
    let length = command_line_length(program, &words);
    if length > COMMAND_LINE_MOST {
        return Err(Refused::TooLong(length));
    }
    let mut env = env::plan(
        (!settings.default).then_some(launch.profile.as_path()),
        &env::anthropic_folder(&folder),
    );
    if login == Login::Key {
        env.asked.push(env::API_KEY);
    }
    Ok(Plan {
        program: program.to_path_buf(),
        args: words,
        env,
        dir: launch.workspace.clone(),
        folder,
        session: start.session().clone(),
    })
}
