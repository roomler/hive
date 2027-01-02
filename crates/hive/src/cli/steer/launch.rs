//! `hive steer launch [<folder>]`: a new session of Claude Code that Hive starts, in a folder of a project,
//! on the person's word.
//!
//! It goes in this order, and each step that fails ends the command before the next, with nothing started:
//!
//! 1. The daemon of the home is found and its installation read, as for every action (`session.rs`).
//! 2. The brief is read, from `--brief` or from the file of `--brief-file`.
//! 3. The folder, that of the words or the one that the shell stands in, is resolved, and the definition
//!    files say which project works in it (`daemon/defined.rs`, `OfFiles`): those of the home and of the
//!    checkout that holds the folder, read by the same code as the daemon's. A folder that no project file
//!    names launches nothing, and the command says which ones are named, or what is wrong with the project file of the
//!    repository where that does not count. Where the checkout alone names the folder and no session was there yet, the
//!    daemon reads its files for the launch.
//! 4. The person is asked once more, on the standard error, with what the session would be: its project, its
//!    folder, the tier with its model and its effort as the files give them now, the profile on whose login
//!    it runs, the sessions that work in the same folder already, and the brief. Where the folder or the
//!    profile brings hooks, servers or the like that the person did not say yes to yet, they are listed, and
//!    the yes counts for them too (`brought.rs`). `--yes` gives the answer for a script, and none to that
//!    list: where the list needs a yes, a launch with `--yes`, or one whose question no terminal shows and
//!    answers, says the list whole and starts nothing. Where no profile is left that was set up, the settings
//!    of each or those of the folder let no launch start, or something that is brought there does not read, the daemon
//!    starts nothing. Then the command says what to mend and asks nothing, whether steer is on or off.
//!    While the log of the daemon holds events that are not known (`daemon/placing/lost.rs`), the question says how
//!    many, and which of them are not lost, and the yes counts for them too, for this launch alone.
//!    `--yes` gives no answer to that either.
//!    `--yes` does not go round the daemon's own question whose the launch is either (`daemon/inbox/sender.rs`): one that comes from a process of a session is refused,
//!    whatever its words.
//! 5. The folder is resolved once more, and one that leads to another place than the one that was shown, or that
//!    is gone, launches nothing ([`moved`]). A question may wait for hours, and the id that goes to the daemon is
//!    made of the text of the folder alone: a link that took its name meanwhile would lead the launch elsewhere.
//!    What happens between this look and that of the daemon nobody sees here.
//! 6. The launch goes to the daemon as `sessions.launch`, with the ids of the project and of the workspace,
//!    with the tier where the person named one, and with the number of the events that are not known where the
//!    person said yes to that. Where it is another by now, the daemon refuses the launch. The daemon may not know
//!    the folder, and no text comes out of an id. So the text is left in the home right before, and goes once the
//!    answer is there (`daemon/launching/named.rs`). The yes to what the folder brings is kept in the home before,
//!    since the daemon goes by it, and is taken back where the daemon did not take the launch. The daemon places
//!    it, holds it to the budgets and searches the brief for secrets, and a refusal of any of them ends the
//!    command with 1 and its words. Where it finds no yes although this command holds one, the two may be of
//!    different builds, and the command says so. It says so as well where the daemon knows no such folder and left the
//!    text of it where it was.
//!    Where no answer comes, the daemon may have taken the launch, and a second one would be a second session
//!    on the same files. So the command says that nobody knows it and where to look ([`MAY_STAND`]), as it
//!    does of a prompt.
//! 7. Once the launch is recorded the command follows it for a short time, and says whether the session started,
//!    on which model it runs where that is not the one of the question, and who pays where that is an API key
//!    (`started.rs`).
//!
//! What the question says of the tier is what the files say, and no promise: a budget can lower it or refuse
//! the session. No route says before the launch what the budgets would leave of it. The words of the API name
//! a workspace by an id that is made of the node and the folder, and no path.

use std::ffi::OsString;
use std::fmt::Write as _;
use std::io::{self, IsTerminal as _, Read as _};
use std::path::{Path, PathBuf};
use std::sync::Arc;
use std::time::Duration;

use hive_api::contract::command::Accepted;
use hive_api::contract::door::BODY_MOST;
use hive_api::contract::launch::{LaunchBody, PromptBody};
use hive_api::contract::views::{SessionPage, SessionState};
use hive_core::clock::{Clock, Entropy};
use hive_core::event::workspace::Folder;
use hive_core::id::{ProjectId, SessionId, WorkspaceId};
use hive_core::place::{Spelling, System};
use hive_core::placement::Tier;
use hive_registry::file::{Disk as FilesOnDisk, Files, Root};
use hive_registry::problem::{Problem, Severity};
use hive_registry::registry::Snapshot;
use hive_router::contract::{For, Request};
use hive_router::rules::matcher::matched;
use hive_router::shadow::writer::OfRoutes;

use super::brought::{Brought, LINES, Nowhere};
use super::session::{
    Daemon, confirmed, guessed_for_a_prompt, judged, said_starting, sent, session_of, told,
};
use super::started::{self, follow};
use crate::cli::client::Commanded;
use crate::cli::code::Code;
use crate::cli::look::cockpit::apart;
use crate::cli::look::{self, Look, named};
use crate::cli::out::text::printable;
use crate::cli::words::Call;
use crate::daemon::defined::{OfFiles, ProjectFolder, folder_there, path_of};
use crate::daemon::home::read_own;
use crate::daemon::ids::read_ids;
use crate::daemon::launched::said::NO_YES;
use crate::daemon::launched::spawn::{POLICY, policy_under};
use crate::daemon::launching::named as left;
use crate::daemon::sources::{SystemClock, SystemEntropy, pause};
use crate::doctor::machine::{Machine as _, Real};

/// The words of the tiers, as the files write them.
pub const TIERS: &[&str] = &["deep", "standard", "fast", "bulk", "max"];

/// The most bytes of a brief and of a prompt, as the text of JSON in which it travels: what the daemon takes in
/// one request ([`BODY_MOST`]), less 1 KiB for the other members of the body.
pub const TEXT_MOST: usize = BODY_MOST - 1024;

/// What the command says where it sent a launch and does not know whether the daemon took it.
pub const MAY_STAND: &str = "Nobody knows whether the daemon took the launch. Look for a new session at the top of hive sessions, and again after some seconds, before you launch once more: a second launch would be a second session on the same files.";

/// The characters of the brief that the question shows.
const BRIEF_SHOWN: usize = 160;

/// The project file of a repository, below its `.hive/`.
const PROJECT_FILE: &str = "project.toml";

/// The folders that a refusal lists at the most.
const FOLDERS_SHOWN: usize = 8;

/// The variable that names the profile of the harness in a shell.
const CONFIG_DIR: &str = "CLAUDE_CONFIG_DIR";

/// What the command says where the person did not answer yes.
pub const NOT_LAUNCHED: &str =
    "Nothing was launched: no line said yes. --yes launches without asking.";

/// The same where the question asked for a yes to what the folder and the profile bring.
pub const NOT_SAID: &str = "Nothing was launched, and no yes is kept: no line said yes.";

/// What the command says where the list of what is brought needs a yes and nobody was asked for it.
pub const NOT_ASKED: &str = "Nothing was launched: what is listed here needs your yes, and neither --yes nor a pipe gives it. Launch once at a terminal without --yes, and type it there. Hive asks again only once something of the list changes.";

/// The same where only the events that are not known need the yes.
pub const NOT_ASKED_OF_EVENTS: &str = "Nothing was launched: each launch needs your yes to that, and neither --yes nor a pipe gives it. Launch at a terminal without --yes, and type it there.";

/// What the command says where nobody knows what a session would take up.
pub const NOT_READ: &str = "Nothing was launched: nobody knows what the session would take up, since something here does not read. Mend it or take it away, and launch again.";

/// The same where both need it.
pub const NOT_ASKED_OF_BOTH: &str = "Nothing was launched: what is listed here needs your yes, and so does each launch while events of the log are lost. Neither --yes nor a pipe gives either. Launch at a terminal without --yes, and type it there. Hive asks about the list again only once something of it changes, and about the events at each launch.";

/// What the command says where the profile or the settings let no session start, behind the lines that say why.
pub const NOT_STARTED: &str = "Nothing was launched: Hive starts no session here as long as that stands. Mend it, and launch again.";

/// What the command says where the daemon looks for a yes that this command did not find wanting.
pub const ANOTHER_BUILD: &str = "You said yes to all that this command found in the folder and the profile, and the daemon found another list. Something changed in this moment, or the daemon is of another build than this command. Launch again, and where that says the same, stop the daemon with hive daemon stop and start it again.";

/// The same where the accounts file does not load, so that the command could not show what the profile brings.
pub const NOT_SHOWN: &str = "The daemon takes a profile of the list that it loaded before, and while the accounts file does not load this command cannot show you what that profile and the folder bring. Mend the file, and launch again.";

/// What a refusal says where no project file that the daemon read declares the folder (`daemon/placing/launch.rs`).
const NO_FILE: &str = "no project file";

/// What the command says behind it where the daemon did not look for the text of the folder.
pub const NOT_LOOKED: &str = "The daemon did not look for this folder, so it may be of an older build, which reads the project file of a repository once a session was there. hive daemon restart starts this one. Launch again after it.";

/// Where the command runs.
pub struct Here<'a> {
    /// The folder that the shell stands in.
    pub folder: PathBuf,
    /// The person's folder.
    pub person: Option<PathBuf>,
    /// A variable of the environment.
    pub env: &'a dyn Fn(&str) -> Option<OsString>,
    /// The files.
    pub files: &'a dyn Files,
    /// Where the harness reads the settings that the administrator of the machine manages.
    pub managed: Vec<PathBuf>,
    /// The policy of the harness that the keys of the user hold, as the start of a session asks for it.
    pub policy: &'a dyn Fn() -> io::Result<Option<String>>,
    /// Whether a terminal shows the question and gives the answer, so that a person may have read the one and
    /// typed the other.
    pub is_terminal: bool,
    /// Waits between two looks at the session that was launched.
    pub pause: &'a dyn Fn(Duration),
}

/// Runs the command with the words of `call`, against the daemon of its home.
pub fn run(call: &mut Call<'_, '_>) -> Code {
    let folder = match std::env::current_dir() {
        Ok(folder) => folder,
        Err(error) => {
            let words = format!("the folder of the shell is not known: {error}");
            return said(call, &words, Code::Failed);
        }
    };
    let here = Here {
        folder,
        person: std::env::home_dir(),
        env: &|name| std::env::var_os(name),
        files: &FilesOnDisk,
        managed: Real.managed_settings(),
        policy: &|| policy_under(POLICY),
        is_terminal: std::io::stdin().is_terminal() && std::io::stderr().is_terminal(),
        pause: &pause,
    };
    match look::started(call.home) {
        Ok(client) => launch(call, &client, &here),
        Err(fault) => call.fault(&fault),
    }
}

/// Says `words` on the standard error, and gives `code`.
pub(super) fn said(call: &mut Call<'_, '_>, words: &str, code: Code) -> Code {
    let command = call.command();
    let _ = writeln!(call.errors, "{command}: {words}");
    code
}

/// Where a session would run, as the files say.
struct Where {
    /// The folder as the words name it, or the shell.
    named: PathBuf,
    place: ProjectFolder,
    /// The path of the project in the tree.
    project: String,
    files: OfFiles,
    snapshot: Arc<Snapshot>,
}

/// Runs the command against `daemon`.
pub fn launch(call: &mut Call<'_, '_>, daemon: &dyn Daemon, here: &Here<'_>) -> Code {
    let look = match Look::open(daemon, None) {
        Ok(look) => look,
        Err(fault) => return call.fault(&fault),
    };
    if let Some(newer) = look.newer() {
        said(call, &newer, Code::Done);
    }
    let brief = match brief(call, here) {
        Ok(brief) => brief,
        Err((words, code)) => return said(call, &words, code),
    };
    let at = match at(call, here, &look) {
        Ok(at) => at,
        Err((words, code)) => return said(call, &words, code),
    };
    // The words are held to the names of the tiers by the table of the commands.
    let tier = call.parsed.one("--tier").and_then(tier_of);
    let folder = Path::new(at.place.folder.as_str());
    let brought = Brought::of(&at.files, &at.snapshot, folder, here);
    let list = |most| brought.refusals() + &brought.list(most).unwrap_or_default();
    let yes = call.parsed.flag("--yes");
    let unknown = look.installation.typed.unknown_events;
    let of_events = unknown.map(|events| apart(&look).said(events));
    let is_asked = !yes && here.is_terminal;
    let ends = match brought.starts_nowhere() {
        Some(Nowhere::Unread) => Some(NOT_READ),
        Some(Nowhere::Refused) => Some(NOT_STARTED),
        None if is_asked => None,
        None if !brought.needs_a_yes() => unknown.map(|_| NOT_ASKED_OF_EVENTS),
        None if unknown.is_some() => Some(NOT_ASKED_OF_BOTH),
        None => Some(NOT_ASKED),
    };
    if yes || ends.is_some() {
        let _ = write!(call.errors, "{}", list(usize::MAX));
        if let Some(events) = &of_events {
            let _ = writeln!(call.errors, "{events}");
        }
    }
    if let Some(words) = ends {
        return said(call, words, Code::Failed);
    }
    let unshown = brought.unseen().unwrap_or_default();
    if yes {
        let _ = write!(call.errors, "{unshown}");
    }
    // What the question says, kept to be held against what the session gets.
    let shown = given(&at, tier).ok().and_then(|given| given.dial);
    if !yes {
        let beside = match beside(&look, at.place.workspace) {
            Ok(beside) => beside,
            Err(fault) => return call.fault(&fault),
        };
        let mut last = list(LINES) + &unshown;
        if let Some(events) = &of_events {
            let _ = writeln!(last, "{events} Your yes counts for this launch alone.");
        }
        let question = question(&at, tier, &brief, &beside, &last, here, &brought);
        if !confirmed(call, &question) {
            let words = if brought.needs_a_yes() || unknown.is_some() {
                NOT_SAID
            } else {
                NOT_LAUNCHED
            };
            return said(call, words, Code::Failed);
        }
    }
    if let Some((words, code)) = moved(&at) {
        return said(call, &words, code);
    }
    let kept = match brought.keep() {
        Ok(kept) => kept,
        Err(error) => {
            let words = format!(
                "Nothing was launched: your yes to what the folder brings could not be kept in the home: {error}"
            );
            return said(call, &words, Code::Failed);
        }
    };
    let take_back = |call: &mut Call<'_, '_>| {
        if let Err(error) = kept.take_back() {
            let words =
                format!("Your yes to what the folder brings stays kept in the home: {error}");
            said(call, &words, Code::Failed);
        }
    };
    let with = (&SystemClock as &dyn Clock, &SystemEntropy as &dyn Entropy);
    let left = match left::keep(call.home, &at.place.folder, with) {
        Ok(left) => left,
        Err(error) => {
            let words = format!(
                "Nothing was launched: the folder could not be named to the daemon in the home: {error}"
            );
            take_back(call);
            return said(call, &words, Code::Failed);
        }
    };
    let body = LaunchBody {
        workspace: Some(at.place.workspace),
        tier,
        unknown_events: unknown,
        ..LaunchBody::new(at.place.project, brief)
    };
    let body = serde_json::to_vec(&body).unwrap_or_default();
    let commanded = daemon.command("/v1/sessions", &body);
    let not_looked = matches!(&commanded, Ok(Commanded::Refused(no)) if no.message.contains(NO_FILE))
        && stands(call.home, &at.place.folder);
    // The daemon took the text as it read for this launch, or never will.
    drop(left);
    if !matches!(commanded, Ok(Commanded::Accepted(_))) {
        take_back(call);
    }
    let finds_no_yes =
        matches!(&commanded, Ok(Commanded::Refused(no)) if no.message.contains(NO_YES));
    let (newer, may_stand) = (look.is_newer(), Some(MAY_STAND));
    let mut follows = None;
    let done = |accepted: &Accepted| {
        // The event names the session. Where it does not read, the launch stands all the same.
        let path = format!("/v1/events/{}", accepted.event);
        let event = look.ask("events.get", &path).ok();
        let session = event.and_then(|raw| raw["item"]["event"]["session"].as_str()?.parse().ok());
        follows = session;
        launched(session, &accepted.event.to_string())
    };
    let code = sent(call, "sessions.launch", commanded, newer, may_stand, done);
    if let Some(session) = follows
        && code == Code::Done
    {
        let of_files = (shown.as_deref(), &*at.snapshot);
        return follow(call, &look, session, of_files, here.pause);
    }
    if finds_no_yes {
        let words = if brought.is_left_to_the_daemon() {
            NOT_SHOWN
        } else {
            ANOTHER_BUILD
        };
        return said(call, words, code);
    }
    if not_looked {
        return said(call, NOT_LOOKED, code);
    }
    code
}

/// Whether the text of `folder` that was left in the home `home` for a launch stands there still. A daemon that looks for it
/// takes it away as it reads it.
fn stands(home: &Path, folder: &Folder) -> bool {
    let Ok(left) = std::fs::read_dir(home.join(left::FOLDER)) else {
        return false;
    };
    let text = folder.as_str().as_bytes();
    left.flatten()
        .any(|one| read_own(&one.path(), text.len()).is_ok_and(|left| left == text))
}

/// What the command says of a launch that the daemon recorded.
fn launched(session: Option<SessionId>, event: &str) -> String {
    let Some(session) = session else {
        return format!(
            "The launch is recorded as the event {event}, and the daemon now starts the session. hive sessions lists it once it has started, and where the start fails, the daemon's log says so.\n"
        );
    };
    let id = named::shown(session);
    let mut words = format!(
        "The launch is recorded as the event {event}, and the daemon now starts the session {session}.\n"
    );
    for (command, does) in [
        ("hive sessions".to_owned(), "lists it once it has started"),
        (
            format!("hive why {id}"),
            "says then on which model it runs, and why",
        ),
        (
            format!("hive steer prompt {id}"),
            "gives it its next prompt",
        ),
        (format!("hive steer stop {id}"), "ends it"),
    ] {
        let _ = writeln!(words, "  {command:<26}  {does}");
    }
    words
}

/// Why a step ends the command: its words and its code.
type Not = (String, Code);

/// The brief of the words: the text of `--brief`, or what the file of `--brief-file` holds.
fn brief(call: &Call<'_, '_>, here: &Here<'_>) -> Result<String, Not> {
    let text = match (call.parsed.one("--brief"), call.parsed.one("--brief-file")) {
        (Some(text), None) => text.to_owned(),
        (None, Some(file)) => {
            let not = |why: &str| {
                (
                    format!("The file {} of the brief {why}.", printable(file)),
                    Code::Failed,
                )
            };
            let opened = std::fs::File::open(here.folder.join(file));
            let opened = opened.map_err(|error| not(&format!("does not open: {error}")))?;
            let mut bytes = Vec::new();
            (opened.take(BODY_MOST as u64).read_to_end(&mut bytes))
                .map_err(|error| not(&format!("does not read: {error}")))?;
            // The reading stopped there, maybe in the middle of a character.
            if bytes.len() > TEXT_MOST {
                return Err(too_long());
            }
            String::from_utf8(bytes).map_err(|_| not("is no text in UTF-8"))?
        }
        _ => {
            return Err((
                "A session starts with a brief: give it with --brief, or with --brief-file."
                    .to_owned(),
                Code::Words,
            ));
        }
    };
    if text.trim().is_empty() {
        return Err(("The brief is empty.".to_owned(), Code::Words));
    }
    if is_too_long(&text) {
        return Err(too_long());
    }
    Ok(text)
}

/// A brief that is too long.
fn too_long() -> Not {
    let words = format!(
        "The brief is longer than {} KiB, the most that is sent at once. Put it into a file of the folder, and name that file in the brief.",
        TEXT_MOST / 1024
    );
    (words, Code::Words)
}

/// Whether a text is longer than what goes to the daemon at once.
fn is_too_long(text: &str) -> bool {
    serde_json::to_string(text).map_or(true, |sent| sent.len() > TEXT_MOST)
}

/// The place in the folder of the words, or in that of the shell.
fn at(call: &Call<'_, '_>, here: &Here<'_>, look: &Look<'_>) -> Result<Where, Not> {
    let named = call.parsed.one("<folder>").map(Path::new);
    let path = named.map_or_else(|| here.folder.clone(), |folder| here.folder.join(folder));
    let shown = printable(&path.display().to_string()).into_owned();
    let Some(folder) = folder_there(&path) else {
        let words = format!("There is no folder {shown} on this node.");
        return Err((words, Code::NotThere));
    };
    let ids = match read_ids(call.home) {
        Ok(Some(ids)) if ids.node == look.installation.typed.node => ids,
        Ok(_) => {
            return Err((
                "The daemon that answers is not the one of this home, so nothing says what the files of this home declare for it.".to_owned(),
                Code::Failed,
            ));
        }
        Err(error) => return Err((error.to_string(), Code::Failed)),
    };
    let workspace = folder.workspace(ids.node);
    let of_the_home = OfFiles::read(call.home, ids, here.files, here.person.clone());
    let files = of_the_home.with_the_checkout_of(&folder, here.files);
    let snapshot = files.snapshot();
    let places = files.folders(&snapshot);
    let Some(place) = places.iter().find(|place| place.workspace == workspace) else {
        return Err(match unloaded(&snapshot, &folder) {
            Some(problem) => (not_loaded(&shown, problem), Code::Failed),
            None => (nowhere(&snapshot, &shown, &places), Code::NotThere),
        });
    };
    Ok(Where {
        named: path,
        project: project_named(&snapshot, place.project),
        place: place.clone(),
        files,
        snapshot,
    })
}

/// Why nothing is launched where the folder is not the one any more that it was as the command found it.
fn moved(at: &Where) -> Option<Not> {
    let (shown, was) = (at.named.display().to_string(), at.place.folder.as_str());
    let (shown, was) = (printable(&shown), printable(was));
    match folder_there(&at.named) {
        Some(now) if now == at.place.folder => None,
        Some(now) => Some((
            format!(
                "Nothing was launched: the folder {shown} leads to {} now, and led to {was} as this command began. Look which one you mean, and launch again.",
                printable(now.as_str())
            ),
            Code::Failed,
        )),
        None => Some((
            format!(
                "Nothing was launched: the folder {shown} is not there any more. It was {was} as this command began."
            ),
            Code::NotThere,
        )),
    }
}

/// The project as the person names it: its path in the tree, or its id where no file declares it.
fn project_named(snapshot: &Snapshot, id: ProjectId) -> String {
    path_of(snapshot, id).unwrap_or_else(|| id.to_string())
}

/// The first problem for which the project file of a repository that holds `folder` does not load, or loads and does not count,
/// as where the home keeps its project as well. No folder that this file names is known then.
fn unloaded<'s>(snapshot: &'s Snapshot, folder: &Folder) -> Option<&'s Problem> {
    let holds = |checkout: &Path| {
        folder_there(checkout)
            .is_some_and(|checkout| Path::new(folder.as_str()).starts_with(checkout.as_str()))
    };
    let files: Vec<PathBuf> = (snapshot.roots().iter())
        .filter_map(|root| match root {
            Root::Repository(checkout) if holds(checkout) => Some(root.folder().join(PROJECT_FILE)),
            _ => None,
        })
        .collect();
    snapshot.problems().iter().find(|problem| {
        problem.severity == Severity::Error
            && !problem.is_of_a_file_that_loads()
            && files.iter().any(|file| file == Path::new(&problem.file))
    })
}

/// What the command says of a folder whose repository has such a file.
fn not_loaded(folder: &str, problem: &Problem) -> String {
    // On Windows the path of a problem has the prefix `\\?\`, with which no person types one.
    let file = Folder::new(problem.file.as_str());
    let file = file.and_then(|file| Spelling::of(System::here(), &file).folder());
    let file = file.map(|file| file.as_str().to_owned());
    let problem = Problem {
        file: file.unwrap_or_else(|_| problem.file.clone()),
        ..problem.clone()
    };
    format!(
        "Nothing was launched: the project file of the repository that holds the folder {folder} does not count as it stands, for this:\n  {problem}\nMend it, and launch again. hive check, run in that folder, names every problem of its files."
    )
}

/// What the command says of a folder that no project file names, with the folders that are named.
fn nowhere(snapshot: &Snapshot, folder: &str, places: &[ProjectFolder]) -> String {
    let mut words = format!(
        "No project file names the folder {folder}, neither in this home nor in the repository that holds it, and a session is launched in a folder of a project alone."
    );
    if places.is_empty() {
        words.push_str(" No folder is named yet: the file projects/<name>/project.toml in the home names one as a [[workspace]], and a repository declares itself with a file .hive/project.toml of its own. hive check says where a file is wrong.");
        return words;
    }
    words.push_str(" These are named:");
    for place in places.iter().take(FOLDERS_SHOWN) {
        let project = project_named(snapshot, place.project);
        let _ = write!(
            words,
            "\n  {}  {}",
            printable(&project),
            printable(place.folder.as_str())
        );
    }
    if let Some(more) = places.len().checked_sub(FOLDERS_SHOWN).filter(|n| *n > 0) {
        let _ = write!(words, "\n  and {more} more");
    }
    words.push_str(
        "\nName one of them, add the folder to its project file as a [[workspace]], or give its repository a file .hive/project.toml of its own. hive check says where a file is wrong.",
    );
    words
}

/// The live sessions that work in the workspace.
fn beside(look: &Look<'_>, workspace: WorkspaceId) -> Result<Vec<SessionId>, look::Fault> {
    let mut found = Vec::new();
    let mut next: Option<String> = None;
    loop {
        let mut params = vec![("limit", "200".to_owned())];
        params.extend(next.take().map(|next| ("next", next)));
        let page = look.get::<SessionPage>("sessions.list", "/v1/sessions", &params)?;
        let live = page.typed.items.iter().filter(|view| {
            view.session.placement.workspace() == workspace
                && !matches!(view.state, SessionState::Ended | SessionState::Lost)
        });
        found.extend(live.map(|view| view.session.id));
        match page.typed.next {
            Some(token) => next = Some(token.as_str().to_owned()),
            None => return Ok(found),
        }
    }
}

/// The question that a launch asks once more, on the standard error.
fn question(
    at: &Where,
    tier: Option<Tier>,
    brief: &str,
    beside: &[SessionId],
    list: &str,
    here: &Here<'_>,
    brought: &Brought,
) -> String {
    let mut words = String::from("A new session of Claude Code, which Hive starts:\n");
    let mut row = |name: &str, says: &str| {
        let _ = writeln!(words, "  {name:<8} {says}");
    };
    row("project", &printable(&at.project));
    row("folder", &printable(at.place.folder.as_str()));
    row("runs on", &runs_on(at, tier));
    row("profile", &profile(here, brought));
    if !beside.is_empty() {
        let first: Vec<String> = beside
            .iter()
            .take(3)
            .map(|one| named::shown(*one))
            .collect();
        let more = if beside.len() > 3 { ", ..." } else { "" };
        row(
            "beside",
            &format!(
                "{} in this folder already, on the same files: {}{more}",
                if beside.len() == 1 {
                    "1 session that works".to_owned()
                } else {
                    format!("{} sessions that work", beside.len())
                },
                first.join(", ")
            ),
        );
    }
    let mut lines = brief.trim().lines();
    let first_line = lines.next().unwrap_or_default();
    let shown: String = first_line.chars().take(BRIEF_SHOWN).collect();
    let is_whole = shown.len() == brief.trim().len();
    let more = match lines.count() {
        0 => String::new(),
        1 => ", and 1 more line that is not shown".to_owned(),
        more => format!(", and {more} more lines that are not shown"),
    };
    let rest = format!(" ... ({} characters in all{more})", brief.chars().count());
    row(
        "brief",
        &format!("{}{}", printable(&shown), if is_whole { "" } else { &rest }),
    );
    words.push_str(list);
    words.push_str(
        "It works there by itself, and asks you in the inbox where it needs a permission. A budget can lower its tier or refuse it, and after your yes this command says what it runs on then. Where none holds it, only you stop what it spends, and the daemon's log says so.\nType yes to launch it: ",
    );
    words
}

/// The tier with its model and its effort, as the files give them now.
fn runs_on(at: &Where, tier: Option<Tier>) -> String {
    let given = match given(at, tier) {
        Ok(given) => given,
        Err(nothing) => return nothing,
    };
    let dial = match given.dial {
        None => ", which has no model on Claude Code there".to_owned(),
        Some(dial) => format!(": {dial}"),
    };
    format!("{}, {}{dial}", tier_name(given.tier), given.by)
}

/// What the files give a launch.
struct Given {
    tier: Tier,
    /// What gave the tier, in words.
    by: &'static str,
    /// The model and the effort of the tier on the harness, where the files give it one.
    dial: Option<String>,
}

/// What the files give a launch now, or why they give nothing, in words.
fn given(at: &Where, tier: Option<Tier>) -> Result<Given, String> {
    let mut request = Request::new(For::Launch, at.place.project);
    request.workspaces = vec![at.place.workspace];
    let policy = match at.files.policy(&at.snapshot, &request, &at.place.folder) {
        OfRoutes::By(policy) => policy,
        OfRoutes::NoRoutes => return Err("nothing: no file gives a tier".to_owned()),
        OfRoutes::Waits(why) => {
            return Err(format!(
                "nothing until a file is mended: {}",
                printable(&why.to_string())
            ));
        }
    };
    let (tier, by) = match tier {
        Some(tier) => (tier, "by your word"),
        None => (matched(&policy, &request).tier, "by your router file"),
    };
    let dial = policy.dial(&hive_claude::adapter::harness(), tier);
    let dial = dial.map(|dial| started::dial(&dial.model, dial.effort.as_ref()));
    Ok(Given { tier, by, dial })
}

/// The profile on whose login the session runs, whatever the shell names: the default one where no account is listed,
/// and else that of the account which the order gives as the daemon places the launch (`daemon/launching/first.rs`). Where
/// the accounts file does not load only the daemon knows which.
fn profile(here: &Here<'_>, brought: &Brought) -> String {
    if brought.is_left_to_the_daemon() {
        return "the one that the daemon takes: the accounts file does not load now, so only a list that it loaded before says which"
            .to_owned();
    }
    if let Some(names) = brought.of_the_list() {
        return format!(
            "that of the first account in your order that takes a session then, of: {names}"
        );
    }
    let default = here.person.as_ref().map(|person| person.join(".claude"));
    let named = (here.env)(CONFIG_DIR).map(PathBuf::from);
    let other = named.is_some_and(|named| !named.as_os_str().is_empty() && Some(named) != default);
    let mut words =
        "the default one of Claude Code, and it uses the account that is signed in there"
            .to_owned();
    if other {
        let _ = write!(
            words,
            ", and not the one that {CONFIG_DIR} names in this shell"
        );
    }
    words
}

/// The tier of a word of [`TIERS`].
fn tier_of(word: &str) -> Option<Tier> {
    hive_registry::kinds::router::tier_of(word)
}

/// The word of a tier.
pub(super) fn tier_name(tier: Tier) -> &'static str {
    match tier {
        Tier::Deep => "deep",
        Tier::Standard => "standard",
        Tier::Fast => "fast",
        Tier::Bulk => "bulk",
        Tier::Max => "max",
    }
}

/// `hive steer prompt <session> <text>`: the next prompt of a session that Hive launched, against the
/// daemon of the home.
pub fn run_prompt(call: &mut Call<'_, '_>) -> Code {
    match look::started(call.home) {
        Ok(client) => prompt(call, &client),
        Err(fault) => call.fault(&fault),
    }
}

/// Sends the prompt of the words to `daemon`. It asks nothing once more: the session gets a prompt as it
/// would in its own terminal.
pub fn prompt(call: &mut Call<'_, '_>, daemon: &dyn Daemon) -> Code {
    let look = match Look::open(daemon, None) {
        Ok(look) => look,
        Err(fault) => return call.fault(&fault),
    };
    if let Some(newer) = look.newer() {
        said(call, &newer, Code::Done);
    }
    let word = call.parsed.one("<session>").unwrap_or_default();
    let session = match session_of(call, &look, word, Some(guessed_for_a_prompt)) {
        Ok(session) => session,
        Err(not) => return not.said(call),
    };
    let text = call.parsed.one("<text>").unwrap_or_default().to_owned();
    if text.trim().is_empty() {
        return said(call, "The prompt is empty.", Code::Words);
    }
    if is_too_long(&text) {
        let words = format!(
            "The prompt is longer than {} KiB, the most that is sent at once. Put it into a file of the folder of the session, and name that file in the prompt.",
            TEXT_MOST / 1024
        );
        return said(call, &words, Code::Words);
    }
    let body = serde_json::to_vec(&PromptBody::new(text)).unwrap_or_default();
    let target = format!("/v1/sessions/{session}/prompt");
    let commanded = daemon.command(&target, &body);
    let took = judged("sessions.prompt", commanded, look.is_newer());
    if let Some(code) = said_starting(call, &look, session, &took) {
        return code;
    }
    let may_stand = prompt_may_stand(session);
    let done = |accepted: &Accepted| {
        format!(
            "The prompt into the session {session} is recorded as the event {}, and the daemon now sends it. hive sessions shows its state, and where it was not sent, the daemon's log says so.\n",
            accepted.event
        )
    };
    told(call, took, Some(&may_stand), done)
}

/// What the command says where it sent a prompt and does not know whether the daemon took it.
pub fn prompt_may_stand(session: SessionId) -> String {
    format!(
        "Nobody knows whether the daemon took the prompt. Look first with hive transcript {}: sent again, it may go in twice.",
        named::shown(session)
    )
}
